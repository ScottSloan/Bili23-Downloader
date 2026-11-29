//! BV 号与 av 号的互换（公开算法；2.x `parse/parser/video.py:220-233` 只有 av → BV 一个方向）。
//!
//! 适用于 `aid < 2^51` 的全部取值（P2 清单第 3 节"SourceKey"：收藏夹、历史记录的条目可能只有 bvid，
//! 在本地换算成 aid，键保持 `bili:ugc:{aid}` 的统一形式）。

const XOR_CODE: u64 = 23_442_827_791_579;
const MASK_CODE: u64 = (1 << 51) - 1;
const MAX_AID: u64 = 1 << 51;
const ALPHABET: &[u8; 58] = b"FcwAPNKTMug3GV5Lj7EJnHpWsx4tb8haYeviqBz6rkCy12mUSDQX9RdoZf";
const ENCODE_MAP: [usize; 9] = [8, 7, 0, 5, 1, 3, 2, 4, 6];

/// av 号 → BV 号（与 2.x 的实现逐位一致）。`aid` 超出 `2^51` 时返回 `None`。
pub fn aid_to_bvid(aid: u64) -> Option<String> {
    if aid >= MAX_AID {
        return None;
    }
    let mut out = [b'0'; 9];
    let mut tmp = (MAX_AID | aid) ^ XOR_CODE;
    for &pos in &ENCODE_MAP {
        out[pos] = ALPHABET[usize::try_from(tmp % 58).unwrap_or(0)];
        tmp /= 58;
    }
    Some(format!("BV1{}", String::from_utf8_lossy(&out)))
}

/// BV 号 → av 号。格式不对（不是 `BV1` 加 9 个字母表中的字符）时返回 `None`。前缀不区分大小写。
pub fn bvid_to_aid(bvid: &str) -> Option<u64> {
    let bytes = bvid.as_bytes();
    if bytes.len() != 12 || !bytes[..2].eq_ignore_ascii_case(b"BV") || bytes[2] != b'1' {
        return None;
    }
    let body = &bytes[3..];
    let mut tmp: u64 = 0;
    for &pos in ENCODE_MAP.iter().rev() {
        let idx = ALPHABET.iter().position(|&c| c == body[pos])?;
        tmp = tmp.checked_mul(58)?.checked_add(idx as u64)?;
    }
    if tmp & MAX_AID == 0 {
        return None;
    }
    Some((tmp & MASK_CODE) ^ XOR_CODE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn known_pairs() {
        assert_eq!(aid_to_bvid(80_433_022).as_deref(), Some("BV1GJ411x7h7"));
        assert_eq!(bvid_to_aid("BV1GJ411x7h7"), Some(80_433_022));
        assert_eq!(bvid_to_aid("bv1GJ411x7h7"), Some(80_433_022));
        assert_eq!(bvid_to_aid("BV1GJ411x7h"), None);
        assert_eq!(bvid_to_aid("BV2GJ411x7h7"), None);
        assert_eq!(bvid_to_aid("BV1GJ411x7h0"), None);
        assert_eq!(aid_to_bvid(MAX_AID), None);
        // 解出的值没有最高位（不是合法的编码结果）
        assert_eq!(bvid_to_aid("BV1FFFFFFFFF"), None);
    }

    proptest! {
        #[test]
        fn roundtrip(aid in 1u64..(1u64 << 51)) {
            let bv = aid_to_bvid(aid).unwrap();
            prop_assert_eq!(bvid_to_aid(&bv), Some(aid));
        }
    }
}
