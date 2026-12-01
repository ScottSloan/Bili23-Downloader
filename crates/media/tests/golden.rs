//! 黄金样例：`danmaku/`、`subtitle/`、`chapter/`（必须等价），以及 `ffmpeg/` 的 argv（仅参考，逐项比对 2.x 的写法）。

mod common;

use base64::Engine as _;
use bili23_media::danmaku::{
    DanmakuElem, decode_segments, to_json as danmaku_json, to_message_dict, to_xml,
};
use bili23_media::{chapter, subtitle};
use bili23_testkit::{Case, exact, json_semantic, run_category};
use serde_json::Value;

fn segments(case: &Case) -> Vec<Vec<u8>> {
    case.input_field("segments_base64")
        .as_array()
        .expect("数组")
        .iter()
        .map(|s| {
            base64::engine::general_purpose::STANDARD
                .decode(s.as_str().expect("字符串"))
                .expect("base64")
        })
        .collect()
}

fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn n(v: &Value, k: &str) -> i64 {
    match v.get(k) {
        Some(Value::Number(x)) => x.as_i64().unwrap_or_default(),
        Some(Value::String(x)) => x.parse().unwrap_or_default(),
        _ => 0,
    }
}

/// 把 `MessageToDict` 形式的 dict 还原成弹幕条目（只在测试中使用）。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn from_dict(d: &Value) -> DanmakuElem {
    let i32_ = |k: &str| n(d, k) as i32;
    DanmakuElem {
        id: n(d, "id"),
        stime: i32_("stime"),
        mode: i32_("mode"),
        size: i32_("size"),
        color: n(d, "color") as u32,
        uhash: s(d, "uhash"),
        text: s(d, "text"),
        date: n(d, "date"),
        weight: i32_("weight"),
        action: s(d, "action"),
        pool: i32_("pool"),
        dmid: s(d, "dmid"),
        attr: i32_("attr"),
        animation: s(d, "animation"),
        colorful: 0,
        oid: n(d, "oid"),
        dm_from: 0,
    }
}

#[test]
fn danmaku_golden() {
    bili23_testkit::require_fixtures!("golden/danmaku");
    run_category("danmaku", |case| {
        let cid = case
            .input
            .get("cid")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        if case.case == "synthetic_json" {
            let elems: Vec<DanmakuElem> = case
                .input_field("dict_list")
                .as_array()
                .expect("数组")
                .iter()
                .map(from_dict)
                .collect();
            return json_semantic(case.output_str("json"), &danmaku_json(&elems));
        }
        let elems = decode_segments(&segments(case)).map_err(|e| e.to_string())?;
        if let Some(expected) = case.output.get("dict_list") {
            let ours = Value::Array(
                elems
                    .iter()
                    .map(|e| Value::Object(to_message_dict(e)))
                    .collect(),
            );
            if &ours != expected {
                return Err(format!(
                    "dict_list 不一致：\n  期望：{expected}\n  实际：{ours}"
                ));
            }
        }
        if let Some(count) = case.output.get("count").and_then(Value::as_u64)
            && count != elems.len() as u64
        {
            return Err(format!("条数：期望 {count}，实际 {}", elems.len()));
        }
        exact(case.output_str("xml"), &to_xml(&elems, cid))?;
        if case.output.get("json").is_some() {
            json_semantic(case.output_str("json"), &danmaku_json(&elems))?;
        }
        Ok(())
    });
}

/// 字幕内容含换行的样例：ASS 中 3.x 写成硬换行 `\N`，2.x 原样写出换行（有意差异 D23，P4-05）。
/// 比对时把 3.x 输出中的 `\N` 还原成换行，其余逐字节一致；并核对含换行的样例恰好是这几个。
const D23_CASES: &[&str] = &[
    "real_video_single.normal.ru",
    "real_video_single.vip.ru",
    "synthetic_ass",
];

/// D23：3.x 的 ASS 与 2.x 只差在换行的写法上。
fn ass_d23(case: &str, ours: &str) -> Result<String, String> {
    let hard = ours.contains("\\N");
    if hard != D23_CASES.contains(&case) {
        return Err(format!(
            "D23 登记与实际不符：样例 {case} {}含换行",
            if hard { "" } else { "不" }
        ));
    }
    Ok(ours.replace("\\N", "\n"))
}

#[test]
fn subtitle_golden() {
    bili23_testkit::require_fixtures!("golden/subtitle");
    let style = subtitle::AssStyle::default();
    run_category("subtitle", |case| {
        let data = case.input_field("data");
        if let Some(fmt) = case.case.strip_prefix("synthetic_") {
            let ours = match fmt {
                "srt" => subtitle::to_srt(data),
                "lrc" => subtitle::to_lrc(data),
                "txt" => subtitle::to_txt(data),
                "json" => return json_semantic(case.output_str("text"), &subtitle::to_json(data)),
                "ass" => ass_d23(
                    &case.case,
                    &subtitle::to_ass(
                        data,
                        case.input_field("title").as_str().unwrap_or_default(),
                        &style,
                    ),
                )?,
                other => return Err(format!("未知格式 {other}")),
            };
            return exact(case.output_str("text"), &ours);
        }
        let title = case.input_field("title").as_str().unwrap_or_default();
        exact(case.output_str("srt"), &subtitle::to_srt(data)).map_err(|e| format!("srt：{e}"))?;
        exact(case.output_str("lrc"), &subtitle::to_lrc(data)).map_err(|e| format!("lrc：{e}"))?;
        exact(case.output_str("txt"), &subtitle::to_txt(data)).map_err(|e| format!("txt：{e}"))?;
        exact(
            case.output_str("ass"),
            &ass_d23(&case.case, &subtitle::to_ass(data, title, &style))?,
        )
        .map_err(|e| format!("ass：{e}"))?;
        json_semantic(case.output_str("json"), &subtitle::to_json(data))
            .map_err(|e| format!("json：{e}"))
    });
}

#[test]
fn chapter_golden() {
    bili23_testkit::require_fixtures!("golden/chapter");
    run_category("chapter", |case| {
        let vps = case
            .input_field("view_points")
            .as_array()
            .cloned()
            .unwrap_or_default();
        let duration = case.input_field("duration").as_i64().unwrap_or_default();
        exact(
            case.output_str("ffmetadata"),
            &chapter::to_ffmetadata(&vps, duration),
        )
    });
}

#[test]
fn ffmpeg_argv_matches_v2_reference() {
    let ours = common::ffmpeg_scenarios("<work>", '\\');
    run_category("ffmpeg", |case| {
        let (_, argv) = ours
            .iter()
            .find(|(n, _)| *n == case.case)
            .ok_or("缺少对应场景")?;
        let reference: Vec<String> =
            serde_json::from_value(case.input_field("argv_reference").clone())
                .map_err(|e| e.to_string())?;
        let ours: Vec<String> = std::iter::once("ffmpeg".to_owned())
            .chain(argv.iter().map(|a| a.to_string_lossy().into_owned()))
            .collect();
        if ours == reference {
            Ok(())
        } else {
            Err(format!("期望：{reference:?}\n实际：{ours:?}"))
        }
    });
}
