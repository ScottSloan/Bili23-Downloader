//! CDN 候选地址（P3 清单 Q5 第 ①、④ 条中属于数据与纯函数的部分）：黑名单过滤、镜像改写、按地区排出有序候选。
//!
//! 移植自 2.x `util/network/cdn.py:66-212`。主机表（黑名单、镜像）是接口目录的一部分，定义在
//! [`crate::endpoints`]（ADR-000、R5 §5），来自 2.x `cdn.py:127-143` 与 `util/common/config.py:254-309`。探测、回退、节点健康度
//! （`HostHealth`）属于下载引擎（`bili23-download`），这里只接受一个"是否冷却中"的判断函数。
//!
//! 与 2.x 的差异（有意差异 D22，R6 §2.5 第 1 条）：2.x 中"地区"决定的是候选**集合**（只用该地区的镜像改写），
//! 首选地区全部失败后不会改用另一地区；3.x 中地区只决定**顺序**：在 2.x 的候选之后，再追加另一地区的镜像改写，
//! 作为最后一层兜底。[`candidates`] 去掉 [`CandidateKind::OtherAreaMirror`] 之后，与 2.x 的
//! `CDN.get_candidate_urls` 逐条一致（黄金样例 `cdn/`）。

use serde::{Deserialize, Serialize};

pub use crate::endpoints::{
    CDN_HOST_BLACKLIST as HOST_BLACKLIST, CDN_MIRRORS_CN as CN_MIRRORS,
    CDN_MIRRORS_OV as OV_MIRRORS,
};

/// CDN 地区（2.x `Area`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    /// 中国大陆与港澳台（2.x 按 zone 接口的国家码 86/852/853/886 判定，`network/area.py:50-83`）
    Cn,
    /// 其他地区
    Ov,
}

impl Area {
    /// 另一个地区。
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Cn => Self::Ov,
            Self::Ov => Self::Cn,
        }
    }
}

/// 候选地址的选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CdnOptions {
    /// 首选地区
    pub area: Area,
    /// 改写后的镜像排在原始地址之前（2.x `prefer_cdn_server_provider`，默认开启，`config.py:440`）
    pub prefer_mirrors: bool,
    /// 国内镜像主机名
    pub cn_mirrors: Vec<String>,
    /// 海外镜像主机名
    pub ov_mirrors: Vec<String>,
}

impl Default for CdnOptions {
    fn default() -> Self {
        Self {
            area: Area::Cn,
            prefer_mirrors: true,
            cn_mirrors: CN_MIRRORS.iter().map(|s| (*s).to_owned()).collect(),
            ov_mirrors: OV_MIRRORS.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

impl CdnOptions {
    /// 某个地区的镜像表。
    pub fn mirrors(&self, area: Area) -> &[String] {
        match area {
            Area::Cn => &self.cn_mirrors,
            Area::Ov => &self.ov_mirrors,
        }
    }
}

/// 候选地址的来历。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    /// 接口下发的原始地址（过滤后）
    Original,
    /// 用首选地区的镜像改写
    Mirror,
    /// 用另一地区的镜像改写（3.x 新增的兜底层，D22）
    OtherAreaMirror,
}

/// 一个候选地址。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Candidate {
    /// 地址
    pub url: String,
    /// 来历
    pub kind: CandidateKind,
}

/// URL 中 netloc 的字节区间（与 Python `urllib.parse.urlparse(url).netloc` 相同：`//` 之后到 `/`、`?`、`#` 之前）。
/// 没有 `//` 时为 `None`。畸形的 IPv6 字面量（有 `[` 没有 `]`）按 2.x 的处理视为取不到。
fn netloc_span(url: &str) -> Option<(usize, usize)> {
    // urlparse 先切出 scheme：首个 ':' 之前全是 scheme 字符时才算 scheme
    let rest_start = match url.find(':') {
        Some(i)
            if i > 0
                && url[..i]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
                && url[..1].chars().all(|c| c.is_ascii_alphabetic()) =>
        {
            i + 1
        }
        _ => 0,
    };
    let rest = &url[rest_start..];
    if !rest.starts_with("//") {
        return None;
    }
    let start = rest_start + 2;
    let end = url[start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| start + i);
    let netloc = &url[start..end];
    if netloc.contains('[') != netloc.contains(']') {
        return None;
    }
    Some((start, end))
}

/// 主机部分（2.x `CDN.get_netloc`，包含端口与用户信息）；取不到时为空串。
pub fn netloc(url: &str) -> &str {
    netloc_span(url).map_or("", |(a, b)| &url[a..b])
}

/// 过滤劣质节点（2.x `CDN.filter`）：空串与主机名命中黑名单的去掉，保持顺序，不去重。
pub fn filter(urls: &[String]) -> Vec<String> {
    urls.iter()
        .filter(|u| !u.is_empty())
        .filter(|u| {
            let host = netloc(u);
            !HOST_BLACKLIST.iter().any(|b| host.contains(b))
        })
        .cloned()
        .collect()
}

/// 会员购课程的地址（2.x `CDN.is_mall_course_url`）：存在单独的存储桶里，只有部分节点有数据，不做改写。
pub fn is_mall_course_url(url: &str) -> bool {
    url.contains("/mallxcodeboss/") || url.contains("gen=playurlv2_itemsvideo")
}

/// 换主机（2.x `CDN.replace_netloc`）：与原主机相同时原样返回。
pub fn replace_netloc(url: &str, host: &str) -> String {
    match netloc_span(url) {
        Some((a, b)) if &url[a..b] != host => format!("{}{host}{}", &url[..a], &url[b..]),
        Some(_) => url.to_owned(),
        // 没有 netloc 时 urlparse 的 _replace 会在路径前补上 `//host`
        None => format!("//{host}{url}"),
    }
}

/// 用镜像表改写（2.x `CDN.replace`）：每条地址 × 每个镜像，地址在外层；会员购课程的地址跳过。
pub fn replace(urls: &[String], mirrors: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for url in urls.iter().filter(|u| !is_mall_course_url(u)) {
        for host in mirrors.iter().filter(|h| !h.is_empty()) {
            out.push(replace_netloc(url, host));
        }
    }
    out
}

/// 去重（保持顺序），去掉 `exclude` 中已有的，冷却中的节点整体挪到末尾（2.x `CDN.arrange`）。
fn arrange(
    urls: Vec<String>,
    exclude: &[Candidate],
    is_cooling: &dyn Fn(&str) -> bool,
) -> (Vec<String>, Vec<String>) {
    let mut seen: Vec<String> = Vec::new();
    let (mut healthy, mut cooling) = (Vec::new(), Vec::new());
    for url in urls {
        if url.is_empty() || seen.contains(&url) || exclude.iter().any(|c| c.url == url) {
            continue;
        }
        seen.push(url.clone());
        if is_cooling(netloc(&url)) {
            cooling.push(url);
        } else {
            healthy.push(url);
        }
    }
    (healthy, cooling)
}

/// 有序的候选地址（2.x `CDN.get_candidate_urls`，外加另一地区的兜底层）。
///
/// 1. 过滤黑名单；全部被过滤时退回未过滤的原始地址（劣质地址也好过没有地址，2.x `cdn.py:81-87`）；
/// 2. 用首选地区的镜像改写；`prefer_mirrors` 时镜像在前、原始地址在后，否则反之；
/// 3. 两层各自去重并把冷却中的节点挪到本层末尾，后一层去掉前一层已有的地址（2.x `cdn.py:89-103`）；
/// 4. **3.x 新增**：再用另一地区的镜像改写，作为最后一层（D22）。
///
/// `is_cooling(host)`：节点是否在冷却中（由下载引擎的节点健康度提供；不关心时传 `|_| false`）。
pub fn candidates(
    urls: &[String],
    opts: &CdnOptions,
    is_cooling: &dyn Fn(&str) -> bool,
) -> Vec<Candidate> {
    let mut filtered = filter(urls);
    if filtered.is_empty() {
        filtered = urls.iter().filter(|u| !u.is_empty()).cloned().collect();
    }
    let mirrored = replace(&filtered, opts.mirrors(opts.area));
    let (first, second) = if opts.prefer_mirrors {
        (
            (mirrored, CandidateKind::Mirror),
            (filtered.clone(), CandidateKind::Original),
        )
    } else {
        (
            (filtered.clone(), CandidateKind::Original),
            (mirrored, CandidateKind::Mirror),
        )
    };
    let mut out: Vec<Candidate> = Vec::new();
    let other = (
        replace(&filtered, opts.mirrors(opts.area.other())),
        CandidateKind::OtherAreaMirror,
    );
    for (list, kind) in [first, second, other] {
        let (healthy, cooling) = arrange(list, &out, is_cooling);
        out.extend(
            healthy
                .into_iter()
                .chain(cooling)
                .map(|url| Candidate { url, kind }),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn netloc_like_urlparse() {
        assert_eq!(netloc("https://a.b:443/x?y#z"), "a.b:443");
        assert_eq!(netloc("https://a.b?x"), "a.b");
        assert_eq!(netloc("//a.b/x"), "a.b");
        assert_eq!(netloc("a.b/x"), "");
        assert_eq!(netloc("https://[::1/x"), "");
        assert_eq!(netloc("https://u:p@h/x"), "u:p@h");
        assert_eq!(netloc("1http://a/x"), "");
    }

    #[test]
    fn filter_matches_host_only() {
        let urls = v(&[
            "https://xy-mcdn.bilivideo.cn/a",
            "https://upos-sz-mirrorcos.bilivideo.com/a?from=pcdn",
            "",
            "https://upos-sz-mirror14b.bilivideo.com/a",
        ]);
        assert_eq!(
            filter(&urls),
            v(&["https://upos-sz-mirrorcos.bilivideo.com/a?from=pcdn"])
        );
    }

    #[test]
    fn replace_and_mall() {
        assert_eq!(
            replace_netloc("https://a/x?q", "b"),
            "https://b/x?q".to_owned()
        );
        assert_eq!(replace_netloc("https://a/x", "a"), "https://a/x".to_owned());
        assert_eq!(replace_netloc("/x", "b"), "//b/x".to_owned());
        let mall = v(&["https://a/mallxcodeboss/v.mp4"]);
        assert!(replace(&mall, &v(&["m"])).is_empty());
        assert!(is_mall_course_url("https://a/x?gen=playurlv2_itemsvideo"));
    }

    #[test]
    fn candidates_order_and_other_area() {
        let urls = v(&[
            "https://orig.bilivideo.com/a",
            "https://x.mcdn.bilivideo.cn/a",
        ]);
        let opts = CdnOptions {
            cn_mirrors: v(&["c1", "c2"]),
            ov_mirrors: v(&["o1", "c1"]),
            ..CdnOptions::default()
        };
        let got = candidates(&urls, &opts, &|_| false);
        let urls_of = |k: CandidateKind| -> Vec<&str> {
            got.iter()
                .filter(|c| c.kind == k)
                .map(|c| c.url.as_str())
                .collect()
        };
        assert_eq!(
            urls_of(CandidateKind::Mirror),
            ["https://c1/a", "https://c2/a"]
        );
        assert_eq!(
            urls_of(CandidateKind::Original),
            ["https://orig.bilivideo.com/a"]
        );
        // 另一地区与前面重复的 c1 去掉
        assert_eq!(urls_of(CandidateKind::OtherAreaMirror), ["https://o1/a"]);
        assert_eq!(got[0].kind, CandidateKind::Mirror);

        let not_preferred = CdnOptions {
            prefer_mirrors: false,
            area: Area::Ov,
            ..opts
        };
        // 首选地区为海外：海外镜像 [o1, c1]、另一地区 [c1, c2]；冷却中的 o1 只挪到本层末尾，不跨层
        let got = candidates(&urls, &not_preferred, &|h| h == "o1");
        let order: Vec<&str> = got.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(
            order,
            [
                "https://orig.bilivideo.com/a",
                "https://c1/a",
                "https://o1/a",
                "https://c2/a"
            ]
        );
        assert_eq!(Area::Ov.other(), Area::Cn);
    }

    #[test]
    fn all_filtered_falls_back_to_raw() {
        let urls = v(&["https://a.mcdn.x/1", "", "https://a.mcdn.x/1"]);
        let got = candidates(
            &urls,
            &CdnOptions {
                cn_mirrors: vec![],
                ov_mirrors: vec![],
                ..CdnOptions::default()
            },
            &|_| false,
        );
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, CandidateKind::Original);
    }
}
