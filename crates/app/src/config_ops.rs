//! 配置用例（ADR-006 §2 `config.*`；P4 清单第 3 项、Q8，P4-03、P4-08）。
//!
//! 以**点分键**与 JSON 值为界面（`download.max_concurrent_tasks` → `3`），键是否存在按配置的 JSON Schema 判断，
//! 取值经 serde 与 `Config::validate` 校验后写回：写回只保存与默认值不同的键，保留用户的注释与排版（`bili23-store`）。
//! 命名规则库不在这里（P5）。

use bili23_domain::{ConfigChange, ConfigImport, CoreError, ErrorCode};
use bili23_store::{Config, ConfigStore};
use serde_json::{Map, Value};

use crate::App;

/// 修改后要重启才生效的键（HTTP 客户端与调度参数在启动时建立；并发数、限速运行中生效）。
fn needs_restart(old: &Config, new: &Config) -> bool {
    old.network != new.network
        || old.download.connections_per_task != new.download.connections_per_task
        || old.download.fallback_other_codec != new.download.fallback_other_codec
        || old.download.auto_retry_max_attempts != new.download.auto_retry_max_attempts
}

/// 凭据库的操作可能阻塞（系统弹窗、D-Bus），放到阻塞线程上。
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CoreError> {
    tokio::task::spawn_blocking(f)
        .await
        .unwrap_or_else(|e| Err(CoreError::new(ErrorCode::Internal, e.to_string())))
}

fn unknown_key(key: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgInvalid, "unknown config key").with("key", key.to_owned())
}

fn to_json(c: &Config) -> Value {
    serde_json::to_value(c).unwrap_or(Value::Null)
}

/// 解开 schema 中的 `$ref`（只支持本文档内的 `#/$defs/…`）。
fn resolve<'a>(root: &'a Value, node: &'a Value) -> &'a Value {
    let mut n = node;
    for _ in 0..8 {
        match n.get("$ref").and_then(Value::as_str) {
            Some(r) => match r
                .strip_prefix("#/$defs/")
                .and_then(|name| root["$defs"].get(name))
            {
                Some(d) => n = d,
                None => return n,
            },
            None => return n,
        }
    }
    n
}

/// 点分键是否是配置中的键（按 JSON Schema：结构体的字段、映射的任意键）。
pub(crate) fn schema_has_key(schema: &Value, key: &str) -> bool {
    schema_node(schema, key).is_some()
}

/// 键的类型是不是数组（含可以不设置的数组）。
fn is_array_key(schema: &Value, key: &str) -> bool {
    let typed = |n: &Value| match n.get("type") {
        Some(Value::String(t)) => t == "array",
        Some(Value::Array(ts)) => ts.iter().any(|t| t == "array"),
        _ => false,
    };
    schema_node(schema, key).is_some_and(|n| {
        let n = resolve(schema, n);
        typed(n)
            || ["anyOf", "oneOf"].iter().any(|k| {
                n.get(*k)
                    .and_then(Value::as_array)
                    .is_some_and(|vs| vs.iter().any(|v| typed(resolve(schema, v))))
            })
    })
}

/// 点分键在 JSON Schema 中的节点。
fn schema_node<'a>(schema: &'a Value, key: &str) -> Option<&'a Value> {
    let mut node = schema;
    for seg in key.split('.') {
        if seg.is_empty() {
            return None;
        }
        let n = resolve(schema, node);
        if let Some(p) = n.get("properties").and_then(|p| p.get(seg)) {
            node = p;
            continue;
        }
        if let Some(ap) = n.get("additionalProperties").filter(|a| a.is_object()) {
            node = ap;
            continue;
        }
        // Option<结构体>：anyOf / oneOf 中带 properties 的那一支
        let alt = ["anyOf", "oneOf"].iter().find_map(|k| {
            n.get(*k)?.as_array()?.iter().find_map(|v| {
                let v = resolve(schema, v);
                v.get("properties").and_then(|p| p.get(seg))
            })
        });
        node = alt?;
    }
    Some(node)
}

fn get_path<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(v, |n, seg| n.get(seg))
}

fn set_path(v: &mut Value, key: &str, value: Option<Value>) {
    let segs: Vec<&str> = key.split('.').collect();
    let mut node = v;
    for seg in &segs[..segs.len() - 1] {
        if !node.get(*seg).is_some_and(Value::is_object) {
            node[*seg] = Value::Object(Map::new());
        }
        node = &mut node[*seg];
    }
    let last = segs[segs.len() - 1];
    if let Some(obj) = node.as_object_mut() {
        match value {
            Some(x) if !x.is_null() => {
                obj.insert(last.to_owned(), x);
            }
            _ => {
                obj.remove(last);
            }
        }
    }
}

impl App {
    fn config_store(&self) -> ConfigStore {
        ConfigStore::new(&self.inner.paths.config)
    }

    /// 写回并替换内存中的配置；运行中可以生效的项（并发数、限速）立即应用。`new` 以 [`App::saved_config`]
    /// 为底稿，本次运行的临时代理（`--proxy`）不写进文件，写完后在内存中重新套上（P5-28）。
    pub(crate) fn commit_config(&self, key: &str, new: Config) -> Result<ConfigChange, CoreError> {
        let _io = self
            .inner
            .config_io
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let old = self.saved_config();
        let store = self.config_store();
        store.save(&new)?;
        bili23_platform::perm::harden_file(&store.path());
        let value = if key.is_empty() {
            to_json(&new)
        } else {
            get_path(&to_json(&new), key)
                .cloned()
                .unwrap_or(Value::Null)
        };
        let restart_required = needs_restart(&old, &new);
        tracing::info!(key, restart_required, "config changed");
        self.adopt_config(new);
        Ok(ConfigChange {
            key: key.to_owned(),
            value,
            restart_required,
        })
    }

    /// 换成配置文件中的内容 `new`，运行中可以生效的项立即应用。
    fn adopt_config(&self, new: Config) {
        let mut effective = new;
        if let Some((applied, saved)) = self
            .inner
            .proxy_override
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_mut()
        {
            *saved = std::mem::replace(&mut effective.network.proxy, applied.clone());
        }
        *self
            .inner
            .config
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = effective;
        self.task_apply_limits();
        self.inner.library_wake.notify_one();
        self.inner.config_rev.send_modify(|n| *n += 1);
    }

    /// 配置变化的通知：每次写回或重新读取到新内容后更新。
    pub fn config_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.config_rev.subscribe()
    }

    /// 重新读取别的进程（界面、命令行）改过的配置与登录状态。长时间运行的宿主（MCP）在每次使用之前调用；
    /// 没有变化时只读两个小文件。读不了的沿用原来的，只记日志。要重启才生效的项（代理、HTTP/2 等）仍然要重启。
    pub async fn reload_external(&self) {
        match self.reload_config() {
            Ok(false) => {}
            Ok(true) => tracing::info!("config changed by another process"),
            Err(e) => {
                tracing::warn!(code = %e.code, dev_message = %e.dev_message, "failed to reload config");
            }
        }
        self.reload_login().await;
    }

    fn reload_config(&self) -> Result<bool, CoreError> {
        let _io = self
            .inner
            .config_io
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let store = self.config_store();
        // 文件不在时不新建
        if !store.path().exists() {
            return Ok(false);
        }
        let new = store.load_or_init(&self.inner.locale)?.config;
        if new == self.saved_config() {
            return Ok(false);
        }
        self.adopt_config(new);
        Ok(true)
    }

    /// `config.get`：整份配置（`key` 为 `None`）或一个键的值（JSON）。可选的键没有设置时为 `null`。
    /// 读的是配置文件中的值，不含本次运行的临时覆盖（`--proxy`）。
    ///
    /// # Errors
    ///
    /// 不认识的键（`ARG_INVALID`，`context.key`）。
    pub async fn config_get(&self, key: Option<&str>) -> Result<Value, CoreError> {
        let v = to_json(&self.saved_config());
        let Some(key) = key else { return Ok(v) };
        if !schema_has_key(&bili23_store::config_schema(), key) {
            return Err(unknown_key(key));
        }
        Ok(get_path(&v, key).cloned().unwrap_or(Value::Null))
    }

    /// `config.set`：设置一个键。`null` 表示清除可选的键（例如 `download.default_dir`）。
    ///
    /// # Errors
    ///
    /// 不认识的键（`ARG_INVALID`）；类型不对或取值超出范围（`CFG_INVALID`，`context.key`）；写文件失败（`IO_*`）。
    pub async fn config_set(&self, key: &str, value: Value) -> Result<ConfigChange, CoreError> {
        let schema = bili23_store::config_schema();
        if key == "schema_version" || !schema_has_key(&schema, key) {
            return Err(unknown_key(key));
        }
        let mut tree = to_json(&self.saved_config());
        // 数组类的键接受逗号分隔的写法（`ass,xml`），不必写成 JSON 数组；空字符串表示清空
        let value = match value {
            Value::String(s) if is_array_key(&schema, key) => Value::Array(
                s.split(',')
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .map(|x| Value::String(x.to_owned()))
                    .collect(),
            ),
            v => v,
        };
        set_path(&mut tree, key, Some(value));
        let new: Config = serde_json::from_value(tree).map_err(|e| {
            CoreError::new(ErrorCode::CfgInvalid, e.to_string()).with("key", key.to_owned())
        })?;
        new.validate().map_err(|i| {
            CoreError::new(ErrorCode::CfgInvalid, i.reason)
                .with("key", i.key)
                .with("requested_key", key.to_owned())
        })?;
        let change = self.commit_config(key, new)?;
        self.recheck_environment(Some(key)).await;
        Ok(change)
    }

    /// `config.reset`：把一个键（或整份配置）恢复为默认值。附加文件限定词（W4：首次运行时按语言写入）不随整份重置改变。
    ///
    /// # Errors
    ///
    /// 不认识的键（`ARG_INVALID`）、写文件失败（`IO_*`）。
    pub async fn config_reset(&self, key: Option<&str>) -> Result<ConfigChange, CoreError> {
        let current = self.saved_config();
        let new = match key {
            None => Config {
                naming: bili23_store::config::Naming {
                    qualifiers: current.naming.qualifiers.clone(),
                    ..Config::default().naming
                },
                ..Config::default()
            },
            Some(k) => {
                if k == "schema_version" || !schema_has_key(&bili23_store::config_schema(), k) {
                    return Err(unknown_key(k));
                }
                let default = get_path(&to_json(&Config::default()), k).cloned();
                let mut tree = to_json(&current);
                set_path(&mut tree, k, default);
                serde_json::from_value(tree).map_err(|e| {
                    CoreError::new(ErrorCode::Internal, e.to_string()).with("key", k.to_owned())
                })?
            }
        };
        let change = self.commit_config(key.unwrap_or_default(), new)?;
        self.recheck_environment(key).await;
        Ok(change)
    }

    /// `config.schema`：配置的 JSON Schema（GUI 设置页、CLI 的说明）。
    pub async fn config_schema(&self) -> Value {
        bili23_store::config_schema()
    }

    /// `config.export`：完整的 TOML 文本，不含任何凭据字段（P4 清单 Q8）。
    pub async fn config_export(&self) -> String {
        bili23_store::export_toml(&self.saved_config())
    }

    /// `config.import`：用一份导出的配置替换现有配置（P5-23）。先迁移、校验，全部通过才写入；写入之前备份现有的配置文件。
    ///
    /// 导出的配置不含凭据，所以代理用户名在文本里没有时沿用现有的；附加文件限定词同样。自定义命名规则不在配置里，
    /// 绑定到本机没有的规则时改回内置规则。
    ///
    /// # Errors
    ///
    /// 不是合法的 TOML、取值不合法（`CFG_INVALID`）、版本高于本程序（`CFG_VERSION_TOO_NEW`）、迁移失败
    /// （`CFG_MIGRATION_FAILED`）；读写文件失败（`IO_*`）。出错时现有配置不变。
    pub async fn config_import(&self, text: &str) -> Result<ConfigImport, CoreError> {
        let store = self.config_store();
        let imported = store.parse_import(text)?;
        let current = self.saved_config();
        let mut new = imported.config;
        if !imported.has_qualifiers {
            new.naming.qualifiers = current.naming.qualifiers;
        }
        if new.network.proxy.username.is_none() {
            new.network.proxy.username = current.network.proxy.username;
        }
        let known: std::collections::HashSet<String> = self
            .naming_rules()
            .await?
            .rules
            .into_iter()
            .map(|r| r.rule.id)
            .collect();
        let dropped_bindings: Vec<String> = new
            .naming
            .bindings
            .iter()
            .filter(|(_, id)| !known.contains(*id))
            .map(|(ctx, _)| ctx.clone())
            .collect();
        for ctx in &dropped_bindings {
            new.naming.bindings.remove(ctx);
        }
        let backup = store.backup_before_import()?;
        if let Some(p) = &backup {
            bili23_platform::perm::harden_file(p);
        }
        let change = self.commit_config("", new)?;
        self.recheck_environment(None).await;
        Ok(ConfigImport {
            restart_required: change.restart_required,
            migrated_from: imported.migrated_from,
            unknown_keys: imported.unknown_keys,
            dropped_bindings,
            backup: backup.map(|p| p.to_string_lossy().into_owned()),
        })
    }

    /// `config.proxy_password.status`：凭据库里有没有代理密码（只说有没有，不返回内容）。
    ///
    /// # Errors
    ///
    /// 凭据库不可用（`IO_SECRET_UNAVAILABLE`）。
    pub async fn proxy_password_saved(&self) -> Result<bool, CoreError> {
        let vault = self.inner.vault.clone();
        let v = blocking(move || vault.raw_get(crate::PROXY_SECRET)).await?;
        Ok(v.is_some())
    }

    /// `config.proxy_password.set`：把手动代理的密码存进系统凭据库；`None` 或空串表示清除。重启后生效。
    ///
    /// # Errors
    ///
    /// 凭据库不可用（`IO_SECRET_UNAVAILABLE`）。
    pub async fn set_proxy_password(&self, password: Option<String>) -> Result<(), CoreError> {
        let vault = self.inner.vault.clone();
        blocking(move || vault.raw_set(crate::PROXY_SECRET, password.as_deref())).await
    }

    /// 配置文件的路径。
    pub fn config_path(&self) -> std::path::PathBuf {
        self.config_store().path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_by_schema() {
        let s = bili23_store::config_schema();
        for k in [
            "download",
            "download.max_concurrent_tasks",
            "download.default_dir",
            "network.proxy.url",
            "naming.qualifiers.danmaku",
            "naming.bindings.ugc_single",
            "library.dedup.same_variant",
            "update.skipped_version",
        ] {
            assert!(schema_has_key(&s, k), "{k}");
        }
        for k in [
            "nope",
            "download.nope",
            "download..x",
            "",
            "library.dedup.x",
        ] {
            assert!(!schema_has_key(&s, k), "{k}");
        }
    }

    #[test]
    fn paths() {
        let mut v = serde_json::json!({"a": {"b": 1}});
        set_path(&mut v, "a.c.d", Some(serde_json::json!(2)));
        assert_eq!(get_path(&v, "a.c.d"), Some(&serde_json::json!(2)));
        set_path(&mut v, "a.b", None);
        assert_eq!(get_path(&v, "a.b"), None);
        set_path(&mut v, "a.c.d", Some(Value::Null));
        assert_eq!(get_path(&v, "a.c.d"), None);
    }
}
