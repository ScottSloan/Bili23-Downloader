//! `_uuid`、`b_lsid`、`b_nut`：随机数加时间戳（2.x `auth/cookie.py:191-211`）。随机部分不要求复刻 2.x 的序列，只比格式。

use rand::RngExt as _;

/// `_uuid`：五段，每个"字符"取自 `1-9A-F` 或 `"10"`（2.x 的写法，因此段长不固定），
/// 末尾是 `时间戳 % 100000` 右侧补 `0` 到 5 位，再加 `infoc`。
pub fn uuid(ts: i64, rng: &mut impl rand::Rng) -> String {
    const MP: [&str; 16] = [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F", "10",
    ];
    let part =
        |n: usize, rng: &mut dyn FnMut() -> usize| (0..n).map(|_| MP[rng()]).collect::<String>();
    let mut pick = || rng.random_range(0..MP.len());
    let parts: Vec<String> = [8, 4, 4, 4, 12]
        .iter()
        .map(|&n| part(n, &mut pick))
        .collect();
    let t = ts.rem_euclid(100_000).to_string();
    format!("{}{t:0<5}infoc", parts.join("-"))
}

/// `b_lsid`：8 位大写十六进制随机数 + `_` + 时间戳的大写十六进制。
pub fn b_lsid(ts: i64, rng: &mut impl rand::Rng) -> String {
    let mut r = String::with_capacity(8);
    for _ in 0..8 {
        r.push(char::from(
            b"0123456789ABCDEF"[rng.random_range(0..16usize)],
        ));
    }
    format!("{r}_{ts:X}")
}

/// `b_nut`：秒级时间戳。
pub fn b_nut(ts: i64) -> String {
    ts.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let mut rng = rand::rng();
        let u = uuid(1_702_204_169, &mut rng);
        assert!(u.ends_with("41690infoc"), "{u}");
        assert_eq!(u.matches('-').count(), 4);
        let b = b_lsid(1_702_204_169, &mut rng);
        assert!(b.ends_with("_65759309"), "{b}");
        assert_eq!(b.len(), 17);
        assert_eq!(b_nut(5), "5");
        assert!(uuid(1_700_000_000, &mut rng).ends_with("00000infoc"));
    }
}
