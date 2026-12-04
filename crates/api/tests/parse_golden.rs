//! 黄金样例：`parse/`（13 类链接的解析树，必须等价）。录制回放 → 3.x parser → 规范化树，与 2.22 的规范化树比对。
//!
//! 尚未实现的链接类型（parser 返回 `PARSE_UNSUPPORTED`）在 P2 第 6 项完成前登记在 `golden-diffs.toml` 中。

use std::path::Path;
use std::sync::Arc;

use bili23_api::net::{ApiClient, CookieStore, Hooks, ProxyMode};
use bili23_api::parse::{Outcome, ParseOptions, parse};
use bili23_api::replay::ReplayTransport;
use bili23_api::risk::RiskManager;
use bili23_testkit::norm::{NormItem, NormTree, diff, failed, from_v2, from_v3, items};
use bili23_testkit::run_category;
use serde_json::{Value, json};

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

/// 把 2.x 一侧的规范化树按有意差异 D14～D21（P3 清单 3.2 节，`docs/porting-ledger.md`）逐字段改写成 3.x 的正确行为，
/// 返回用到的有意差异编号。只改写这些字段，其余字段仍然严格比对：改写后仍有差异就是 3.x 的缺陷。
///
/// - D14 课堂条目地址补上 `ep`；
/// - D18 UP 主空间条目的 `ep_id` 为 0（2.x 放的是合集 `season_id`）；
/// - D19 收藏夹投稿条目的 aid 为资源 id，`ep_id` 为 0；
/// - D20 历史记录投稿条目的 aid 为 `history.oid`（即 bvid 对应的 aid）；
/// - D21 `space_owner_id` 为整数；
/// - D16（课堂首播时间）、D17（未知番剧类型）在现有样例中不产生差异。
fn apply_intended(tree: &NormTree) -> (NormTree, Vec<&'static str>) {
    fn walk(v: &mut Value, f: &mut dyn FnMut(&mut Value)) {
        if let Some(children) = v.get_mut("children").and_then(Value::as_array_mut) {
            for c in children {
                walk(c, f);
            }
        } else if v.get("order").is_some() {
            f(v);
        }
    }
    let category = tree.category.clone().unwrap_or_default();
    let mut v = serde_json::to_value(tree).unwrap();
    let mut used = std::collections::BTreeSet::new();
    let cheese_page = bili23_api::endpoints::CHEESE_PAGE;
    if let Some(root) = v.get_mut("root") {
        walk(root, &mut |it| {
            let url = it["url"].as_str().unwrap_or_default().to_owned();
            if let Some(rest) = url.strip_prefix(cheese_page)
                && !rest.is_empty()
                && rest.bytes().all(|b| b.is_ascii_digit())
            {
                it["url"] = json!(format!("{cheese_page}ep{rest}"));
                used.insert("D14");
            }
            let ep_id = it["ep_id"].as_u64().unwrap_or(0);
            match category.as_str() {
                "PROFILE" => {
                    if ep_id != 0 {
                        it["ep_id"] = json!(0);
                        used.insert("D18");
                    }
                    if let Some(id) = it["meta"]["space_owner_id"]
                        .as_str()
                        .and_then(|x| x.parse::<u64>().ok())
                    {
                        it["meta"]["space_owner_id"] = json!(id);
                        used.insert("D21");
                    }
                }
                "FAVORITES" if it["content"] == "video" && it["aid"] == 0 && ep_id != 0 => {
                    it["aid"] = json!(ep_id);
                    it["ep_id"] = json!(0);
                    used.insert("D19");
                }
                "HISTORY" if it["content"] == "video" && it["aid"] == 0 => {
                    if let Some(aid) = it["bvid"].as_str().and_then(bili23_api::bvid::bvid_to_aid) {
                        it["aid"] = json!(aid);
                        used.insert("D20");
                    }
                }
                _ => {}
            }
        });
    }
    (
        serde_json::from_value(v).unwrap(),
        used.into_iter().collect(),
    )
}

#[test]
fn parse_golden() {
    bili23_testkit::require_fixtures!("api", "golden/parse");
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
            return Ok(());
        }
        // 有意差异：按 D14～D21 改写 2.x 一侧后必须完全一致，否则是 3.x 的缺陷（不能被 golden-diffs 的登记掩盖）
        let (corrected, used) = apply_intended(&expected);
        let rest = diff(&corrected, &got, 12);
        if !used.is_empty() && rest.is_empty() {
            return Err(format!("有意差异 {}", used.join("、")));
        }
        let text = |d: &[bili23_testkit::norm::NormDiff]| {
            d.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(
            used.is_empty(),
            "{}：按有意差异 {} 改写后仍有差异：\n{}",
            case.case,
            used.join("、"),
            text(&rest)
        );
        Err(text(&d))
    });
}

/// 黄金样例：`parse_batch/`（2.x 的批量解析，#497 后半 / `21829991`）。
///
/// 2.x 把一组链接的条目追加进同一棵树，每条链接只保留它指向的稿件（多P保留全部分P）；3.x 每条链接是一个
/// 来源，按 `target_bvid`（`TargetOnly`）解析。这里把 3.x 各来源的条目按链接顺序连起来、按出现顺序重新编号，
/// 与 2.x 的条目逐个比对（分组结构不同：2.x 是一棵追加的树，3.x 是多个来源，不比对）。
#[test]
fn parse_batch_golden() {
    bili23_testkit::require_fixtures!("api", "golden/parse_batch");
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

/// 网页版稍后再看链接（v2.22.0，2.x #525）：请求与 `bili23://watch_later` 相同（同一份录制），
/// 链接带 `bvid=` 时以它为定位目标（`TargetKey::Bvid`，由 app 在已加载的页中定位），不带时没有目标。
#[test]
fn watch_later_web_link_targets_bvid() {
    bili23_testkit::require_fixtures!("api");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let api = client("normal");
    let opts = ParseOptions::default();
    let source = |url: &str| match rt.block_on(parse(&api, url, &opts)) {
        Ok(Outcome::Source(src)) => src,
        other => panic!("{url}: {other:?}"),
    };
    let base = source("bili23://watch_later");
    assert_eq!(base.target, None);
    let bvid = base.root.items()[0].bvid.clone();
    let plain = source("https://www.bilibili.com/list/watchlater");
    assert_eq!(plain.target, None);
    assert_eq!(plain.root.items().len(), base.root.items().len());
    let web = source(&format!(
        "https://www.bilibili.com/list/watchlater?oid=1&bvid={bvid}&spm_id_from=333.1007"
    ));
    assert_eq!(web.target, Some(bili23_domain::TargetKey::Bvid(bvid)));
    assert_eq!(web.root.items().len(), base.root.items().len());
}
