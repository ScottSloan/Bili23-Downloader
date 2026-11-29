//! 弹幕：seg.so（protobuf）解码，转换为 XML 与 JSON（ADR-001 必须等价）。
//!
//! - protobuf 结构对照 2.x `util/misc/dm_pb2.py`（`DmSegMobileReply.elems`、`DanmakuElem`），手写 prost 结构，不依赖 protoc；
//! - 2.x 先用 `MessageToDict` 转成 dict（int64 变字符串、默认值省略、枚举变名字），再过滤掉没有 `stime` 或 `text` 的条目
//!   （`parse/additional/danmaku.py:118-135`）；
//! - XML 对照 `parse/additional/file/danmaku_xml.py`；JSON 是 dict 列表的 `dumps(indent=2)`（`danmaku.py:87`）。
//!
//! 弹幕 ASS 属于"仅参考"（字体度量无法复刻），P3 实现（P1 执行清单 Q9）。

use std::fmt::Write as _;

use prost::Message as _;
use serde_json::{Map, Value};

/// `DmSegMobileReply`：只取需要的字段，其余字段解码时跳过。
#[derive(Clone, PartialEq, prost::Message)]
pub struct DmSegMobileReply {
    /// 弹幕条目
    #[prost(message, repeated, tag = "1")]
    pub elems: Vec<DanmakuElem>,
}

/// 一条弹幕（`DanmakuElem`）。
#[derive(Clone, PartialEq, prost::Message)]
pub struct DanmakuElem {
    /// ID
    #[prost(int64, tag = "1")]
    pub id: i64,
    /// 出现时间（毫秒）
    #[prost(int32, tag = "2")]
    pub stime: i32,
    /// 类型（1 滚动、4 底部、5 顶部、7 高级、8 代码……）
    #[prost(int32, tag = "3")]
    pub mode: i32,
    /// 字号
    #[prost(int32, tag = "4")]
    pub size: i32,
    /// 颜色
    #[prost(uint32, tag = "5")]
    pub color: u32,
    /// 发送者 mid 的哈希
    #[prost(string, tag = "6")]
    pub uhash: String,
    /// 内容
    #[prost(string, tag = "7")]
    pub text: String,
    /// 发送时间（秒）
    #[prost(int64, tag = "8")]
    pub date: i64,
    /// 权重
    #[prost(int32, tag = "9")]
    pub weight: i32,
    /// 动作
    #[prost(string, tag = "10")]
    pub action: String,
    /// 弹幕池
    #[prost(int32, tag = "11")]
    pub pool: i32,
    /// dmid
    #[prost(string, tag = "12")]
    pub dmid: String,
    /// 属性位
    #[prost(int32, tag = "13")]
    pub attr: i32,
    /// 动画
    #[prost(string, tag = "22")]
    pub animation: String,
    /// 彩色弹幕类型（枚举 `DmColorfulType`）
    #[prost(int32, tag = "24")]
    pub colorful: i32,
    /// 所属视频 cid
    #[prost(int64, tag = "26")]
    pub oid: i64,
    /// 来源（枚举 `DmFromType`）
    #[prost(int32, tag = "27")]
    pub dm_from: i32,
}

/// 解码失败。
#[derive(Debug, thiserror::Error)]
#[error("弹幕分段无法解码：{0}")]
pub struct DecodeError(#[from] prost::DecodeError);

/// 解码若干个 seg.so 分段，按 2.x 的规则过滤掉没有 `stime` 或 `text` 的条目。
///
/// # Errors
///
/// 任一分段不是合法的 protobuf 时返回 [`DecodeError`]。
pub fn decode_segments<B: AsRef<[u8]>>(segments: &[B]) -> Result<Vec<DanmakuElem>, DecodeError> {
    let mut out = Vec::new();
    for seg in segments {
        let reply = DmSegMobileReply::decode(seg.as_ref())?;
        out.extend(
            reply
                .elems
                .into_iter()
                .filter(|e| e.stime != 0 && !e.text.is_empty()),
        );
    }
    Ok(out)
}

fn colorful_name(v: i32) -> Value {
    match v {
        0 => "NoneType".into(),
        60001 => "VipGradualColor".into(),
        other => other.into(),
    }
}

fn dm_from_name(v: i32) -> Value {
    match v {
        0 => "DmFromUnknown".into(),
        1 => "DmFromNormal".into(),
        2 => "DmFromCmd".into(),
        3 => "DmFromLive".into(),
        other => other.into(),
    }
}

/// 按 `MessageToDict` 的规则把一条弹幕转成 JSON 对象：字段按编号排序，默认值省略，int64 输出为字符串，枚举输出为名字。
pub fn to_message_dict(e: &DanmakuElem) -> Map<String, Value> {
    let mut m = Map::new();
    let mut put = |k: &str, v: Value| {
        m.insert(k.to_owned(), v);
    };
    if e.id != 0 {
        put("id", e.id.to_string().into());
    }
    if e.stime != 0 {
        put("stime", e.stime.into());
    }
    if e.mode != 0 {
        put("mode", e.mode.into());
    }
    if e.size != 0 {
        put("size", e.size.into());
    }
    if e.color != 0 {
        put("color", e.color.into());
    }
    for (k, v) in [("uhash", &e.uhash), ("text", &e.text)] {
        if !v.is_empty() {
            put(k, v.clone().into());
        }
    }
    if e.date != 0 {
        put("date", e.date.to_string().into());
    }
    if e.weight != 0 {
        put("weight", e.weight.into());
    }
    if !e.action.is_empty() {
        put("action", e.action.clone().into());
    }
    if e.pool != 0 {
        put("pool", e.pool.into());
    }
    if !e.dmid.is_empty() {
        put("dmid", e.dmid.clone().into());
    }
    if e.attr != 0 {
        put("attr", e.attr.into());
    }
    if !e.animation.is_empty() {
        put("animation", e.animation.clone().into());
    }
    if e.colorful != 0 {
        put("colorful", colorful_name(e.colorful));
    }
    if e.oid != 0 {
        put("oid", e.oid.to_string().into());
    }
    if e.dm_from != 0 {
        put("dmFrom", dm_from_name(e.dm_from));
    }
    m
}

/// 弹幕 JSON（`dumps(dict_list, indent=2)`）。
pub fn to_json(elems: &[DanmakuElem]) -> String {
    let list: Vec<Value> = elems
        .iter()
        .map(|e| Value::Object(to_message_dict(e)))
        .collect();
    crate::json::dumps_indent2(&Value::Array(list))
}

/// 去掉控制字符并转义 XML 特殊字符（2.x `danmaku_xml.py:_filter_invalid_characters`）。
fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{0}'..='\u{1f}' | '\u{7f}' => {}
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// 弹幕 XML（2.x `danmaku_xml.py`）。`MessageToDict` 省略的默认值，按 2.x 的 `entry.get(…, 默认值)` 补回：
/// `mode` 1、`size` 25、`color` 16777215，其余 0。
pub fn to_xml(elems: &[DanmakuElem], cid: u64) -> String {
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<i>\n    <chatserver>chat.bilibili.com</chatserver>\n");
    let _ = writeln!(s, "    <chatid>{cid}</chatid>");
    s.push_str(
        "    <mission>0</mission>\n    <maxlimit>1500</maxlimit>\n    <state>0</state>\n    <real_name>0</real_name>\n    <source>k-v</source>\n",
    );
    let lines: Vec<String> = elems
        .iter()
        .map(|e| {
            let or = |v: i64, d: i64| if v == 0 { d } else { v };
            let text_or_0 = |v: &str| {
                if v.is_empty() {
                    "0".to_owned()
                } else {
                    v.to_owned()
                }
            };
            format!(
                "    <d p=\"{:.5},{},{},{},{},0,{},{}\">{}</d>",
                f64::from(e.stime) / 1000.0,
                or(i64::from(e.mode), 1),
                or(i64::from(e.size), 25),
                or(i64::from(e.color), 16_777_215),
                e.date,
                text_or_0(&e.uhash),
                text_or_0(&e.dmid),
                xml_text(&e.text)
            )
        })
        .collect();
    s.push_str(&lines.join("\n"));
    s.push_str("\n</i>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elem() -> DanmakuElem {
        DanmakuElem {
            stime: 1000,
            text: "a".into(),
            ..DanmakuElem::default()
        }
    }

    #[test]
    fn decode_filters_and_roundtrips() {
        let reply = DmSegMobileReply {
            elems: vec![
                elem(),
                DanmakuElem {
                    stime: 0,
                    text: "无时间".into(),
                    ..DanmakuElem::default()
                },
                DanmakuElem {
                    stime: 5,
                    text: String::new(),
                    ..DanmakuElem::default()
                },
            ],
        };
        let bytes = reply.encode_to_vec();
        let out = decode_segments(&[bytes.as_slice(), bytes.as_slice()]).unwrap();
        assert_eq!(out.len(), 2);
        assert!(
            decode_segments(&[&[0xff_u8, 0xff][..]])
                .unwrap_err()
                .to_string()
                .contains("无法解码")
        );
    }

    #[test]
    fn message_dict_rules() {
        let e = DanmakuElem {
            id: 1,
            action: "x".into(),
            attr: 2,
            animation: "y".into(),
            colorful: 60001,
            oid: 3,
            dm_from: 1,
            ..elem()
        };
        let m = to_message_dict(&e);
        let keys: Vec<&str> = m.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "id",
                "stime",
                "text",
                "action",
                "attr",
                "animation",
                "colorful",
                "oid",
                "dmFrom"
            ]
        );
        assert_eq!(m["id"], "1");
        assert_eq!(m["colorful"], "VipGradualColor");
        assert_eq!(m["dmFrom"], "DmFromNormal");
        assert_eq!(colorful_name(7), 7);
        assert_eq!(dm_from_name(0), "DmFromUnknown");
        assert_eq!(dm_from_name(2), "DmFromCmd");
        assert_eq!(dm_from_name(3), "DmFromLive");
        assert_eq!(dm_from_name(9), 9);
        assert_eq!(colorful_name(0), "NoneType");
    }

    #[test]
    fn xml_defaults_and_escaping() {
        let x = to_xml(
            &[DanmakuElem {
                text: "<&\u{1}>".into(),
                ..elem()
            }],
            7,
        );
        assert!(x.contains("<chatid>7</chatid>"));
        assert!(
            x.contains("<d p=\"1.00000,1,25,16777215,0,0,0,0\">&lt;&amp;&gt;</d>"),
            "{x}"
        );
        assert!(x.ends_with("\n</i>"));
        assert_eq!(xml_text("\"'"), "&quot;&apos;");
    }
}
