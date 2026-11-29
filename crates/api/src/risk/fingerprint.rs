//! 浏览器指纹相关的本地算法与常量（R5 第 6 组"本地算法"；R5 §6.2 第 4 项：属于"模拟 Web 客户端"，集中放在这里）。

/// `buvid_fp` 的种子（2.x `auth/cookie.py:57`）。
pub const BUVID_FP_SEED: u64 = 31;

/// UA 中有非 ASCII 字符（2.x 按 ASCII 编码，会抛 `UnicodeEncodeError`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("user agent must be ascii")]
pub struct NonAsciiUserAgent;

/// `buvid_fp`：对 UA 做 murmur3 x64 128（2.x `auth/cookie.py:63-157`）。
/// 输出为低 64 位与高 64 位的十六进制拼接，**不补零**（与 2.x 的 `hex()[2:]` 一致）。
///
/// # Errors
///
/// UA 含非 ASCII 字符时返回 [`NonAsciiUserAgent`]（与 2.x 一致）。
pub fn buvid_fp(user_agent: &str, seed: u64) -> Result<String, NonAsciiUserAgent> {
    if !user_agent.is_ascii() {
        return Err(NonAsciiUserAgent);
    }
    let (h1, h2) = murmur3_x64_128(user_agent.as_bytes(), seed);
    Ok(format!("{h1:x}{h2:x}"))
}

const fn fmix64(mut k: u64) -> u64 {
    k ^= k >> 33;
    k = k.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    k ^= k >> 33;
    k = k.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    k ^= k >> 33;
    k
}

/// 标准的 murmur3 x64 128，返回 `(h1, h2)`。
fn murmur3_x64_128(data: &[u8], seed: u64) -> (u64, u64) {
    const C1: u64 = 0x87C3_7B91_1142_53D5;
    const C2: u64 = 0x4CF5_AD43_2745_937F;
    let (mut h1, mut h2) = (seed, seed);
    let (blocks, tail) = data.as_chunks::<16>();
    for block in blocks {
        let k1 = u64::from_le_bytes(block[..8].try_into().unwrap_or_default());
        let k2 = u64::from_le_bytes(block[8..].try_into().unwrap_or_default());
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 = h1
            .rotate_left(27)
            .wrapping_add(h2)
            .wrapping_mul(5)
            .wrapping_add(0x52DC_E729);
        h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 = h2
            .rotate_left(31)
            .wrapping_add(h1)
            .wrapping_mul(5)
            .wrapping_add(0x3849_5AB5);
    }
    if !tail.is_empty() {
        let (mut k1, mut k2) = (0u64, 0u64);
        for (i, b) in tail.iter().enumerate() {
            if i < 8 {
                k1 ^= u64::from(*b) << (8 * i);
            } else {
                k2 ^= u64::from(*b) << (8 * (i - 8));
            }
        }
        if tail.len() > 8 {
            h2 ^= k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        }
        h1 ^= k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
    }
    let len = data.len() as u64;
    h1 ^= len;
    h2 ^= len;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix64(h1);
    h2 = fmix64(h2);
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    (h1, h2)
}

/// 请求中附带的 `dm_img_*` 浏览器指纹参数（写死的 WebGL 字符串与鼠标轨迹，2.x 原样）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmImg {
    /// `dm_img_inter`
    pub inter: &'static str,
}

/// `dm_img_list`
pub const DM_IMG_LIST: &str = "[]";
/// `dm_img_str`（WebGL 版本字符串的 base64）
pub const DM_IMG_STR: &str = "V2ViR0wgMS4wIChPcGVuR0wgRVMgMi4wIENocm9taXVtKQ";
/// `dm_cover_img_str`（GPU 字符串的 base64）
pub const DM_COVER_IMG_STR: &str = "QU5HTEUgKE5WSURJQSwgTlZJRElBIEdlRm9yY2UgUlRYIDQwNjAgTGFwdG9wIEdQVSAoMHgwMDAwMjhFMCkgRGlyZWN0M0QxMSB2c181XzAgcHNfNV8wLCBEM0QxMSlHb29nbGUgSW5jLiAoTlZJRElBKQ";

/// UP 主投稿列表（2.x `parse/parser/space.py:57-60`）。
pub const DM_SPACE: DmImg = DmImg {
    inter: r#"{"ds":[],"wh":[3688,4546,12],"of":[119,238,119]}"#,
};
/// 互动视频取 `graph_version`（2.x `parse/parser/video.py:77-80`）。
pub const DM_GRAPH: DmImg = DmImg {
    inter: r#"{"ds":[],"wh":[5073,6031,29],"of":[206,412,206]}"#,
};
/// 播放器信息（2.x `parse/additional/player.py:14-17`）。
pub const DM_PLAYER: DmImg = DmImg {
    inter: r#"{"ds":[],"wh":[5231,6067,75],"of":[475,950,475]}"#,
};

impl DmImg {
    /// 按 2.x 的顺序追加四个参数。
    pub fn apply(self, req: crate::net::ApiRequest) -> crate::net::ApiRequest {
        req.param("dm_img_list", DM_IMG_LIST)
            .param("dm_img_str", DM_IMG_STR)
            .param("dm_cover_img_str", DM_COVER_IMG_STR)
            .param("dm_img_inter", self.inter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murmur_known_vector() {
        // 空输入、seed 0：标准 murmur3 x64 128 的结果为 0
        assert_eq!(murmur3_x64_128(b"", 0), (0, 0));
        assert_eq!(buvid_fp("", 0).unwrap(), "00");
        assert_eq!(buvid_fp("中", 31), Err(NonAsciiUserAgent));
        // 覆盖 1～16 字节的各种尾部长度
        for n in 0..=33 {
            let s = "a".repeat(n);
            assert!(buvid_fp(&s, BUVID_FP_SEED).is_ok());
        }
    }

    #[test]
    fn dm_img_params() {
        let r = DM_SPACE.apply(crate::net::ApiRequest::new(&crate::endpoints::SPACE_ARCS));
        let keys: Vec<&str> = r.params.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "dm_img_list",
                "dm_img_str",
                "dm_cover_img_str",
                "dm_img_inter"
            ]
        );
        assert_ne!(DM_GRAPH, DM_PLAYER);
    }
}
