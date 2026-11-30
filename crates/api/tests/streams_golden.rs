//! 黄金样例：`streams/`（13 个条目的可选流）。录制回放 → 3.x 取流 → 换算成 2.x 预览器的输出结构，与 2.22 比对。
//!
//! 2.x 的输出由 golden-export 的 `stream_info` 导出（`tools/golden-export/golden_export/drivers.py:32-67`）：
//! 画质 / 编码 / 音质选择列表（含"自动"）、各条流的参数、`support_formats` 的声明、媒体形式、错误。不含 URL。

use std::path::Path;
use std::sync::Arc;

use bili23_api::net::{ApiClient, CookieStore, Hooks, ProxyMode};
use bili23_api::playurl::fetch;
use bili23_api::replay::ReplayTransport;
use bili23_api::risk::RiskManager;
use bili23_domain::{
    ContentKind, CoreError, ErrorCode, MediaForm, ParsedItem, StreamInfo, StreamTarget,
};
use bili23_testkit::run_category;
use serde_json::{Map, Value, json};

/// 2.x 受 DRM 保护时的提示（`preview/previewer.py:109`）。
const V2_DRM_MESSAGE: &str = "不支持下载受 DRM 保护的媒体";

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

/// 样例的 `input.episode`（2.x 解析树的条目）→ 3.x 条目。内容类型按 2.x 预览器的判断顺序取属性位（`previewer.py:81-94`）。
fn item_of(ep: &Value) -> Result<ParsedItem, String> {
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
    Ok(ParsedItem {
        title: ep["title"].as_str().unwrap_or_default().to_owned(),
        aid: ep["aid"].as_u64().unwrap_or(0),
        bvid: ep["bvid"].as_str().unwrap_or_default().to_owned(),
        cid: ep["cid"].as_u64().unwrap_or(0),
        ep_id: ep["ep_id"].as_u64().unwrap_or(0),
        sid: ep["sid"].as_u64().unwrap_or(0),
        content,
        ..ParsedItem::default()
    })
}

fn obj(pairs: impl IntoIterator<Item = (String, Value)>) -> Value {
    Value::Object(pairs.into_iter().collect::<Map<_, _>>())
}

/// 2.x 选择列表的键：码表中的代码与 2.x 的键相同；2.x 查不到名称时键为 `None`，导出后成为 `"null"`。
fn label(code: Option<&str>) -> String {
    code.unwrap_or("null").to_owned()
}

/// 3.x 的可选流 → 2.x 预览器的输出结构。
fn to_v2(info: &StreamInfo) -> Value {
    let dash = info.form == MediaForm::Dash;
    let media_type = match info.form {
        MediaForm::Dash => "DASH",
        MediaForm::Flv => "FLV",
        MediaForm::Mp4 => "MP4",
        MediaForm::M4a => "M4A",
    };
    let mut vq = vec![("auto".to_owned(), json!(200))];
    vq.extend(info.video_qualities.iter().map(|q| {
        (
            label(q.quality.map(bili23_domain::VideoQuality::as_str)),
            json!(q.qn),
        )
    }));
    let mut aq = vec![("auto".to_owned(), json!(30300))];
    aq.extend(info.audio_qualities.iter().map(|q| {
        (
            label(q.quality.map(bili23_domain::AudioQuality::as_str)),
            json!(q.id),
        )
    }));
    let mut video_streams = Map::new();
    for v in &info.video {
        let entry = if dash {
            json!({"id": v.qn, "codecid": v.codecid, "codecs": v.codecs, "width": v.width,
                   "height": v.height, "frame_rate": v.frame_rate, "bandwidth": v.bandwidth,
                   "mime_type": v.mime_type})
        } else {
            // 2.x 为 MP4 / FLV 填的占位（`video_info.py:51-58`），导出时只保留这几个键
            json!({"id": v.qn, "codecid": v.codecid, "frame_rate": 0, "bandwidth": 0})
        };
        video_streams
            .entry(v.qn.to_string())
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .expect("对象")
            .insert(v.codecid.to_string(), entry);
    }
    let audio_streams = obj(info.audio.iter().map(|a| {
        let mut e = json!({"id": a.id, "codecs": a.codecs, "bandwidth": a.bandwidth});
        if dash {
            e["mime_type"] = json!(a.mime_type);
        }
        (a.id.to_string(), e)
    }));
    json!({
        "error_occurred": false,
        "error_message": "",
        "media_type": media_type,
        "video_quality_choice": obj(vq),
        // 2.x 的编码列表是固定的（`video_info.py:99-107`），与取到的流无关
        "video_codec_choice": {"auto": 20, "AVC/H.264": 7, "HEVC/H.265": 12, "AV1": 13},
        "audio_quality_choice": obj(aq),
        "video_streams": video_streams,
        "declared_quality_map": obj(info.declared.iter().map(|d| (d.qn.to_string(), json!(d.codecids)))),
        "audio_streams": audio_streams,
    })
}

/// 3.x 的错误 → 2.x 预览器出错时的输出（选择列表在 `clear_cache` 中清空，`previewer.py:305-326`）。
fn error_v2(e: &CoreError) -> Value {
    let message = if e.code == ErrorCode::ResDrmProtected {
        V2_DRM_MESSAGE.to_owned()
    } else {
        format!("{}: {}", e.code, e.dev_message)
    };
    json!({
        "error_occurred": true,
        "error_message": message,
        "media_type": "UNKNOWN",
        "video_quality_choice": {},
        "video_codec_choice": {},
        "audio_quality_choice": {},
    })
}

fn diff(path: &str, want: &Value, got: &Value, out: &mut Vec<String>) {
    match (want, got) {
        (Value::Object(w), Value::Object(g)) => {
            for k in w.keys().chain(g.keys().filter(|k| !w.contains_key(*k))) {
                let p = format!("{path}.{k}");
                diff(
                    &p,
                    w.get(k).unwrap_or(&Value::Null),
                    g.get(k).unwrap_or(&Value::Null),
                    out,
                );
            }
        }
        _ if want != got => out.push(format!("{path}: 2.x = {want}，3.x = {got}")),
        _ => {}
    }
}

#[test]
fn streams_golden() {
    bili23_testkit::require_fixtures!("api", "golden/streams");
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    run_category("streams", |case| {
        let identity = case.input_field("identity").as_str().unwrap_or("anon");
        let item = item_of(case.input_field("episode"))?;
        let target = StreamTarget::from_item(&item).ok_or("条目无法取流")?;
        let api = client(identity);
        let got = match rt.block_on(fetch(&api, &target, None)) {
            Ok(info) => {
                if info.target != target {
                    return Err("结果中的取流对象与请求不符".into());
                }
                to_v2(&info)
            }
            Err(e) => error_v2(&e),
        };
        let mut out = Vec::new();
        diff("output", &case.output, &got, &mut out);
        if out.is_empty() {
            Ok(())
        } else {
            out.truncate(12);
            Err(out.join("\n"))
        }
    });
}
