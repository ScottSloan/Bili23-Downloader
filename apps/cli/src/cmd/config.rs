//! `config`（P4 清单 Q8）：查看、设置、重置、schema、路径、导出（不含凭据）。

use std::path::Path;

use bili23_app::App;
use bili23_domain::{CoreError, ErrorCode};
use serde_json::{Value, json};

use crate::cli::ConfigCmd;
use crate::ctx::Ctx;
use crate::{exit, t};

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
                    c.note(t!(c.lang, "重启后生效"));
                }
            });
        }
        ConfigCmd::Reset { key } => {
            let ch = app.config_reset(key.as_deref()).await?;
            ctx.result(&ch, |c| {
                if ch.key.is_empty() {
                    c.out(t!(c.lang, "已恢复全部默认值（附加文件限定词保留）"));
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
                c.out(&t!(c.lang, "配置文件  {0}", file));
                c.out(&t!(c.lang, "配置目录  {0}", p.config));
                c.out(&t!(c.lang, "数据目录  {0}", p.data));
                c.out(&t!(c.lang, "缓存目录  {0}", p.cache));
                c.out(&t!(c.lang, "日志目录  {0}", p.logs));
            });
        }
        ConfigCmd::NamingVariables => {
            let vars = app.naming_variables().await;
            ctx.result(&vars, |c| {
                for v in &vars {
                    let sample = pretty(&serde_json::to_value(&v.sample).unwrap_or_default());
                    c.out(&format!("{{{}}}  {sample}", v.name));
                }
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
                ctx.result(&v, |c| c.out(&t!(c.lang, "已导出到 {0}", path.display())));
            } else {
                let v = json!({"toml": text});
                ctx.result(&v, |c| c.out(text.trim_end()));
            }
        }
        ConfigCmd::Import { file } => import(ctx, &app, &file).await?,
        ConfigCmd::ProxyPassword { clear } => proxy_password(ctx, &app, clear).await?,
    }
    Ok(exit::OK)
}

async fn import(ctx: &mut Ctx, app: &App, file: &Path) -> Result<(), CoreError> {
    let text = if file.as_os_str() == "-" {
        ctx.stdin_text()
    } else {
        std::fs::read_to_string(file).map_err(|e| {
            let code = if e.kind() == std::io::ErrorKind::NotFound {
                ErrorCode::IoNotFound
            } else {
                ErrorCode::IoOther
            };
            CoreError::new(code, e.to_string()).with("path", file.to_string_lossy().into_owned())
        })?
    };
    let r = app.config_import(&text).await?;
    ctx.result(&r, |c| {
        c.out(t!(c.lang, "已导入配置"));
        if let Some(b) = &r.backup {
            c.out(&t!(c.lang, "原来的配置备份在 {0}", b));
        }
        if !r.unknown_keys.is_empty() {
            c.out(&t!(
                c.lang,
                "没有导入不认识的键：{0}",
                r.unknown_keys.join(t!(c.lang, "、"))
            ));
        }
        if !r.dropped_bindings.is_empty() {
            c.out(&t!(
                c.lang,
                "本机没有对应的自定义命名规则，已改回内置规则：{0}",
                r.dropped_bindings.join(t!(c.lang, "、"))
            ));
        }
    });
    Ok(())
}

async fn proxy_password(ctx: &mut Ctx, app: &App, clear: bool) -> Result<(), CoreError> {
    let password = if clear {
        None
    } else {
        // 走标准输入，不接受命令行参数：参数会留在 shell 历史和进程列表里
        let Some(p) = ctx.stdin_lines().into_iter().next() else {
            return Err(CoreError::new(
                ErrorCode::ArgInvalid,
                "no password on standard input",
            ));
        };
        Some(p)
    };
    app.set_proxy_password(password).await?;
    ctx.result(&json!({"saved": !clear}), |c| {
        c.out(if clear {
            t!(c.lang, "已清除代理密码")
        } else {
            t!(c.lang, "代理密码已存进系统凭据库")
        });
    });
    Ok(())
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
