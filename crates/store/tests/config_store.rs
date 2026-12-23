//! 配置存储的集成测试（P1 执行清单第 7 项"测试"）。每个测试使用独立的临时目录。

use std::path::PathBuf;

use bili23_domain::ErrorCode;
use bili23_store::config::{Config, Language, ProxyMode};
use bili23_store::{ConfigStore, Migration, config_schema};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("bili23-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read(store: &ConfigStore) -> String {
    std::fs::read_to_string(store.path()).unwrap()
}

#[test]
fn ui_language_can_be_read_without_loading() {
    let dir = TempDir::new("lang");
    let store = ConfigStore::new(&dir.0);
    assert_eq!(store.peek_language(), Language::Auto);
    assert!(!store.path().exists(), "只读，不建文件");
    for (text, want) in [
        ("[ui]\nlanguage = \"zh-TW\"", Language::ZhTw),
        ("[ui]\nlanguage = \"fr\"", Language::Auto),
        ("schema_version = 1", Language::Auto),
        ("not toml = = ", Language::Auto),
    ] {
        std::fs::write(store.path(), text).unwrap();
        assert_eq!(store.peek_language(), want, "{text}");
    }
}

#[test]
fn first_run_writes_only_version_and_qualifiers() {
    let dir = TempDir::new("first");
    let store = ConfigStore::new(&dir.0);
    let loaded = store.load_or_init("zh-CN").unwrap();
    assert!(loaded.created);
    assert_eq!(loaded.config.naming.qualifiers.danmaku, "弹幕");
    let text = read(&store);
    assert!(text.contains("schema_version = 1"), "{text}");
    assert!(text.contains("[naming.qualifiers]"), "{text}");
    assert!(
        !text.contains("connections_per_task"),
        "默认值不写进文件：{text}"
    );
    // 再次读取：不再是首次运行；界面语言改变也不影响已写入的限定词（W4）
    let again = store.load_or_init("en-US").unwrap();
    assert!(!again.created);
    assert_eq!(again.config.naming.qualifiers.danmaku, "弹幕");
    assert_eq!(again.config, loaded.config);
}

#[test]
fn save_preserves_comments_and_unknown_keys() {
    let dir = TempDir::new("comments");
    let store = ConfigStore::new(&dir.0);
    std::fs::write(
        store.path(),
        "# 我的配置\nschema_version = 1\n\n[download]\n# 家里网速快\nconnections_per_task = 8 # 行尾注释\nfuture_key = true\n\n[naming.qualifiers]\ndanmaku = \"dm\"\n",
    )
    .unwrap();
    let loaded = store.load_or_init("zh-CN").unwrap();
    assert_eq!(loaded.config.download.connections_per_task, 8);
    assert_eq!(loaded.config.naming.qualifiers.danmaku, "dm");
    assert_eq!(loaded.unknown_keys, ["download.future_key"]);
    let mut c = loaded.config;
    c.download.connections_per_task = 6;
    c.network.proxy.mode = ProxyMode::Disabled;
    c.naming
        .bindings
        .insert("collection".into(), "user.rule-1".into());
    store.save(&c).unwrap();
    let text = read(&store);
    assert!(text.contains("# 我的配置"), "{text}");
    assert!(
        text.contains("# 家里网速快\nconnections_per_task = 6 # 行尾注释"),
        "{text}"
    );
    assert!(
        text.contains("future_key = true"),
        "不认识的键原样保留：{text}"
    );
    assert!(text.contains("mode = \"disabled\""), "{text}");
    assert!(text.contains("collection = \"user.rule-1\""), "{text}");
    // 改回默认值：对应的键从文件中删除；映射中的条目也删除
    c.download.connections_per_task = 4;
    c.network.proxy.mode = ProxyMode::System;
    c.naming.bindings.clear();
    store.save(&c).unwrap();
    let text = read(&store);
    assert!(!text.contains("connections_per_task"), "{text}");
    assert!(!text.contains("[network"), "{text}");
    assert!(!text.contains("collection"), "{text}");
    assert!(text.contains("future_key = true"), "{text}");
    assert_eq!(store.load_or_init("zh-CN").unwrap().config, c);
}

#[test]
fn optional_values_roundtrip() {
    let dir = TempDir::new("optional");
    let store = ConfigStore::new(&dir.0);
    let mut c = store.load_or_init("").unwrap().config;
    c.download.default_dir = Some(PathBuf::from("D:/下载"));
    c.download.speed_limit_mib_s = Some(2.5);
    c.update.skipped_version = Some("3.0.1".into());
    store.save(&c).unwrap();
    assert_eq!(store.load_or_init("").unwrap().config, c);
    c.download.default_dir = None;
    c.download.speed_limit_mib_s = None;
    store.save(&c).unwrap();
    let text = read(&store);
    assert!(
        !text.contains("default_dir") && !text.contains("speed_limit"),
        "{text}"
    );
    assert_eq!(store.load_or_init("").unwrap().config, c);
}

#[test]
fn missing_qualifiers_are_materialized_once() {
    let dir = TempDir::new("qualifiers");
    let store = ConfigStore::new(&dir.0);
    std::fs::write(store.path(), "schema_version = 1\n").unwrap();
    let c = store.load_or_init("en-US").unwrap().config;
    assert_eq!(c.naming.qualifiers.danmaku, "danmaku");
    assert!(read(&store).contains("danmaku = \"danmaku\""));
    assert_eq!(
        store
            .load_or_init("zh-CN")
            .unwrap()
            .config
            .naming
            .qualifiers
            .danmaku,
        "danmaku"
    );
}

#[test]
fn newer_version_is_refused_and_untouched() {
    let dir = TempDir::new("newer");
    let store = ConfigStore::new(&dir.0);
    let text = "schema_version = 99\n[download]\nconnections_per_task = 3\n";
    std::fs::write(store.path(), text).unwrap();
    let e = store.load_or_init("zh-CN").unwrap_err();
    assert_eq!(e.code, ErrorCode::CfgVersionTooNew);
    assert_eq!(e.context["found"], 99);
    assert_eq!(read(&store), text);
}

fn rename_threads(doc: &mut toml_edit::DocumentMut) -> Result<(), String> {
    let download = doc
        .get_mut("download")
        .and_then(|d| d.as_table_mut())
        .ok_or("no download table")?;
    let old = download.remove("threads").ok_or("no threads key")?;
    download.insert("connections_per_task", old);
    Ok(())
}

#[test]
fn migration_backs_up_then_upgrades() {
    let dir = TempDir::new("migrate");
    let store = ConfigStore::with_migrations(
        &dir.0,
        vec![Migration {
            from: 0,
            run: rename_threads,
        }],
        1,
    );
    let v0 = "# v0 的注释\nschema_version = 0\n\n[download]\nthreads = 7 # 保留我\n";
    std::fs::write(store.path(), v0).unwrap();
    let loaded = store.load_or_init("zh-CN").unwrap();
    assert_eq!(loaded.migrated_from, Some(0));
    assert_eq!(loaded.config.download.connections_per_task, 7);
    let backup = loaded.backup.unwrap();
    assert!(
        backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("config.toml.v0.")
    );
    assert_eq!(
        std::fs::read_to_string(&backup).unwrap(),
        v0,
        "备份是迁移前的原文"
    );
    let text = read(&store);
    assert!(text.contains("schema_version = 1"), "{text}");
    assert!(text.contains("# v0 的注释"), "{text}");
    assert!(text.contains("connections_per_task = 7"), "{text}");
    assert!(!text.contains("threads"), "{text}");
    // 已是当前版本，不再迁移
    assert_eq!(store.load_or_init("zh-CN").unwrap().migrated_from, None);
}

#[test]
fn migration_failures() {
    let dir = TempDir::new("migrate-fail");
    let missing = ConfigStore::with_migrations(&dir.0, Vec::new(), 1);
    std::fs::write(missing.path(), "schema_version = 0\n").unwrap();
    assert_eq!(
        missing.load_or_init("").unwrap_err().code,
        ErrorCode::CfgMigrationFailed
    );
    let failing = ConfigStore::with_migrations(
        &dir.0,
        vec![Migration {
            from: 0,
            run: rename_threads,
        }],
        1,
    );
    let e = failing.load_or_init("").unwrap_err();
    assert_eq!(e.code, ErrorCode::CfgMigrationFailed);
    assert!(e.context.contains_key("backup"));
    assert_eq!(read(&failing), "schema_version = 0\n", "迁移失败时不写回");
}

#[test]
fn invalid_files_report_location() {
    let dir = TempDir::new("invalid");
    let store = ConfigStore::new(&dir.0);
    std::fs::write(store.path(), "schema_version = 1\n[download\n").unwrap();
    let e = store.load_or_init("").unwrap_err();
    assert_eq!(e.code, ErrorCode::CfgInvalid);
    assert_eq!(e.context["line"], 2);
    std::fs::write(
        store.path(),
        "schema_version = 1\n[download]\nconnections_per_task = \"多\"\n",
    )
    .unwrap();
    let e = store.load_or_init("").unwrap_err();
    assert_eq!(e.code, ErrorCode::CfgInvalid);
    assert_eq!(e.context["line"], 3);
    std::fs::write(
        store.path(),
        "schema_version = 1\n[download]\nconnections_per_task = 0\n",
    )
    .unwrap();
    let e = store.load_or_init("").unwrap_err();
    assert_eq!(e.context["key"], "download.connections_per_task");
    std::fs::write(store.path(), "schema_version = \"一\"\n").unwrap();
    assert_eq!(
        store.load_or_init("").unwrap_err().context["key"],
        "schema_version"
    );
    let mut c = Config::default();
    c.download.max_concurrent_tasks = 0;
    assert_eq!(store.save(&c).unwrap_err().code, ErrorCode::CfgInvalid);
}

#[test]
fn ass_styles_are_validated() {
    let bad = |f: &dyn Fn(&mut Config)| {
        let mut c = Config::default();
        f(&mut c);
        c.validate().unwrap_err().key
    };
    Config::default().validate().unwrap();
    assert_eq!(
        bad(&|c| c.extras.danmaku_style.font = "黑体,Arial".into()),
        "extras.danmaku_style.font"
    );
    assert_eq!(
        bad(&|c| c.extras.danmaku_style.opacity = 5),
        "extras.danmaku_style.opacity"
    );
    assert_eq!(
        bad(&|c| c.extras.danmaku_style.scroll_duration = f64::NAN),
        "extras.danmaku_style.scroll_duration"
    );
    assert_eq!(
        bad(&|c| c.extras.subtitle_style.primary = "#ffffff".into()),
        "extras.subtitle_style.primary"
    );
    assert_eq!(
        bad(&|c| c.extras.subtitle_style.alignment = 0),
        "extras.subtitle_style.alignment"
    );
}

#[test]
fn file_without_version_is_current() {
    let dir = TempDir::new("noversion");
    let store = ConfigStore::new(&dir.0);
    std::fs::write(store.path(), "[naming]\ncompat_260 = false\n").unwrap();
    let loaded = store.load_or_init("zh-CN").unwrap();
    assert!(!loaded.config.naming.compat_260);
    assert_eq!(loaded.migrated_from, None);
}

#[test]
fn json_schema_snapshot() {
    // 键排序：serde_json 的 preserve_order 会经 cargo 的 feature 统一化被其他 crate 打开，快照不应受此影响
    insta::with_settings!({ sort_maps => true }, {
        insta::assert_json_snapshot!(config_schema());
    });
}
