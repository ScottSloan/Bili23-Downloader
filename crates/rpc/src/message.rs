//! 一条 JSON-RPC 消息在交给 SDK 之前的检查，标准输入输出与 HTTP 共用。
//!
//! 消息形状不对时，SDK 回的错误不带请求编号，客户端对不上是哪个请求，会一直等下去（2.x #583）。

use serde_json::{Map, Value, json};

/// 一条消息的长度上限（字节）。
pub const MAX_MESSAGE: usize = 1024 * 1024;

pub(crate) const PARSE_ERROR: i64 = -32700;
pub(crate) const INVALID_REQUEST: i64 = -32600;
const INVALID_PARAMS: i64 = -32602;

pub(crate) fn error_reply(id: Option<&Value>, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id.cloned().unwrap_or(Value::Null),
        "error": {"code": code, "message": message},
    })
}

/// 请求编号：只能是字符串或整数。
pub(crate) fn request_id(m: &Map<String, Value>) -> Option<&Value> {
    m.get("id")
        .filter(|v| v.is_string() || v.is_i64() || v.is_u64())
}

fn object_or_absent(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null | Value::Object(_)))
}

/// 检查消息的形状。返回要转给 SDK 的消息；形状不对时返回错误的回复，通知没有回复（`Err(None)`）。
///
/// `params`、`params._meta` 与工具的 `arguments` 只能是对象，或者省略（`null` 按省略处理）。其余取值，包括 `[]`、
/// `""`、`0`、`false`，都不当作"没有参数"，不会执行工具。
///
/// # Errors
///
/// 见上。
pub fn check(mut msg: Value) -> Result<Value, Option<Value>> {
    let Value::Object(m) = &mut msg else {
        // 批量消息在 2025-06-18 起已从协议中移除
        return Err(Some(error_reply(
            None,
            INVALID_REQUEST,
            "the message must be a JSON object",
        )));
    };
    let id = request_id(m).cloned();
    let Some(method) = m.get("method") else {
        // 对服务器请求的回复；其他内容交给 SDK 判断
        if m.contains_key("result") || m.contains_key("error") {
            return Ok(msg);
        }
        return Err(Some(error_reply(
            id.as_ref(),
            INVALID_REQUEST,
            "method is missing",
        )));
    };
    let Some(method) = method.as_str().map(str::to_owned) else {
        return Err(Some(error_reply(
            id.as_ref(),
            INVALID_REQUEST,
            "method must be a string",
        )));
    };
    if m.contains_key("id") && id.is_none() {
        return Err(Some(error_reply(
            None,
            INVALID_REQUEST,
            "id must be a string or an integer",
        )));
    }
    let wrong = |what: &str| {
        Err(id.as_ref().map(|id| {
            error_reply(
                Some(id),
                INVALID_PARAMS,
                &format!("{what} must be an object"),
            )
        }))
    };
    if !object_or_absent(m.get("params")) {
        return wrong("params");
    }
    if m.get("params").is_some_and(Value::is_null) {
        m.remove("params");
    }
    if let Some(Value::Object(params)) = m.get_mut("params") {
        for (key, applies) in [("_meta", true), ("arguments", method == "tools/call")] {
            if !applies {
                continue;
            }
            if !object_or_absent(params.get(key)) {
                return wrong(&format!("params.{key}"));
            }
            if params.get(key).is_some_and(Value::is_null) {
                params.remove(key);
            }
        }
    }
    if method == "tools/call"
        && !m
            .get("params")
            .and_then(|p| p.get("name"))
            .is_some_and(Value::is_string)
    {
        return Err(id.as_ref().map(|id| {
            error_reply(
                Some(id),
                INVALID_PARAMS,
                "params.name must be the name of a tool",
            )
        }));
    }
    Ok(msg)
}

/// 解析 JSON 并检查形状。返回值同 [`check`]。
///
/// # Errors
///
/// 不是 JSON，或者同 [`check`]。
pub fn parse(raw: &[u8]) -> Result<Value, Option<Value>> {
    // Windows 上有的客户端会在开头写 BOM
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    match serde_json::from_slice::<Value>(raw) {
        Ok(v) => check(v),
        Err(e) => Err(Some(error_reply(
            None,
            PARSE_ERROR,
            &format!("invalid JSON: {e}"),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::needless_pass_by_value)] // 参数都是临时值
    fn call(params: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": params})
    }

    /// #583 表格中的各种输入：回带编号的 -32602，不当作"没有参数"。
    #[test]
    fn wrong_shapes_are_answered_with_the_request_id() {
        let bad = [
            json!([]),
            json!(""),
            json!("x"),
            json!(0),
            json!(1),
            json!(false),
            json!(true),
        ];
        for b in &bad {
            for msg in [
                call(b.clone()),
                call(json!({"name": "list_tasks", "arguments": b})),
                call(json!({"name": "list_tasks", "_meta": b})),
                json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list", "params": b}),
                json!({"jsonrpc": "2.0", "id": 7, "method": "initialize", "params": b}),
            ] {
                let r = check(msg.clone()).unwrap_err().unwrap();
                assert_eq!(r["id"], 7, "{msg}");
                assert_eq!(r["error"]["code"], INVALID_PARAMS, "{msg}");
            }
            // 通知没有回复
            let note = json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": b});
            assert_eq!(check(note), Err(None));
        }
        // 缺少工具名
        for p in [json!({}), json!({"name": 1}), Value::Null] {
            let r = check(call(p)).unwrap_err().unwrap();
            assert_eq!(
                (&r["id"], &r["error"]["code"]),
                (&json!(7), &json!(INVALID_PARAMS))
            );
        }
    }

    #[test]
    fn absent_and_null_mean_no_arguments() {
        for p in [
            json!({"name": "list_tasks"}),
            json!({"name": "list_tasks", "arguments": null, "_meta": null}),
            json!({"name": "list_tasks", "arguments": {}}),
        ] {
            let m = check(call(p)).unwrap();
            assert!(m["params"].get("_meta").is_none());
            assert!(m["params"].get("arguments").is_none_or(Value::is_object));
        }
        let m = check(json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list", "params": null}));
        assert!(m.unwrap().get("params").is_none());
    }

    #[test]
    fn broken_envelopes() {
        for (msg, id) in [
            (json!([]), Value::Null),
            (json!("x"), Value::Null),
            (json!({"jsonrpc": "2.0", "id": 3}), json!(3)),
            (json!({"jsonrpc": "2.0", "id": 3, "method": 1}), json!(3)),
            (
                json!({"jsonrpc": "2.0", "id": {}, "method": "ping"}),
                Value::Null,
            ),
            (
                json!({"jsonrpc": "2.0", "id": 1.5, "method": "ping"}),
                Value::Null,
            ),
        ] {
            let r = check(msg).unwrap_err().unwrap();
            assert_eq!(r["id"], id);
            assert_eq!(r["error"]["code"], INVALID_REQUEST);
        }
    }
}
