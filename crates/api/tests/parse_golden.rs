//! 黄金样例：`parse/`（13 类链接的解析树，必须等价）。录制回放 → 3.x parser → 规范化树，与 2.22 的规范化树比对。
//!
//! 尚未实现的链接类型（parser 返回 `PARSE_UNSUPPORTED`）在 P2 第 6 项完成前登记在 `golden-diffs.toml` 中。

use std::path::Path;
use std::sync::Arc;

use bili23_api::net::{ApiClient, CookieStore, Hooks, ProxyMode};
use bili23_api::parse::{Outcome, ParseOptions, parse};
use bili23_api::replay::ReplayTransport;
use bili23_api::risk::RiskManager;
use bili23_testkit::norm::{NormItem, diff, failed, from_v2, from_v3, items};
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
        // 分页的来源：第 10 项补录的第 2 页样例带 `input.pn`
        let page = case
            .input
            .get("pn")
            .and_then(serde_json::Value::as_u64)
            .map_or(1, |p| u32::try_from(p).unwrap_or(1));
        let api = client(identity);
        let opts = ParseOptions {
            page,
            ..ParseOptions::default()
        };
        let got = match rt.block_on(parse(&api, url, &opts)) {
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

/// 黄金样例：`parse_batch/`（2.x 的批量解析，#497 后半 / `21829991`）。
///
/// 2.x 把一组链接的条目追加进同一棵树，每条链接只保留它指向的稿件（多P保留全部分P）；3.x 每条链接是一个
/// 来源，按 `target_bvid`（`TargetOnly`）解析。这里把 3.x 各来源的条目按链接顺序连起来、按出现顺序重新编号，
/// 与 2.x 的条目逐个比对（分组结构不同：2.x 是一棵追加的树，3.x 是多个来源，不比对）。
#[test]
fn parse_batch_golden() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    run_category("parse_batch", |case| {
        let identity = case.input_field("identity").as_str().unwrap_or("anon");
        let urls: Vec<&str> = case
            .input_field("urls")
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        let expected = from_v2(&case.output)?;
        let api = client(identity);
        let mut got: Vec<NormItem> = Vec::new();
        for url in &urls {
            let bvid = url
                .rsplit('/')
                .next()
                .and_then(|s| s.split('?').next())
                .map(str::to_owned);
            let opts = ParseOptions {
                target_bvid: bvid,
                ..ParseOptions::default()
            };
            match rt.block_on(parse(&api, url, &opts)) {
                Ok(Outcome::Source(src)) => got.extend(items(&from_v3(&src)).into_iter().cloned()),
                other => return Err(format!("{url}：没有给出树：{other:?}")),
            }
        }
        let want: Vec<NormItem> = items(&expected).into_iter().cloned().collect();
        let renumber = |v: Vec<NormItem>| -> Vec<serde_json::Value> {
            v.into_iter()
                .enumerate()
                .map(|(i, mut it)| {
                    it.order = i as u64 + 1;
                    serde_json::to_value(it).unwrap()
                })
                .collect()
        };
        let (want, got) = (renumber(want), renumber(got));
        if want.len() != got.len() {
            return Err(format!("条目数：2.x {}，3.x {}", want.len(), got.len()));
        }
        let mut errs = Vec::new();
        for (i, (a, b)) in want.iter().zip(&got).enumerate() {
            for (k, va) in a.as_object().unwrap() {
                let vb = &b[k];
                if va != vb {
                    errs.push(format!("items[{i}].{k}: 2.x {va} / 3.x {vb}"));
                }
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs.join("\n"))
        }
    });
}
