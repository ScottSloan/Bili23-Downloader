//! 黄金样例：`risk/`（必须等价，P1 清单 Q10 推迟到 P2）。

use bili23_api::risk::{exclimbwuzhi, fingerprint, ids, ticket};
use bili23_testkit::{exact, run_category};
use regex::Regex;

#[test]
fn risk_golden() {
    bili23_testkit::require_fixtures!("golden/risk");
    run_category("risk", |case| {
        let name = case.case.as_str();
        if name.starts_with("buvid_fp_") {
            let key = case.input_field("key").as_str().unwrap_or_default();
            let seed = case.input_field("seed").as_u64().ok_or("seed")?;
            return match (fingerprint::buvid_fp(key, seed), case.output.get("error")) {
                (Ok(fp), None) => exact(case.output_str("buvid_fp"), &fp),
                (Err(_), Some(_)) => Ok(()),
                (got, want) => Err(format!("期望 {want:?}，得到 {got:?}")),
            };
        }
        if name.starts_with("hmac_") {
            let key = case.input_field("key").as_str().unwrap_or_default();
            let msg = case.input_field("message").as_str().unwrap_or_default();
            return exact(case.output_str("hex"), &ticket::hmac_sha256_hex(key, msg));
        }
        if name == "exclimbwuzhi_payload" {
            let ts = case.input_field("timestamp_ms").as_i64().ok_or("ts")?;
            let ua = case.input_field("user_agent").as_str().unwrap_or_default();
            let uuid = case.input_field("uuid").as_str().unwrap_or_default();
            return exact(
                case.output_str("payload"),
                &exclimbwuzhi::payload(ts, ua, uuid),
            );
        }
        if name == "uuid_b_lsid_format" {
            // 样例中的 `_uuid_regex` 写成了 `[0-9A-F10]{8}`，但 2.x 的"字符"可能是两位的 `10`，
            // 2.x 自己的样本（例如首段 `DE2910DA10`）都不满足它。这里改按 2.x 的生成规则逐段校验，
            // 并用同一个校验函数检查 2.x 的样本，确认理解无误
            let ts = case.input_field("timestamp").as_i64().ok_or("ts")?;
            let re_b = Regex::new(case.output_str("b_lsid_regex")).map_err(|e| e.to_string())?;
            let tail = format!("{:0<5}infoc", ts.rem_euclid(100_000));
            let mut rng = rand::rng();
            for _ in 0..500 {
                let (u, b) = (ids::uuid(ts, &mut rng), ids::b_lsid(ts, &mut rng));
                if !uuid_ok(&u, &tail) || !re_b.is_match(&b) || !b.ends_with(&format!("_{ts:X}")) {
                    return Err(format!("格式不符：{u} / {b}"));
                }
            }
            for s in case.output["samples"].as_array().into_iter().flatten() {
                let u = s["_uuid"].as_str().unwrap_or_default();
                let b = s["b_lsid"].as_str().unwrap_or_default();
                if !uuid_ok(u, &tail) || !re_b.is_match(b) || !b.ends_with(&format!("_{ts:X}")) {
                    return Err(format!("2.x 样本不满足校验：{u} / {b}"));
                }
            }
            return Ok(());
        }
        Err(format!("未处理的样例 {name}"))
    });
}

/// 按 2.x `get_uuid` 的规则校验：五段分别由 8、4、4、4、12 个"字符"组成，字符取自 `1-9A-F` 或 `10`。
fn uuid_ok(u: &str, tail: &str) -> bool {
    let Some(body) = u.strip_suffix(tail) else {
        return false;
    };
    let parts: Vec<&str> = body.split('-').collect();
    parts.len() == 5
        && parts.iter().zip([8, 4, 4, 4, 12]).all(|(p, n)| {
            let mut rest = *p;
            let mut count = 0;
            while !rest.is_empty() {
                if let Some(r) = rest.strip_prefix("10") {
                    rest = r;
                } else if rest.starts_with(|c: char| matches!(c, '1'..='9' | 'A'..='F')) {
                    rest = &rest[1..];
                } else {
                    return false;
                }
                count += 1;
            }
            count == n
        })
}
