//! 黄金样例：`parse/`（13 类链接的解析树，必须等价）。录制回放 → 3.x parser → 规范化树，与 2.22 的规范化树比对。
//!
//! 尚未实现的链接类型（parser 返回 `PARSE_UNSUPPORTED`）在 P2 第 6 项完成前登记在 `golden-diffs.toml` 中。

use std::path::Path;
use std::sync::Arc;

use bili23_api::net::{ApiClient, CookieStore, Hooks, ProxyMode};
use bili23_api::parse::{Outcome, ParseOptions, parse};
use bili23_api::replay::ReplayTransport;
use bili23_api::risk::RiskManager;
use bili23_testkit::norm::{diff, failed, from_v2, from_v3};
use bili23_testkit::run_category;

fn client(identity: &str) -> ApiClient {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/api")
        .join(identity);
    let t = ReplayTransport::open(&root).expect("录制目录");
    let api = ApiClient::new(
        Arc::new(t),
        Arc::new(CookieStore::new()),
        ProxyMode::Disabled,
    );
    let risk: Arc<dyn Hooks> = Arc::new(RiskManager::new("Mozilla/5.0"));
    api.set_hooks(risk);
    api
}

#[test]
fn parse_golden() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    run_category("parse", |case| {
        let identity = case.input_field("identity").as_str().unwrap_or("anon");
        let url = case.input_field("url").as_str().unwrap_or_default();
        let kind = case.input_field("type").as_str().unwrap_or_default();
        let expected = from_v2(&case.output)?;
        let api = client(identity);
        let got = match rt.block_on(parse(&api, url, &ParseOptions::default())) {
            Ok(Outcome::Source(src)) => from_v3(&src),
            Ok(other) => return Err(format!("没有给出树：{other:?}")),
            Err(e) if e.code == bili23_domain::ErrorCode::ParseUnsupported => {
                return Err(format!("{kind} 尚未实现"));
            }
            Err(_) => failed(&expected.link_kind),
        };
        let d = diff(&expected, &got, 12);
        if d.is_empty() {
            Ok(())
        } else {
            Err(d
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"))
        }
    });
}
