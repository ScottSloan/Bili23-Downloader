//! ExClimbWuzhi 的请求体（R5 R03；2.x `util/common/data/exclimbwuzhi.py`）。
//!
//! 内容是写死的浏览器环境（屏幕、WebGL、字体、首页 AB 配置），动态字段只有毫秒时间戳、UA、`_uuid`。
//! 模板放在 `exclimbwuzhi.json`（紧凑 JSON，键顺序与 2.x 一致），做成可整体替换的模块（R5 §8.1 第 4 项：
//! 这是最容易随 Web 前端发版失效的部分）。

const TEMPLATE: &str = include_str!("exclimbwuzhi.json");

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// 生成请求体：`{"payload":"<内层 JSON 字符串>"}`，与 2.x（orjson 紧凑输出、非 ASCII 不转义）逐字节一致。
pub fn payload(timestamp_ms: i64, user_agent: &str, uuid: &str) -> String {
    let inner = TEMPLATE
        .trim_end()
        .replace("\"{{TS}}\"", &json_str(&timestamp_ms.to_string()))
        .replace("\"{{UA}}\"", &json_str(user_agent))
        .replace("\"{{UUID}}\"", &json_str(uuid));
    format!("{{\"payload\":{}}}", json_str(&inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_has_placeholders_once() {
        for p in ["{{TS}}", "{{UA}}", "{{UUID}}"] {
            assert_eq!(TEMPLATE.matches(p).count(), 1, "{p}");
        }
        let p = payload(1, "ua \"x\"", "u");
        let outer: serde_json::Value = serde_json::from_str(&p).unwrap();
        let inner: serde_json::Value =
            serde_json::from_str(outer["payload"].as_str().unwrap()).unwrap();
        assert_eq!(inner["5062"], "1");
        assert_eq!(inner["3c43"]["b8ce"], "ua \"x\"");
        assert_eq!(inner["df35"], "u");
    }
}
