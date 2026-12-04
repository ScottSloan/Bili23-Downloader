//! CDN 候选地址（P3 清单 Q5 第 ①、④ 条中属于数据与纯函数的部分）：黑名单过滤、镜像改写、排出有序候选。
//!
//! 移植自 2.x `util/network/cdn.py`（v2.22.0 的 `CDN`，含 #569 即 `7637ac8e` 加入的 `get_candidate_layers`；冻结点 `492b87eb` 时为 66-212 行）。
//! 主机表（黑名单、镜像）是接口目录的一部分，定义在 [`crate::endpoints`]（ADR-000、R5 §5）。探测、回退、节点健康度
//! （`HostHealth`）属于下载引擎（`bili23-download`），这里只接受一个"是否冷却中"的判断函数。
//!
//! 候选分两层：B 站下发的原始地址（[`CandidateKind::Original`]）与用镜像表改写主机的地址（[`CandidateKind::Mirror`]）。
//! 不区分地区（有意差异 D22 的修订版，2026-12-04）：取流接口签发地址时已经按请求的出口地区分配了节点，镜像表只作兜底，
//! 国内与海外镜像合并为一份（国内在前、海外在后），与 2.x #569 一致。

use serde::{Deserialize, Serialize};

pub use crate::endpoints::{CDN_HOST_BLACKLIST as HOST_BLACKLIST, CDN_MIRRORS as MIRRORS};

/// 候选地址的选项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CdnOptions {
    /// 改写后的镜像排在原始地址之前（2.x `prefer_cdn_server_provider`，#569 起默认关闭）。
    ///
    /// 3.x 不开放这个设置（有意差异 D24）：下载引擎按层排序（`HostHealth::order`），原始地址恒在前；
    /// 这里只影响本函数输出的顺序，留给黄金样例与 v2.22.0 的两种取值逐条比对。
    pub prefer_mirrors: bool,
    /// 镜像主机名（改写目标）；为空表示不改写
    pub mirrors: Vec<String>,
}

impl Default for CdnOptions {
    fn default() -> Self {
        Self {
            prefer_mirrors: false,
            mirrors: MIRRORS.iter().map(|s| (*s).to_owned()).collect(),
        }
    }
}

/// 候选地址的来历。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateKind {
    /// 接口下发的原始地址（过滤后）
    Original,
    /// 用镜像表改写主机后的地址
    Mirror,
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

/// 有序的候选地址（2.x `CDN.get_candidate_layers` 两层拼接）。
///
/// 1. 过滤黑名单；全部被过滤时退回未过滤的原始地址（劣质地址也好过没有地址，2.x `cdn.py:85-92`）；
/// 2. 用镜像表改写；`prefer_mirrors` 时镜像在前、原始地址在后，否则反之（默认）；
/// 3. 两层各自去重并把冷却中的节点挪到本层末尾，后一层去掉前一层已有的地址（2.x `cdn.py:106-112`）。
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
    let mirrored = (replace(&filtered, &opts.mirrors), CandidateKind::Mirror);
    let original = (filtered, CandidateKind::Original);
    let layers = if opts.prefer_mirrors {
        [mirrored, original]
    } else {
        [original, mirrored]
    };
    let mut out: Vec<Candidate> = Vec::new();
    for (list, kind) in layers {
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
    fn candidates_order_and_layers() {
        let urls = v(&[
            "https://orig.bilivideo.com/a",
            "https://x.mcdn.bilivideo.cn/a",
            "https://m2/a",
        ]);
        let opts = CdnOptions {
            mirrors: v(&["m1", "m2"]),
            ..CdnOptions::default()
        };
        // 默认：原始地址在前，镜像兜底；镜像层去掉与原始层重复的 m2
        let got = candidates(&urls, &opts, &|_| false);
        let order: Vec<(&str, CandidateKind)> =
            got.iter().map(|c| (c.url.as_str(), c.kind)).collect();
        assert_eq!(
            order,
            [
                ("https://orig.bilivideo.com/a", CandidateKind::Original),
                ("https://m2/a", CandidateKind::Original),
                ("https://m1/a", CandidateKind::Mirror),
            ]
        );
        assert!(!CdnOptions::default().prefer_mirrors);
        assert_eq!(CdnOptions::default().mirrors.len(), MIRRORS.len());

        // 镜像优先；冷却中的 m1 只挪到本层末尾，不跨层
        let preferred = CdnOptions {
            prefer_mirrors: true,
            ..opts
        };
        let got = candidates(&urls, &preferred, &|h| h == "m1");
        let order: Vec<&str> = got.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(
            order,
            [
                "https://m2/a",
                "https://m1/a",
                "https://orig.bilivideo.com/a"
            ]
        );
        assert_eq!(got[2].kind, CandidateKind::Original);
    }

    #[test]
    fn all_filtered_falls_back_to_raw() {
        let urls = v(&["https://a.mcdn.x/1", "", "https://a.mcdn.x/1"]);
        let got = candidates(
            &urls,
            &CdnOptions {
                mirrors: vec![],
                ..CdnOptions::default()
            },
            &|_| false,
        );
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].kind, CandidateKind::Original);
    }
}
