//! 黄金样例：`wbi/`（必须等价）、`url/`（链接分类）、`parse/` 中的链接。

use bili23_api::url::{classify, recognize};
use bili23_api::wbi::{MIXIN_KEY_ENC_TAB, Param, mixin_key, sign};
use bili23_domain::{AudioRef, BangumiRef, CheeseRef, LinkKind, LinkTarget, ListRef, VideoRef};
use bili23_testkit::{exact, run_category};
use serde_json::Value;

#[test]
fn wbi_golden() {
    bili23_testkit::require_fixtures!("golden/wbi");
    run_category("wbi", |case| {
        let img = case.input_field("img_key").as_str().unwrap_or_default();
        let sub = case.input_field("sub_key").as_str().unwrap_or_default();
        if case.case == "mixin_key" {
            let table: Vec<usize> =
                serde_json::from_value(case.output["table"].clone()).map_err(|e| e.to_string())?;
            if table != MIXIN_KEY_ENC_TAB {
                return Err("重排表不一致".into());
            }
            return exact(case.output_str("mixin_key"), &mixin_key(img, sub));
        }
        let params: Vec<(String, Param)> = case
            .input_field("params")
            .as_object()
            .ok_or("params 不是对象")?
            .iter()
            .map(|(k, v)| {
                let p = match v {
                    Value::Number(n) => Param::Int(n.as_i64().expect("整数")),
                    Value::String(s) => Param::Text(s.clone()),
                    other => Param::Text(other.to_string()),
                };
                (k.clone(), p)
            })
            .collect();
        let wts = case.input_field("wts").as_i64().ok_or("wts 不是整数")?;
        exact(case.output_str("query"), &sign(&params, wts, img, sub))
    });
}

fn num(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s
            .trim_start_matches(|c: char| !c.is_ascii_digit())
            .split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse()
            .ok(),
        _ => None,
    }
}

/// 对照 2.x 各 parser 不发请求即可提取的 ID（`ids_reference`，仅参考）：3.x 提取到的 ID 必须与之相同。
fn check_ids(target: &LinkTarget, ids: &Value) -> Result<(), String> {
    let r = |k: &str| ids.get(k).filter(|v| !v.is_null());
    let same = |what: &str, ours: Option<u64>, key: &str| match (ours, r(key).and_then(num)) {
        (Some(a), Some(b)) if a != b => Err(format!("{what}：3.x 为 {a}，2.x 为 {b}")),
        _ => Ok(()),
    };
    match target {
        LinkTarget::Video {
            video: VideoRef::Bvid(bv),
            ..
        } => match r("video.bvid").and_then(Value::as_str) {
            Some(theirs) if theirs != bv && theirs != "bvid" => {
                Err(format!("bvid：3.x 为 {bv}，2.x 为 {theirs}"))
            }
            _ => Ok(()),
        },
        LinkTarget::Bangumi { target } => match target {
            BangumiRef::Episode(id) => same("ep_id", Some(*id), "bangumi.ep_id"),
            BangumiRef::Season(id) => same("season_id", Some(*id), "bangumi.season_id"),
            BangumiRef::Media(_) => Ok(()),
        },
        LinkTarget::Cheese { target } => match target {
            CheeseRef::Episode(id) => same("ep_id", Some(*id), "cheese.ep_id"),
            CheeseRef::Season(id) => same("season_id", Some(*id), "cheese.season_id"),
        },
        LinkTarget::List { mid, list } => {
            same("mid", *mid, "list.mid")?;
            match list {
                ListRef::Season { id } => same("season_id", Some(*id), "list.season_id"),
                ListRef::Series { id } => same("series_id", Some(*id), "list.series_id"),
                ListRef::PlayPage { sid, oid, .. } => {
                    same("sid", *sid, "list.sid")?;
                    same("oid", *oid, "list.oid")
                }
                ListRef::Unspecified => Ok(()),
            }
        }
        LinkTarget::Favlist { media_id, .. } => same("media_id", *media_id, "favlist.media_id"),
        LinkTarget::Space { mid } => same("mid", Some(*mid), "space.mid"),
        LinkTarget::Popular { weekly_number } => {
            same("number", weekly_number.map(u64::from), "popular.number")
        }
        LinkTarget::Audio { target } => match target {
            AudioRef::Song(id) => same("au", Some(*id), "audio.au"),
            AudioRef::Menu(id) => same("am", Some(*id), "audio.am"),
        },
        _ => Ok(()),
    }
}

#[test]
fn url_golden() {
    bili23_testkit::require_fixtures!("golden/url");
    run_category("url", |case| {
        let url = case.input_field("url").as_str().unwrap_or_default();
        let expected = case.output["type"]
            .as_str()
            .map(|t| LinkKind::from_code(t).expect("已知类型"));
        let ours = classify(url);
        if ours != expected {
            return Err(format!("分类：3.x 为 {ours:?}，2.x 为 {expected:?}"));
        }
        match recognize(url) {
            Ok(link) => check_ids(&link.target, &case.output["ids_reference"]),
            // 能分类但缺 ID 的链接（例如 `?id=1` 的课程链接）2.x 同样会在解析时报"无效的链接"
            Err(_) => Ok(()),
        }
    });
}

#[test]
fn parse_fixture_urls_are_classified() {
    bili23_testkit::require_fixtures!("golden/parse");
    for case in bili23_testkit::load("parse") {
        let url = case.input_field("url").as_str().unwrap();
        let ty = case.input_field("type").as_str().unwrap();
        assert_eq!(
            classify(url).map(LinkKind::as_str),
            Some(ty),
            "{}",
            case.case
        );
        let link = recognize(url).unwrap_or_else(|e| panic!("{}: {e}", case.case));
        assert_eq!(link.kind().as_str(), ty);
    }
}
