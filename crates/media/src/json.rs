//! JSON 输出（对齐 2.x 的 `util/common/_json.dumps(indent=2)`，即 orjson 的 `OPT_INDENT_2`）：
//! 两个空格缩进，`": "` 与 `","` 分隔，非 ASCII 字符原样输出，键保持原有顺序（`serde_json` 的 `preserve_order`）。

use serde_json::Value;

/// `dumps(value, indent=2)`。
///
/// # Panics
///
/// 不会 panic：`serde_json::Value` 总能序列化。
pub fn dumps_indent2(value: &Value) -> String {
    serde_json::to_string_pretty(value).expect("serde_json::Value 总能序列化")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format() {
        let v: Value = serde_json::from_str(r#"{"b":1,"a":[1.5,"中",{}],"c":[]}"#).unwrap();
        assert_eq!(
            dumps_indent2(&v),
            "{\n  \"b\": 1,\n  \"a\": [\n    1.5,\n    \"中\",\n    {}\n  ],\n  \"c\": []\n}"
        );
    }
}
