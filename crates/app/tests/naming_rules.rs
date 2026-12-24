//! 命名规则库（P5-04、P5-22）：保存、绑定、删除、预览、转换。

use bili23_app::naming_rules::RuleDraft;
use bili23_app::{App, AppOptions, MemorySecrets};
use bili23_domain::{ErrorCode, NamingContext};
use bili23_naming::RuleOptions;
use std::sync::Arc;

fn app(dir: &std::path::Path) -> App {
    App::start(AppOptions {
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(MemorySecrets::default())),
        ..AppOptions::default()
    })
    .unwrap()
}

async fn draft(a: &App, name: &str, text: &str) -> RuleDraft {
    RuleDraft {
        id: None,
        name: name.into(),
        template: a.naming_parse_text(text).await.unwrap(),
        options: RuleOptions::default(),
    }
}

#[tokio::test]
async fn save_bind_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let book = a.naming_rules().await.unwrap();
    assert_eq!(
        book.rules.len(),
        14,
        "12 个上下文加“媒体服务器”“以单视频下载”"
    );
    assert!(book.rules.iter().all(|r| r.builtin));
    assert_eq!(book.bindings[&NamingContext::Bangumi], "builtin.bangumi");

    let mut d = draft(&a, " 按季 ", "{season_title}/{episode_title}").await;
    let saved = a.naming_rule_save(d.clone()).await.unwrap();
    assert_eq!(saved.rule.name, "按季");
    let id = saved.rule.id.clone();
    let book = a
        .naming_bind(NamingContext::Bangumi, Some(&id))
        .await
        .unwrap();
    assert_eq!(book.bindings[&NamingContext::Bangumi], id);

    // 修改沿用同一个 ID；重新打开后规则与绑定都还在
    d.id = Some(id.clone());
    d.template = a.naming_parse_text("{episode_title}").await.unwrap();
    a.naming_rule_save(d).await.unwrap();
    drop(a);
    let a = app(tmp.path());
    let book = a.naming_rules().await.unwrap();
    assert_eq!(book.rules.len(), 15);
    assert_eq!(book.rules[0].text, "{episode_title}");
    assert_eq!(book.bindings[&NamingContext::Bangumi], id);

    // 删除时一并解除绑定
    let book = a.naming_rule_delete(&id).await.unwrap();
    assert_eq!(book.rules.len(), 14);
    assert_eq!(book.bindings[&NamingContext::Bangumi], "builtin.bangumi");
}

#[tokio::test]
async fn rejects_bad_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let bad = |r: Result<_, bili23_domain::CoreError>| {
        assert_eq!(r.unwrap_err().code, ErrorCode::ArgInvalidNamingRule);
    };
    // 未知变量、时间变量没有日期格式、没有文件名
    for text in ["{nope}", "{pub_time}", "{leaf_title}/"] {
        bad(a
            .naming_rule_save(draft(&a, "x", text).await)
            .await
            .map(drop));
    }
    // 不能改内置规则，不能绑定、删除不存在的规则
    let mut d = draft(&a, "x", "{leaf_title}").await;
    d.id = Some("builtin.normal".into());
    bad(a.naming_rule_save(d).await.map(drop));
    bad(a
        .naming_bind(NamingContext::Normal, Some("nope"))
        .await
        .map(drop));
    bad(a.naming_rule_delete("builtin.normal").await.map(drop));
    let e = a.naming_parse_text("ab{leaf_title").await.unwrap_err();
    assert_eq!(e.context["syntax"], "unclosed_var");
}

#[tokio::test]
async fn broken_file_is_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let path = a.config_path().with_file_name("naming-rules.json");
    std::fs::write(&path, "{ 手改坏了").unwrap();
    assert_eq!(
        a.naming_rules().await.unwrap_err().code,
        ErrorCode::CfgInvalid
    );
    let d = draft(&a, "x", "{leaf_title}").await;
    assert!(a.naming_rule_save(d).await.is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ 手改坏了");
}

#[tokio::test]
async fn preview_and_import() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let t = a
        .naming_parse_text("{collection_title}/<{section_title}/>{leaf_title}")
        .await
        .unwrap();
    let p = a
        .naming_preview(&t, RuleOptions::default(), &[NamingContext::Collection])
        .await;
    assert!(p.valid);
    assert_eq!(p.samples.len(), 2);
    assert_eq!(p.samples[0].segments.len(), 3);
    // 没有章节的条目少一层目录
    assert!(p.samples[1].minimal);
    assert_eq!(p.samples[1].segments.len(), 2);

    // 有错误时不渲染，只给诊断
    let t = a.naming_parse_text("{nope}").await.unwrap();
    let p = a
        .naming_preview(&t, RuleOptions::default(), &[NamingContext::Normal])
        .await;
    assert!(!p.valid && p.samples.is_empty() && !p.diagnostics.is_empty());

    let r = a.naming_import_v2("{leaf_title}_{p:02d}").await;
    assert_eq!(r.text.as_deref(), Some("{leaf_title}_{p|pad:2}"));
    assert_eq!(
        a.naming_variables()
            .await
            .iter()
            .find(|v| v.name == "episode_number")
            .unwrap()
            .availability[&NamingContext::Normal],
        bili23_naming::catalog::Availability::Never
    );
}
