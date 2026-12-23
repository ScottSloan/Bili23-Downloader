//! 配置文件的读取、迁移与写回（ADR-002 §5、ADR-003 §4；P1 执行清单第 7 项）。
//!
//! - 读到**更高版本**的配置时报 `CFG_VERSION_TOO_NEW`，不覆盖文件；
//! - 低版本：先备份为 `config.toml.v{旧版本}.{Unix 秒}.bak`，再按迁移链逐级升级并写回；
//! - 写回时用 `toml_edit` 按键更新，保留用户的注释和排版；本程序不认识的键原样保留（向前兼容）；
//! - 写文件一律"临时文件 + rename"，中途失败不会留下半个文件。
//!
//! store 不依赖 platform（D5），配置目录由调用方（P2 的 `bili23-app`）传入。

use std::path::{Path, PathBuf};

use bili23_domain::{CoreError, ErrorCode};
use serde::de::DeserializeOwned;
use toml_edit::{DocumentMut, Item, Table};

use crate::config::{Config, Language, Qualifiers, SCHEMA_VERSION};

/// 配置文件名。
pub const FILE_NAME: &str = "config.toml";

/// 一步迁移：把 `from` 版本的文档改写为 `from + 1` 版本（`schema_version` 由框架更新）。
#[derive(Clone, Copy)]
pub struct Migration {
    /// 起始版本
    pub from: u32,
    /// 改写函数；失败时返回英文原因
    pub run: fn(&mut DocumentMut) -> Result<(), String>,
}

impl std::fmt::Debug for Migration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Migration")
            .field("from", &self.from)
            .finish_non_exhaustive()
    }
}

/// 内置的迁移链。v1 是第一个版本，暂时为空。
pub const MIGRATIONS: &[Migration] = &[];

/// 读取结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// 合并默认值之后的配置
    pub config: Config,
    /// 是否是首次运行（新建了配置文件）
    pub created: bool,
    /// 发生了迁移时的原始版本
    pub migrated_from: Option<u32>,
    /// 迁移前的备份文件
    pub backup: Option<PathBuf>,
    /// 本程序不认识的键（原样保留，供诊断提示）
    pub unknown_keys: Vec<String>,
}

/// 解析一份要导入的配置文本的结果（`config import`）。
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// 合并默认值之后的配置（已校验）
    pub config: Config,
    /// 发生了迁移时的原始版本
    pub migrated_from: Option<u32>,
    /// 本程序不认识的键（不会导入）
    pub unknown_keys: Vec<String>,
    /// 文本里有没有附加文件限定词（没有时应沿用现有的）
    pub has_qualifiers: bool,
}

/// 配置存储。
#[derive(Debug, Clone)]
pub struct ConfigStore {
    dir: PathBuf,
    migrations: Vec<Migration>,
    current: u32,
}

pub(crate) fn io_err(e: &std::io::Error, path: &Path) -> CoreError {
    let code = match e.kind() {
        std::io::ErrorKind::PermissionDenied => ErrorCode::IoPermission,
        std::io::ErrorKind::NotFound => ErrorCode::IoNotFound,
        _ => ErrorCode::IoOther,
    };
    CoreError::new(code, e.to_string()).with("path", path.to_string_lossy().into_owned())
}

/// 字节偏移 → 从 1 开始的行号与列号（列按字符计）。
fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, col)
}

fn invalid(path: &Path, msg: impl Into<String>) -> CoreError {
    CoreError::new(ErrorCode::CfgInvalid, msg).with("path", path.to_string_lossy().into_owned())
}

/// 原子写入：先写同目录下的临时文件，再改名覆盖。
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), CoreError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| io_err(&e, dir))?;
    }
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    std::fs::write(&tmp, text).map_err(|e| io_err(&e, &tmp))?;
    std::fs::rename(&tmp, path).map_err(|e| io_err(&e, path))
}

/// 用 `serde_ignored` 反序列化，同时收集不认识的键。
fn deserialize<T: DeserializeOwned>(text: &str) -> Result<(T, Vec<String>), toml::de::Error> {
    let de = toml::Deserializer::parse(text)?;
    let mut unknown = Vec::new();
    let v = serde_ignored::deserialize(de, |p| unknown.push(p.to_string()))?;
    Ok((v, unknown))
}

/// 所有配置项都有值时的表（用来判断"这个键是不是本程序认识的"）。
fn known_shape() -> toml::Table {
    let mut c = Config::default();
    c.download.default_dir = Some(PathBuf::from("."));
    c.download.speed_limit_mib_s = Some(1.0);
    c.network.proxy.url = Some(String::new());
    c.network.proxy.username = Some(String::new());
    c.update.skipped_version = Some(String::new());
    toml::Table::try_from(&c).expect("Config 总能转成 TOML")
}

/// `value` 相对 `default` 的差异；`naming.qualifiers` 总是保留（W4：必须显式落盘）。
fn diff(value: &toml::Table, default: &toml::Table, path: &str) -> toml::Table {
    let mut out = toml::Table::new();
    for (k, v) in value {
        let p = if path.is_empty() {
            k.clone()
        } else {
            format!("{path}.{k}")
        };
        if p == "naming.qualifiers" || p == "schema_version" {
            out.insert(k.clone(), v.clone());
            continue;
        }
        match (v, default.get(k)) {
            (toml::Value::Table(t), Some(toml::Value::Table(d))) => {
                let sub = diff(t, d, &p);
                if !sub.is_empty() {
                    out.insert(k.clone(), toml::Value::Table(sub));
                }
            }
            (v, Some(d)) if v == d => {}
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

fn to_edit_value(v: &toml::Value) -> toml_edit::Value {
    v.to_string()
        .parse()
        .expect("toml::Value 的文本形式总能被 toml_edit 解析")
}

/// 把差异表同步进文档：设置差异中的键（保留原有的注释）；删除本程序认识、但已回到默认值的键；不认识的键原样保留。
/// `known` 为空表时，表示这是一张由配置完全掌管的映射（例如 `naming.bindings`），其中不在差异里的键全部删除。
fn sync(doc: &mut Table, diff: &toml::Table, known: &toml::Table) {
    let owned_map = known.is_empty();
    let stale: Vec<String> = doc
        .iter()
        .map(|(k, _)| k.to_owned())
        .filter(|k| (owned_map || known.contains_key(k)) && !diff.contains_key(k))
        .filter(|k| !matches!(known.get(k), Some(toml::Value::Table(_))))
        .collect();
    for k in stale {
        doc.remove(&k);
    }
    for (k, known_v) in known {
        if let toml::Value::Table(known_sub) = known_v {
            let empty = toml::Table::new();
            let sub_diff = match diff.get(k) {
                Some(toml::Value::Table(t)) => t,
                _ => &empty,
            };
            if sub_diff.is_empty() && !doc.contains_key(k) {
                continue;
            }
            if !doc.get(k).is_some_and(Item::is_table) {
                let mut t = Table::new();
                t.set_implicit(true);
                doc.insert(k, Item::Table(t));
            }
            let sub = doc[k.as_str()].as_table_mut().expect("刚确认是表");
            sync(sub, sub_diff, known_sub);
            if sub.is_empty() {
                doc.remove(k);
            }
        }
    }
    for (k, v) in diff {
        if matches!(v, toml::Value::Table(_)) && known.get(k).is_some_and(toml::Value::is_table) {
            continue;
        }
        let mut new = to_edit_value(v);
        match doc.get_mut(k) {
            // 原地替换值：键（以及附着在键上的注释）保持不变，值的行尾注释也带过去
            Some(Item::Value(old)) => {
                *new.decor_mut() = old.decor().clone();
                *old = new;
            }
            _ => {
                doc.insert(k, Item::Value(new));
            }
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn has_qualifiers(doc: &DocumentMut) -> bool {
    doc.get("naming")
        .and_then(|n| n.get("qualifiers"))
        .is_some()
}

/// 把（迁移之后的）文档读成配置，同时给出不认识的键。
fn read_doc(doc: &DocumentMut, path: &Path) -> Result<(Config, Vec<String>), CoreError> {
    let text = doc.to_string();
    deserialize(&text).map_err(|e| {
        let (line, col) = e.span().map_or((0, 0), |s| line_col(&text, s.start));
        invalid(path, e.message().to_owned())
            .with("line", line)
            .with("column", col)
    })
}

/// 导出的配置文本开头的说明。
pub const EXPORT_HEADER: &str =
    "# Bili23 Downloader 3.x 配置导出。不含任何凭据（Cookie、代理用户名与密码都不在其中）。
";

/// 导出配置（`config export`，ledger 第 17 行后半；P4 清单 Q8）：完整的 TOML（含默认值），去掉凭据相关的字段——
/// 代理用户名，以及代理地址中的用户信息（`http://user:pass@host` → `http://host`）。代理密码与 Cookie 本来就只在凭据库中。
///
/// # Panics
///
/// 不会：`Config` 的每个字段都能表示为 TOML。
pub fn export_toml(config: &Config) -> String {
    let mut c = config.clone();
    c.network.proxy.username = None;
    if let Some(u) = c.network.proxy.url.as_mut()
        && let Some((scheme, rest)) = u.split_once("://")
        && let Some((_, host)) = rest.rsplit_once('@')
    {
        *u = format!("{scheme}://{host}");
    }
    let body = toml::to_string_pretty(&c).expect("Config 总能转成 TOML");
    format!("{EXPORT_HEADER}{body}")
}

impl ConfigStore {
    /// 配置目录下的配置存储。
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            migrations: MIGRATIONS.to_vec(),
            current: SCHEMA_VERSION,
        }
    }

    /// 指定迁移链与当前版本（测试迁移框架用）。
    #[doc(hidden)]
    pub fn with_migrations(
        dir: impl Into<PathBuf>,
        migrations: Vec<Migration>,
        current: u32,
    ) -> Self {
        Self {
            dir: dir.into(),
            migrations,
            current,
        }
    }

    /// 配置文件路径。
    pub fn path(&self) -> PathBuf {
        self.dir.join(FILE_NAME)
    }

    /// 只读出界面语言，不建文件、不迁移、不校验其余内容：CLI 的帮助文本要在启动 core 之前就知道语言。
    /// 没有配置文件、读不出来或没有设置时为"跟随系统"。
    pub fn peek_language(&self) -> Language {
        std::fs::read_to_string(self.path())
            .ok()
            .and_then(|t| t.parse::<toml_edit::DocumentMut>().ok())
            .and_then(|d| Some(d.get("ui")?.get("language")?.as_str()?.to_owned()))
            .and_then(|s| serde_json::from_value(s.into()).ok())
            .unwrap_or_default()
    }

    /// 读取配置；文件不存在时按界面语言新建（W4：附加文件限定词在此时写入，之后固定不变）。
    ///
    /// # Errors
    ///
    /// IO 失败返回 `IO_*`；文件不是合法的 TOML 或取值不合法时返回 `CFG_INVALID`（带键路径或行列号）；版本高于本程序时返回 `CFG_VERSION_TOO_NEW`；迁移失败返回 `CFG_MIGRATION_FAILED`。
    pub fn load_or_init(&self, locale: &str) -> Result<Loaded, CoreError> {
        let path = self.path();
        if !path.exists() {
            let mut config = Config::default();
            config.naming.qualifiers = Qualifiers::for_locale(locale);
            self.save(&config)?;
            return Ok(Loaded {
                config,
                created: true,
                migrated_from: None,
                backup: None,
                unknown_keys: Vec::new(),
            });
        }
        let text = std::fs::read_to_string(&path).map_err(|e| io_err(&e, &path))?;
        let (mut doc, version) = self.parse_doc(&text, &path)?;
        let (migrated_from, backup) = self.migrate(&mut doc, version, &path)?;
        let mut dirty = migrated_from.is_some();
        let has_qualifiers = has_qualifiers(&doc);
        let (mut config, unknown_keys) = read_doc(&doc, &path)?;
        // W4：旧文件里没有限定词时，按当前界面语言补写一次
        if !has_qualifiers {
            config.naming.qualifiers = Qualifiers::for_locale(locale);
            dirty = true;
        }
        config.schema_version = self.current;
        config
            .validate()
            .map_err(|i| invalid(&path, i.reason).with("key", i.key))?;
        if dirty {
            self.write_doc(&mut doc, &config)?;
        }
        Ok(Loaded {
            config,
            created: false,
            migrated_from,
            backup,
            unknown_keys,
        })
    }

    /// 解析一份要导入的配置文本（`config import`）：低版本先迁移，再校验取值；不写任何文件。
    ///
    /// # Errors
    ///
    /// 不是合法的 TOML 或取值不合法（`CFG_INVALID`，带键路径或行列号）；版本高于本程序（`CFG_VERSION_TOO_NEW`）；
    /// 迁移失败（`CFG_MIGRATION_FAILED`）。
    pub fn parse_import(&self, text: &str) -> Result<Imported, CoreError> {
        // 导入的是一段文本，错误里不带路径
        let no_path = |mut e: CoreError| {
            e.context.remove("path");
            e
        };
        let (mut doc, version) = self.parse_doc(text, Path::new("")).map_err(no_path)?;
        let migrated_from = (version < self.current).then_some(version);
        self.run_migrations(&mut doc, version)?;
        let (mut config, unknown_keys) = read_doc(&doc, Path::new("")).map_err(no_path)?;
        config.schema_version = self.current;
        config
            .validate()
            .map_err(|i| CoreError::new(ErrorCode::CfgInvalid, i.reason).with("key", i.key))?;
        Ok(Imported {
            config,
            migrated_from,
            unknown_keys,
            has_qualifiers: has_qualifiers(&doc),
        })
    }

    /// 导入之前备份现有的配置文件；还没有配置文件时为 `None`。
    ///
    /// # Errors
    ///
    /// 复制失败（`IO_*`）。
    pub fn backup_before_import(&self) -> Result<Option<PathBuf>, CoreError> {
        let path = self.path();
        if !path.exists() {
            return Ok(None);
        }
        let bak = self
            .dir
            .join(format!("{FILE_NAME}.import.{}.bak", now_secs()));
        std::fs::copy(&path, &bak).map_err(|e| io_err(&e, &bak))?;
        Ok(Some(bak))
    }

    /// 解析 TOML 并读出版本号；没有版本号时视为当前版本。
    fn parse_doc(&self, text: &str, path: &Path) -> Result<(DocumentMut, u32), CoreError> {
        let doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| {
            let (line, col) = e.span().map_or((0, 0), |s| line_col(text, s.start));
            invalid(path, e.message().to_owned())
                .with("line", line)
                .with("column", col)
        })?;
        let version = match doc.get("schema_version") {
            None => self.current,
            Some(item) => item
                .as_integer()
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| {
                    invalid(path, "schema_version must be a non-negative integer")
                        .with("key", "schema_version")
                })?,
        };
        if version > self.current {
            return Err(CoreError::new(
                ErrorCode::CfgVersionTooNew,
                "config was written by a newer version",
            )
            .with("path", path.to_string_lossy().into_owned())
            .with("found", version)
            .with("supported", self.current));
        }
        Ok((doc, version))
    }

    /// 低版本时：先备份，再按迁移链逐级升级。返回（原始版本，备份文件）。
    fn migrate(
        &self,
        doc: &mut DocumentMut,
        version: u32,
        path: &Path,
    ) -> Result<(Option<u32>, Option<PathBuf>), CoreError> {
        if version >= self.current {
            return Ok((None, None));
        }
        let bak = self
            .dir
            .join(format!("{FILE_NAME}.v{version}.{}.bak", now_secs()));
        std::fs::copy(path, &bak).map_err(|e| io_err(&e, &bak))?;
        self.run_migrations(doc, version)
            .map_err(|e| e.with("backup", bak.to_string_lossy().into_owned()))?;
        Ok((Some(version), Some(bak)))
    }

    fn run_migrations(&self, doc: &mut DocumentMut, version: u32) -> Result<(), CoreError> {
        for step in version..self.current {
            let m = self
                .migrations
                .iter()
                .find(|m| m.from == step)
                .ok_or_else(|| {
                    CoreError::new(
                        ErrorCode::CfgMigrationFailed,
                        "no migration for this version",
                    )
                    .with("from", step)
                })?;
            (m.run)(doc).map_err(|reason| {
                CoreError::new(ErrorCode::CfgMigrationFailed, reason).with("from", step)
            })?;
            doc["schema_version"] = toml_edit::value(i64::from(step + 1));
        }
        Ok(())
    }

    /// 保存配置：只写入与默认值不同的键，保留已有文件中的注释与不认识的键。
    ///
    /// # Errors
    ///
    /// 配置不合法时返回 `CFG_INVALID`；IO 失败返回 `IO_*`。
    pub fn save(&self, config: &Config) -> Result<(), CoreError> {
        let path = self.path();
        config
            .validate()
            .map_err(|i| invalid(&path, i.reason).with("key", i.key))?;
        let mut doc: DocumentMut = match std::fs::read_to_string(&path) {
            Ok(text) => text
                .parse()
                .map_err(|e: toml_edit::TomlError| invalid(&path, e.message().to_owned()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => DocumentMut::new(),
            Err(e) => return Err(io_err(&e, &path)),
        };
        self.write_doc(&mut doc, config)
    }

    fn write_doc(&self, doc: &mut DocumentMut, config: &Config) -> Result<(), CoreError> {
        let mut c = config.clone();
        c.schema_version = self.current;
        let value = toml::Table::try_from(&c).expect("Config 总能转成 TOML");
        let default = toml::Table::try_from(Config::default()).expect("Config 总能转成 TOML");
        let d = diff(&value, &default, "");
        sync(doc.as_table_mut(), &d, &known_shape());
        write_atomic(&self.path(), &doc.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_strips_credentials() {
        let mut c = Config::default();
        c.network.proxy.mode = crate::config::ProxyMode::Manual;
        c.network.proxy.url = Some("http://alice:secret@127.0.0.1:7890".into());
        c.network.proxy.username = Some("alice".into());
        let t = export_toml(&c);
        assert!(t.starts_with(EXPORT_HEADER));
        assert!(!t.contains("alice") && !t.contains("secret"), "{t}");
        assert!(t.contains("http://127.0.0.1:7890"));
        // 导出的文本能原样读回
        let back: Config = toml::from_str(t.trim_start_matches(EXPORT_HEADER)).unwrap();
        assert_eq!(
            back.network.proxy.url.as_deref(),
            Some("http://127.0.0.1:7890")
        );
        assert_eq!(back.download, c.download);
    }

    #[test]
    fn line_col_counts_chars() {
        assert_eq!(line_col("a\nbc", 3), (2, 2));
        assert_eq!(line_col("中x", "中".len()), (1, 2));
        assert_eq!(line_col("", 10), (1, 1));
    }

    #[test]
    fn diff_keeps_only_changes() {
        let mut c = Config::default();
        c.download.connections_per_task = 8;
        let v = toml::Table::try_from(&c).unwrap();
        let d = toml::Table::try_from(Config::default()).unwrap();
        let out = diff(&v, &d, "");
        assert_eq!(
            out["download"]["connections_per_task"].as_integer(),
            Some(8)
        );
        assert!(out.get("stream").is_none());
        assert!(out["naming"].get("qualifiers").is_some());
        assert!(out.contains_key("schema_version"));
    }

    #[test]
    fn migration_debug() {
        let m = Migration {
            from: 0,
            run: |_| Ok(()),
        };
        assert!(format!("{m:?}").contains("from: 0"));
    }
}
