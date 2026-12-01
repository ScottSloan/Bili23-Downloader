//! `config`（P4 清单 Q8）：查看、设置、重置、schema、路径、导出（不含凭据）。

use bili23_domain::{CoreError, ErrorCode};
use serde_json::{Value, json};

use crate::cli::ConfigCmd;
use crate::ctx::Ctx;
use crate::exit;

/// 命令行上的值：能按 JSON 解析就按 JSON（`3`、`true`、`null`、`"x"`、`[…]`），否则当作字符串。
pub(crate) fn parse_value(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.to_owned()))
}

fn pretty(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

pub async fn run(ctx: &mut Ctx, c: ConfigCmd) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    match c {
        ConfigCmd::Get { key } => {
            let v = app.config_get(key.as_deref()).await?;
            ctx.result(&v, |c| c.out(&pretty(&v)));
        }
        ConfigCmd::Set { key, value } => {
            let ch = app.config_set(&key, parse_value(&value)).await?;
            ctx.result(&ch, |c| {
                c.out(&format!("{} = {}", ch.key, pretty(&ch.value)));
                if ch.restart_required {
                    c.note("下次启动时生效。");
                }
            });
        }
        ConfigCmd::Reset { key } => {
            let ch = app.config_reset(key.as_deref()).await?;
            ctx.result(&ch, |c| {
                if ch.key.is_empty() {
                    c.out("已恢复全部默认值（附加文件限定词保留）");
                } else {
                    c.out(&format!("{} = {}", ch.key, pretty(&ch.value)));
                }
            });
        }
        ConfigCmd::Schema => {
            let s = app.config_schema().await;
            ctx.result(&s, |c| c.out(&pretty(&s)));
        }
        ConfigCmd::Path => {
            let p = app.paths();
            let file = app.config_path().to_string_lossy().into_owned();
            let v = json!({"config_file": file, "paths": p});
            ctx.result(&v, |c| {
                c.out(&format!("配置文件  {file}"));
                c.out(&format!("配置目录  {}", p.config));
                c.out(&format!("数据目录  {}", p.data));
                c.out(&format!("缓存目录  {}", p.cache));
                c.out(&format!("日志目录  {}", p.logs));
            });
        }
        ConfigCmd::Export { output } => {
            let text = app.config_export().await;
            if let Some(path) = output {
                std::fs::write(&path, &text).map_err(|e| {
                    CoreError::new(ErrorCode::IoOther, e.to_string())
                        .with("path", path.to_string_lossy().into_owned())
                })?;
                let v = json!({"path": path.to_string_lossy()});
                ctx.result(&v, |c| c.out(&format!("已导出到 {}", path.display())));
            } else {
                let v = json!({"toml": text});
                ctx.result(&v, |c| c.out(text.trim_end()));
            }
        }
    }
    Ok(exit::OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(parse_value("3"), json!(3));
        assert_eq!(parse_value("true"), json!(true));
        assert_eq!(parse_value("null"), Value::Null);
        assert_eq!(parse_value("D:/x"), json!("D:/x"));
        assert_eq!(parse_value("\"7\""), json!("7"));
        assert_eq!(parse_value("[\"ass\"]"), json!(["ass"]));
    }
}
