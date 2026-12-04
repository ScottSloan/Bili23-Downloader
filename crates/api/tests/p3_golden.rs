//! 黄金样例：`cdn/`（候选地址）与 `stream_select/`（选流），P3 清单第 5 项。
//!
//! - `cdn/synthetic_*`：合成的地址列表 → 3.x [`candidates`]，与 2.x 逐条一致。样例按冻结点 `492b87eb` 的 2.x 导出，
//!   每行带地区与 `prefer_mirrors`；3.x 不再区分地区（有意差异 D22，2.x #569 同样取消了地区），比对时把这一行地区
//!   对应的那段镜像表（[`CDN_MIRRORS`] 的国内前段或海外后段）传给 [`candidates`]；
//! - `cdn/real_*`：回放 streams 样例的取流响应 → 3.x [`extract`] 取出每条流的地址与 2.x 一致，代表流的候选同上；
//! - `stream_select/*`：同一份取流响应 → 3.x 可选流 → [`select_video`] / [`select_audio`]，与 2.x 下载阶段的选流一致。

use std::path::Path;
use std::sync::Arc;

use bili23_api::cdn::{CdnOptions, candidates};
use bili23_api::endpoints::{CDN_MIRRORS, CDN_MIRRORS_CN_LEN};
use bili23_api::net::{ApiClient, CookieStore, Hooks, ProxyMode};
use bili23_api::playurl::urls::extract;
use bili23_api::playurl::{organize, request};
use bili23_api::replay::ReplayTransport;
use bili23_api::risk::RiskManager;
use bili23_domain::select::{pick_after_supplement, select_audio, select_video};
use bili23_domain::{ContentKind, ParsedItem, StreamPreference, StreamTarget};
use bili23_testkit::run_category;
use serde_json::Value;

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

/// streams 样例的 `input.episode` → 取流对象（与 `streams_golden.rs` 的判断相同）。
fn target_of(ep: &Value) -> Result<StreamTarget, String> {
    let attr = ep["attribute"].as_u64().unwrap_or(0);
    let content = [
        (1 << 0, ContentKind::Ugc),
        (1 << 1, ContentKind::Pgc),
        (1 << 2, ContentKind::Cheese),
        (1 << 18, ContentKind::Lesson),
        (1 << 16, ContentKind::Audio),
    ]
    .into_iter()
    .find(|(bit, _)| attr & bit != 0)
    .map(|(_, c)| c)
    .ok_or_else(|| format!("属性位 {attr} 没有内容类型"))?;
    let item = ParsedItem {
        aid: ep["aid"].as_u64().unwrap_or(0),
        bvid: ep["bvid"].as_str().unwrap_or_default().to_owned(),
        cid: ep["cid"].as_u64().unwrap_or(0),
        ep_id: ep["ep_id"].as_u64().unwrap_or(0),
        sid: ep["sid"].as_u64().unwrap_or(0),
        content,
        ..ParsedItem::default()
    };
    StreamTarget::from_item(&item).ok_or_else(|| "条目无法取流".to_owned())
}

/// 样例对应的取流响应（回放预览请求，与 2.x 导出时的请求相同）。
fn response(case_input: &Value) -> Result<(StreamTarget, Value), String> {
    let identity = case_input["identity"].as_str().unwrap_or("anon");
    let target = target_of(&case_input["episode"])?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let v = rt
        .block_on(client(identity).json(&request(&target, None)))
        .map_err(|e| format!("回放失败：{e}"))?;
    Ok((target, v))
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// 与冻结点的 2.x 对比的候选：地区只用来挑出当时那份镜像表（D22）。
fn v2_view(urls: &[String], area: &str, prefer: bool) -> Vec<String> {
    let (cn, ov) = CDN_MIRRORS.split_at(CDN_MIRRORS_CN_LEN);
    let mirrors = if area == "CN" { cn } else { ov };
    let opts = CdnOptions {
        prefer_mirrors: prefer,
        mirrors: mirrors.iter().map(|s| (*s).to_owned()).collect(),
    };
    candidates(urls, &opts, &|_| false)
        .into_iter()
        .map(|c| c.url)
        .collect()
}

fn check_table(urls: &[String], table: &Value, label: &str, errs: &mut Vec<String>) {
    for row in table.as_array().into_iter().flatten() {
        let area = row["area"].as_str().unwrap_or_default();
        let prefer = row["prefer_mirrors"].as_bool().unwrap_or(true);
        let want = strings(&row["urls"]);
        let got = v2_view(urls, area, prefer);
        if want != got {
            errs.push(format!(
                "{label} {area}/{prefer}：\n  2.x {want:?}\n  3.x {got:?}"
            ));
        }
    }
}

fn done(errs: &[String]) -> Result<(), String> {
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join("\n"))
    }
}

#[test]
fn cdn_golden() {
    bili23_testkit::require_fixtures!("api", "golden/cdn");
    run_category("cdn", |case| {
        let mut errs = Vec::new();
        if case.case.starts_with("synthetic_") {
            let urls = strings(case.input_field("urls"));
            check_table(&urls, &case.output["candidates"], "候选", &mut errs);
            return done(&errs);
        }
        let (target, v) = response(&case.input)?;
        let got = extract(&target, &v).map_err(|e| format!("取地址失败：{e}"))?;
        let out = &case.output;
        let want_video = out["video"].as_array().cloned().unwrap_or_default();
        if want_video.len() != got.video.len() {
            errs.push(format!(
                "视频流数：2.x {}，3.x {}",
                want_video.len(),
                got.video.len()
            ));
        }
        for w in &want_video {
            let (qn, codecid) = (
                u32::try_from(w["qn"].as_u64().unwrap_or(0)).unwrap_or(0),
                u32::try_from(w["codecid"].as_u64().unwrap_or(0)).unwrap_or(0),
            );
            if got.video(qn, codecid) != Some(strings(&w["urls"]).as_slice()) {
                errs.push(format!("视频 {qn}/{codecid} 的地址不一致"));
            }
        }
        let want_audio: Vec<(u64, Vec<String>)> = out["audio"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| (a["id"].as_u64().unwrap_or(0), strings(&a["urls"])))
            .collect();
        let got_audio: Vec<(u64, Vec<String>)> = got
            .audio
            .iter()
            .map(|a| (u64::from(a.id), a.urls.clone()))
            .collect();
        if want_audio != got_audio {
            errs.push(format!("音频地址：2.x {want_audio:?}\n3.x {got_audio:?}"));
        }
        let want_durl: Vec<Vec<String>> = out["durl"]
            .as_array()
            .into_iter()
            .flatten()
            .map(strings)
            .collect();
        if want_durl != got.durl {
            errs.push("durl 地址不一致".into());
        }
        for row in out["candidates"].as_array().into_iter().flatten() {
            let urls: Vec<String> = match row["stream"].as_str() {
                Some("video") => got.video.first().map(|v| v.urls.clone()),
                Some("durl0") => got.durl.first().cloned(),
                Some("audio") => got.audio.first().map(|a| a.urls.clone()),
                _ => None,
            }
            .unwrap_or_default();
            check_table(
                &urls,
                &Value::Array(vec![row.clone()]),
                row["stream"].as_str().unwrap_or_default(),
                &mut errs,
            );
        }
        done(&errs)
    });
}

fn u32s(v: &Value) -> Vec<u32> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_u64().and_then(|x| u32::try_from(x).ok()))
        .collect()
}

/// 2.x 的偏好（200 / 20 / 30300 表示自动）→ 3.x。
fn pref_of(p: &Value) -> StreamPreference {
    let pick = |k: &str, auto: u64| {
        p[k].as_u64()
            .filter(|x| *x != auto)
            .and_then(|x| u32::try_from(x).ok())
    };
    StreamPreference {
        video_quality: pick("video_quality_id", 200),
        video_codec: pick("video_codec_id", 20),
        audio_quality: pick("audio_quality_id", 30300),
        video_quality_priority: u32s(&p["video_quality_priority"]),
        video_codec_priority: u32s(&p["video_codec_priority"]),
        audio_quality_priority: u32s(&p["audio_quality_priority"]),
    }
}

#[test]
fn stream_select_golden() {
    bili23_testkit::require_fixtures!("api", "golden/stream_select");
    run_category("stream_select", |case| {
        let (target, v) = response(&case.input)?;
        let info = organize(&target, &v).map_err(|e| format!("取流失败：{e}"))?;
        let mut errs = Vec::new();
        for r in case.output["results"].as_array().into_iter().flatten() {
            let name = r["pref"]["name"].as_str().unwrap_or_default();
            let pref = pref_of(&r["pref"]);
            let choice = select_video(&info, &pref);
            let supplement = choice.filter(|c| !c.present).map(|c| c.qn);
            // 2.x 补取不联网、返回空列表：在不变的可选流上定下最终的流
            let video = choice.and_then(|c| {
                if c.present {
                    Some(c)
                } else {
                    pick_after_supplement(&info, c.qn, c.codecid)
                }
            });
            let got_video = video.map(|c| (u64::from(c.qn), u64::from(c.codecid)));
            let want_video = r["video"].as_object().map(|o| {
                (
                    o["qn"].as_u64().unwrap_or(0),
                    o["codecid"].as_u64().unwrap_or(0),
                )
            });
            if got_video != want_video {
                errs.push(format!(
                    "{name} 视频：2.x {want_video:?}，3.x {got_video:?}"
                ));
            }
            if supplement.map(u64::from) != r["supplement_qn"].as_u64() {
                errs.push(format!(
                    "{name} 补取：2.x {}，3.x {supplement:?}",
                    r["supplement_qn"]
                ));
            }
            let got_audio = select_audio(&info, &pref).map(u64::from);
            if got_audio != r["audio"].as_u64() {
                errs.push(format!(
                    "{name} 音频：2.x {}，3.x {got_audio:?}",
                    r["audio"]
                ));
            }
        }
        done(&errs)
    });
}

/// 黄金样例：`parse_interactive/`（互动视频的增量探查，P2 推迟到 P3）。回放：解析链接得到"可以探查"，
/// 再用 [`Explorer`](bili23_api::interactive::Explorer) 逐步探查到结束，规范化树与 2.22 自动探查全部节点的结果一致。
#[test]
fn parse_interactive_golden() {
    use bili23_api::interactive::Explorer;
    use bili23_api::parse::{Outcome, ParseOptions, parse};
    use bili23_testkit::norm::{diff, from_v2, from_v3};
    bili23_testkit::require_fixtures!("api", "golden/parse_interactive");

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    run_category("parse_interactive", |case| {
        let identity = case.input_field("identity").as_str().unwrap_or("anon");
        let url = case.input_field("url").as_str().unwrap_or_default();
        let api = client(identity);
        let expected = from_v2(&case.output)?;
        let info = match rt.block_on(parse(&api, url, &ParseOptions::default())) {
            Ok(Outcome::Interactive(i)) => i,
            other => return Err(format!("没有识别为互动视频：{other:?}")),
        };
        let mut ex = rt
            .block_on(Explorer::start(&api, info))
            .map_err(|e| format!("取 graph_version 失败：{e}"))?;
        let mut steps = 0;
        while !ex.is_done() {
            rt.block_on(ex.step(&api))
                .map_err(|e| format!("探查失败：{e}"))?;
            steps += 1;
            if steps > 1000 {
                return Err("探查没有结束".into());
            }
        }
        let got = from_v3(&ex.source());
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
