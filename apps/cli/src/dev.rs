//! `bili23 dev …`：开发用子命令（P2 清单第 9 项）。
//!
//! 联网的命令（不带 `--replay` 的 `parse`、`login`）一律使用**临时的数据目录与内存中的凭据库**，
//! 不会写入正式的 3.x 数据目录和系统凭据库。

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use bili23_app::{App, AppOptions, Filter};
use bili23_domain::EventKind;
use clap::Subcommand;

/// 开发用子命令。
#[derive(Debug, Subcommand)]
pub enum DevCmd {
    /// 解析链接，按行输出 JSON（`{"ok": 解析结果}` / `{"error": 错误}`），供 `cargo xtask diff` 与 2.22 比对
    Parse {
        /// 链接
        #[arg(required = true)]
        urls: Vec<String>,
        /// 身份：anon / normal / vip（normal、vip 读取 golden-export 录入的测试账号 Cookie）
        #[arg(long, default_value = "anon")]
        identity: String,
        /// 回放目录（例如 fixtures/api/anon）；不给时联网
        #[arg(long)]
        replay: Option<PathBuf>,
        /// 页码
        #[arg(long, default_value_t = 1)]
        page: u32,
        /// 输出文件（JSON 数组）；不给时输出到标准输出（JSON Lines）
        #[arg(long)]
        out: Option<PathBuf>,
        /// 每条链接各写一个文件：`<目录>/<名字>.json`（名字由 --names 给出，与链接一一对应）
        #[arg(long, requires = "names")]
        out_dir: Option<PathBuf>,
        /// 与链接一一对应的名字（逗号分隔），配合 --out-dir
        #[arg(long, value_delimiter = ',')]
        names: Vec<String>,
        /// 链接之间的间隔（毫秒）；真实冒烟用 3000（R5 §8.2）
        #[arg(long, default_value_t = 0)]
        interval_ms: u64,
        /// 回放时把缺失的请求键写进这个文件（JSON Lines），供 `golden_export fetch` 补录
        #[arg(long)]
        record_missing: Option<PathBuf>,
        /// API 客户端允许 HTTP/2（P2 清单 Q4 的对比）
        #[arg(long)]
        http2: bool,
    },
    /// 打印"跟随系统"模式下实际采用的代理（ADR-003 的三平台实测）
    NetProbe,
    /// 登录（联网；凭据只放在内存中）
    #[command(subcommand)]
    Login(LoginCmd),
    /// 解析并下载（P3 验收用的驱动：长测、吞吐对照、真实产物比对；联网）
    Download(crate::dev_download::DownloadArgs),
    /// 列出数据目录中的任务（JSON Lines），最后在标准错误输出各状态的任务数
    Tasks {
        /// 数据目录（`dev download --data-dir` 用过的目录）
        #[arg(long)]
        data_dir: PathBuf,
        /// 只列出这个状态（例如 failed）
        #[arg(long)]
        state: Option<String>,
    },
}

/// 登录子命令。
#[derive(Debug, Subcommand)]
pub enum LoginCmd {
    /// 扫码登录：在终端打印二维码，状态变化时逐行输出
    Qr,
    /// 用测试账号的 Cookie 登录并打印账号信息
    Cookie {
        /// normal / vip
        #[arg(long, default_value = "normal")]
        identity: String,
    },
}

fn temp_data_dir(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bili23-dev-{tag}-{}", std::process::id()))
}

fn start(
    tag: &str,
    transport: Option<Arc<dyn bili23_app::DevTransport>>,
    http2: bool,
) -> Result<(App, PathBuf), String> {
    let dir = temp_data_dir(tag);
    std::fs::create_dir_all(dir.join("config")).map_err(|e| e.to_string())?;
    let mut cfg = String::from("schema_version = 1\n");
    if http2 {
        cfg.push_str("[network]\nhttp2 = true\n");
    }
    std::fs::write(dir.join("config").join("config.toml"), cfg).map_err(|e| e.to_string())?;
    let app = App::start(AppOptions {
        data_dir: Some(dir.clone()),
        locale: "zh-CN".into(),
        secrets: Some(Arc::new(bili23_app::MemorySecrets::default())),
        transport,
        program: "bili23 dev".into(),
        ..AppOptions::default()
    })
    .map_err(|e| e.to_string())?;
    Ok((app, dir))
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("错误：{msg}");
    ExitCode::from(2)
}

/// `parse` 子命令的参数。
struct ParseArgs {
    urls: Vec<String>,
    out_dir: Option<PathBuf>,
    names: Vec<String>,
    interval_ms: u64,
    identity: String,
    replay: Option<PathBuf>,
    page: u32,
    out: Option<PathBuf>,
    record_missing: Option<PathBuf>,
    http2: bool,
}

/// 运行子命令。
pub fn run(cmd: DevCmd) -> ExitCode {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => return fail(&e.to_string()),
    };
    rt.block_on(async move {
        match cmd {
            DevCmd::Parse {
                urls,
                identity,
                replay,
                page,
                out,
                out_dir,
                names,
                interval_ms,
                record_missing,
                http2,
            } => {
                parse(ParseArgs {
                    urls,
                    out_dir,
                    names,
                    interval_ms,
                    identity,
                    replay,
                    page,
                    out,
                    record_missing,
                    http2,
                })
                .await
            }
            DevCmd::NetProbe => match start("probe", None, false) {
                Ok((app, dir)) => {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&app.dev_net_probe()).unwrap_or_default()
                    );
                    let _ = std::fs::remove_dir_all(dir);
                    ExitCode::SUCCESS
                }
                Err(e) => fail(&e),
            },
            DevCmd::Login(LoginCmd::Qr) => login_qr().await,
            DevCmd::Login(LoginCmd::Cookie { identity }) => login_cookie(&identity).await,
            DevCmd::Download(a) => crate::dev_download::download(a).await,
            DevCmd::Tasks { data_dir, state } => crate::dev_download::tasks(data_dir, state).await,
        }
    })
}

async fn parse(a: ParseArgs) -> ExitCode {
    let replay_t = match a.replay.as_deref().map(bili23_app::dev::replay).transpose() {
        Ok(t) => t,
        Err(e) => return fail(&e.to_string()),
    };
    let transport = replay_t
        .clone()
        .map(|t| t as Arc<dyn bili23_app::DevTransport>);
    let live = transport.is_none();
    let (app, dir) = match start("parse", transport, a.http2) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let mut account_mid = None;
    if live {
        match bili23_app::dev::identity_cookie(&a.identity) {
            Ok(Some(c)) => {
                if let Err(e) = app.dev_set_cookies(&c) {
                    return fail(&e.to_string());
                }
                account_mid = cookie_mid(&c);
            }
            Ok(None) if a.identity != "anon" => {
                return fail(&format!("凭据库中没有 {} 的测试账号 Cookie", a.identity));
            }
            Ok(None) => {}
            Err(e) => return fail(&e.to_string()),
        }
        // 与 2.x 启动时相同：先初始化风控参数（golden-export `session.py` 的 `_guest_init`）
        let _ = app.bootstrap().await;
    }
    if a.out_dir.is_some() && a.names.len() != a.urls.len() {
        return fail("--names 的个数必须与链接相同");
    }
    let mut results = Vec::new();
    for (i, url) in a.urls.iter().enumerate() {
        if i > 0 && a.interval_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(a.interval_ms)).await;
        }
        let started = std::time::Instant::now();
        let mut r = app.dev_parse(url, a.page).await;
        // 单条链接的解析耗时（不含链接之间的间隔），供性能对照（R7 §2.2）；`cargo xtask diff` 不读这个字段
        r["elapsed_ms"] = serde_json::json!(started.elapsed().as_secs_f64() * 1000.0);
        if let Some(mid) = &account_mid {
            redact_mid(&mut r, mid);
        }
        if let Some(dir) = &a.out_dir {
            let path = dir.join(format!("{}.json", a.names[i]));
            if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| {
                std::fs::write(&path, serde_json::to_string_pretty(&r).unwrap_or_default())
            }) {
                return fail(&format!("{}: {e}", path.display()));
            }
            // 风控即停（R5 §8.2）：剩余链接不再请求
            let code = r["error"]["code"].as_str().unwrap_or_default();
            if code.starts_with("RISK_") {
                eprintln!("风控（{code}），剩余链接不再请求");
                break;
            }
        } else if a.out.is_none() {
            println!("{}", serde_json::to_string(&r).unwrap_or_default());
        }
        results.push(r);
    }
    if let Some(path) = a.out
        && let Err(e) = std::fs::write(
            &path,
            serde_json::to_string_pretty(&results).unwrap_or_default(),
        )
    {
        return fail(&format!("{}: {e}", path.display()));
    }
    if let (Some(path), Some(t)) = (a.record_missing, replay_t) {
        let lines: Vec<String> = t
            .misses()
            .iter()
            .map(|k| serde_json::to_string(k).unwrap_or_default())
            .collect();
        if let Err(e) = std::fs::write(&path, lines.join("\n") + "\n") {
            return fail(&format!("{}: {e}", path.display()));
        }
        eprintln!("缺失的请求：{} 个，已写入 {}", lines.len(), path.display());
    }
    let _ = std::fs::remove_dir_all(dir);
    ExitCode::SUCCESS
}

async fn login_qr() -> ExitCode {
    let (app, dir) = match start("login", None, false) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let _ = app.bootstrap().await;
    let mut sub = app.subscribe(Filter::default(), None);
    let qr = match app.login_qr_start().await {
        Ok(s) => s,
        Err(e) => return fail(&e.to_string()),
    };
    match qrcode::QrCode::new(qr.url.as_bytes()) {
        Ok(code) => println!(
            "{}",
            code.render::<qrcode::render::unicode::Dense1x2>()
                .quiet_zone(true)
                .build()
        ),
        Err(_) => println!("{}", qr.url),
    }
    println!("请用 B 站 App 扫码（测试账号）。");
    while let Some(e) = sub.recv().await {
        match e.kind {
            EventKind::LoginQrStateChanged => {
                let state = e.payload["state"].as_str().unwrap_or_default().to_owned();
                println!("扫码状态：{state}");
                if matches!(state.as_str(), "expired" | "failed" | "cancelled") {
                    break;
                }
            }
            EventKind::AuthStateChanged => {
                println!("已登录：logged_in={}", e.payload["status"]["logged_in"]);
                break;
            }
            _ => {}
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    ExitCode::SUCCESS
}

/// golden-export 脱敏时用的测试账号 mid 占位符（`tools/golden-export/golden_export/redact.py` 的 `PLACEHOLDER_MID`）。
const PLACEHOLDER_MID: u64 = 10_000_001;

/// Cookie 文本中的 `DedeUserID`（测试账号的 mid）。
fn cookie_mid(cookie: &str) -> Option<String> {
    cookie.split(';').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k.trim() == "DedeUserID" && !v.trim().is_empty()).then(|| v.trim().to_owned())
    })
}

/// 输出前把测试账号的 mid 换成占位符：与 2.22 一侧的录制脱敏一致，也避免真实 mid 写进 `.cache/`（R5 §8.2）。
fn redact_mid(v: &mut serde_json::Value, mid: &str) {
    use serde_json::Value;
    match v {
        Value::Number(n) if n.to_string() == mid => *v = Value::from(PLACEHOLDER_MID),
        Value::String(s) if s.contains(mid) => *s = s.replace(mid, &PLACEHOLDER_MID.to_string()),
        Value::Array(a) => a.iter_mut().for_each(|x| redact_mid(x, mid)),
        Value::Object(o) => o.values_mut().for_each(|x| redact_mid(x, mid)),
        _ => {}
    }
}

async fn login_cookie(identity: &str) -> ExitCode {
    let cookie = match bili23_app::dev::identity_cookie(identity) {
        Ok(Some(c)) => c,
        Ok(None) => return fail(&format!("凭据库中没有 {identity} 的测试账号 Cookie")),
        Err(e) => return fail(&e.to_string()),
    };
    let (app, dir) = match start("login", None, false) {
        Ok(x) => x,
        Err(e) => return fail(&e),
    };
    let r = app.login_cookie_import(&cookie).await;
    let _ = std::fs::remove_dir_all(dir);
    match r {
        Ok(status) => {
            // 只打印是否登录与是否大会员，不打印其他个人信息
            println!("logged_in={} vip={}", status.logged_in, status.vip);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_mid_is_redacted() {
        assert_eq!(
            cookie_mid("SESSDATA=x; DedeUserID=4242; bili_jct=y").as_deref(),
            Some("4242")
        );
        assert_eq!(cookie_mid("SESSDATA=x"), None);
        let mut v = serde_json::json!({"ok": {"meta": {"owner": 4242, "url": "https://space.bilibili.com/4242/favlist", "other": 42420}}});
        redact_mid(&mut v, "4242");
        assert_eq!(v["ok"]["meta"]["owner"], 10_000_001);
        assert_eq!(
            v["ok"]["meta"]["url"],
            "https://space.bilibili.com/10000001/favlist"
        );
        assert_eq!(v["ok"]["meta"]["other"], 42420);
    }
}
