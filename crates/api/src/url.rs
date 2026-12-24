//! URL 识别：13 类链接（P1 执行清单第 5 项）。
//!
//! 分类与 v2.22.0 一致：16 条链接规则加 4 条裸 ID 规则按顺序，取第一个命中的（2.x `util/common/data/url_pattern.py`，
//! `parse/worker.py:81-86`）。规则顺序是有意义的：`space.bilibili.com/{mid}/lists`、`/favlist` 都能被兜底的
//! `space` 规则匹配，必须排在它之前。
//!
//! 裸 ID 规则（`BV…`、`av…`、`ep…`、`ss…`、`md…`、`au…`、`am…`）的边界与 v2.22.0 一致（2.x #525，`2a887959`）：
//! BV 号恰为 `BV` 加 10 位字母数字，前后不是 ASCII 字母数字（紧贴汉字也识别）；其余前后不是 ASCII 字母数字、
//! 也不是汉字（U+4E00～U+9FFF）。2.x 用前后断言，`regex` 不支持断言，这里按边界字符类切出最长连续段、整段匹配，
//! 两者等价。冻结点 `492b87eb` 的 2.x 没有边界，`javascript` 会被当成投稿（有意差异 D9，v2.22.0 起收敛，残差见 D9）。
//!
//! 从链接本身能得到的 ID（不发请求）一并提取，提取规则对照各 parser（`video.py:204-212`、`bangumi.py:14-26`、
//! `list.py:15-48`、`favlist.py:15-22`、`space.py:20-24`、`lesson.py:74-88`、`popular.py:10-12`、`audio.py:13-20`）。
//! 短链展开、`md` 换 season、活动页解析都要发请求，放在 P2。

use std::sync::LazyLock;

use bili23_domain::{
    AudioRef, BangumiRef, CheeseRef, LinkKind, LinkTarget, ListRef, RecognizedLink, VideoRef,
};
use regex::Regex;

/// 识别失败。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    /// 不是支持的链接
    #[error("不是支持的链接")]
    NotRecognized,
    /// 能判断类型，但链接里缺少必要的 ID（2.x 在这里报"无效的链接"）
    #[error("{0} 链接缺少必要的 ID")]
    MissingId(LinkKind),
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("内置正则必须合法")
}

static RULES: LazyLock<Vec<(LinkKind, Regex)>> = LazyLock::new(|| {
    use LinkKind as K;
    vec![
        (K::Video, re(r"bilibili\.com/video/([a-zA-Z0-9]+)")),
        (
            K::Bangumi,
            re(r"bilibili\.com/bangumi/(play|media)/(ss\d+|ep\d+|md\d+)"),
        ),
        (K::Cheese, re(r"bilibili\.com/cheese/play/(ss\d+|ep\d+)")),
        (K::Lesson, re(r"mall\.bilibili\.com/lesson/play")),
        (K::List, re(r"space\.bilibili\.com/(\d+)/lists")),
        (K::Favlist, re(r"space\.bilibili\.com/(\d+)/favlist")),
        (K::Favlist, re(r"www\.bilibili\.com/list/ml(\d+)")),
        (K::Space, re(r"space\.bilibili\.com/(\d+)")),
        (K::Space, re(r"www\.bilibili\.com/medialist/play/(\d+)")),
        (K::List, re(r"bilibili\.com/list/(\d+)")),
        (K::Popular, re(r"bilibili\.com/v/popular")),
        (K::WatchLater, re(r"bili23://watch_later")),
        // 网页版稍后再看（v2.22.0，2.x #525）
        (K::WatchLater, re(r"bilibili\.com/list/watchlater")),
        (K::History, re(r"bili23://history")),
        (K::Festival, re(r"bilibili\.com/festival")),
        (K::B23, re(r"(b23\.tv|bili2233\.cn)")),
    ]
});

/// BV 号的边界：前后不是 ASCII 字母数字（2.x `(?<![a-zA-Z0-9])…(?![a-zA-Z0-9])`）。
const fn ascii_alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// 其余裸 ID 的边界：前后不是 ASCII 字母数字，也不是汉字 U+4E00～U+9FFF（2.x `(?<![a-zA-Z0-9一-鿿])…`）。
fn alnum_or_han(c: char) -> bool {
    c.is_ascii_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(&c)
}

/// 一条裸 ID 规则：类型、整段匹配的正则、边界字符类。
type BareRule = (LinkKind, Regex, fn(char) -> bool);

/// 裸 ID 规则，顺序同 2.x `bare_id_patterns`，排在全部链接规则之后。
static BARE: LazyLock<Vec<BareRule>> = LazyLock::new(|| {
    use LinkKind as K;
    vec![
        (K::Video, re(r"^[Bb][Vv][a-zA-Z0-9]{10}$"), ascii_alnum),
        (K::Video, re(r"^[Aa][Vv][0-9]+$"), alnum_or_han),
        (K::Bangumi, re(r"^(?:ep|ss|md)[0-9]+$"), alnum_or_han),
        (K::Audio, re(r"^(?:am|au)[0-9]+$"), alnum_or_han),
    ]
});

/// 规则中的字符都属于边界字符类，所以满足前后断言的匹配恰好是一段由该字符类组成的最长连续段。
fn bare_match(input: &str, r: &Regex, class: fn(char) -> bool) -> bool {
    input
        .split(|c: char| !class(c))
        .any(|run| !run.is_empty() && r.is_match(run))
}

/// 按 2.x 的规则顺序判断链接类型。
pub fn classify(input: &str) -> Option<LinkKind> {
    RULES
        .iter()
        .find(|(_, r)| r.is_match(input))
        .map(|(k, _)| *k)
        .or_else(|| {
            BARE.iter()
                .find(|(_, r, class)| bare_match(input, r, *class))
                .map(|(k, _, _)| *k)
        })
}

/// 链接的路径部分（去掉协议、主机、查询串与片段）。没有协议头时，第一个 `/` 之前视为主机。
fn path_of(input: &str) -> &str {
    let rest = input.split_once("://").map_or(input, |(_, r)| r);
    let rest = rest.find('/').map_or("", |i| &rest[i..]);
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    &rest[..end]
}

/// 查询参数（取第一个同名参数）。
fn query_param<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    let q = input.split_once('?')?.1;
    let q = q.split('#').next().unwrap_or(q);
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == name).then_some(v)
    })
}

fn digits<T: std::str::FromStr>(s: Option<&str>) -> Option<T> {
    let s = s?;
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok()
}

macro_rules! cached {
    ($name:ident, $pat:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| re($pat));
    };
}

cached!(VIDEO_URL, r"bilibili\.com/video/");
cached!(BVID, r"((?:BV|bv)[0-9A-Za-z]+)");
cached!(WATCH_LATER_BVID, r"bvid=([Bb][Vv][0-9A-Za-z]+)");
cached!(AID, r"(?:av|AV)([0-9]+)");
cached!(BANGUMI_ID, r"(ep|ss|md)([0-9]+)");
cached!(EP, r"ep([0-9]+)");
cached!(SS, r"ss([0-9]+)");
cached!(ML, r"ml([0-9]+)");
cached!(AU, r"au([0-9]+)");
cached!(AM, r"am([0-9]+)");
cached!(LISTS_ID, r"/lists/([0-9]+)");
cached!(PATH_MID, r"/([0-9]+)");

fn first_capture(r: &Regex, s: &str) -> Option<String> {
    r.captures(s)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_owned())
}

fn video(input: &str) -> Option<LinkTarget> {
    let page = digits(query_param(input, "p"));
    let video = if VIDEO_URL.is_match(input) {
        if let Some(bv) = first_capture(&BVID, input) {
            VideoRef::Bvid(bv)
        } else {
            VideoRef::Aid(first_capture(&AID, input)?.parse().ok()?)
        }
    } else {
        bare_video(input)?
    };
    Some(LinkTarget::Video { video, page })
}

/// 裸 ID 识别出的投稿：取命中裸 ID 规则的那一段（D9 残差：2.x 的 `parser/video.py:209-210` 在整段文本中搜
/// `(?:BV|bv)\w+`，`obvious BV1…` 会取到 `bvious`，`看看BV1…吧` 会把汉字也算进 BV 号）。
fn bare_video(input: &str) -> Option<VideoRef> {
    let run = |i: usize| {
        let (_, r, class) = &BARE[i];
        input
            .split(|c: char| !class(c))
            .find(|run| !run.is_empty() && r.is_match(run))
    };
    if let Some(bv) = run(0) {
        return Some(VideoRef::Bvid(bv.to_owned()));
    }
    Some(VideoRef::Aid(run(1)?[2..].parse().ok()?))
}

/// 网页版稍后再看链接中的 `bvid=`（2.x #525 `parser/watch_later.py` 的 `get_bvid`）：只认查询串中的参数，
/// 不在整条链接里搜，否则会先命中 `bvid` 这个参数名。
pub(crate) fn watch_later_bvid(input: &str) -> Option<String> {
    first_capture(&WATCH_LATER_BVID, input)
}

fn id_after(r: &Regex, input: &str) -> Option<u64> {
    first_capture(r, input)?.parse().ok()
}

fn bangumi(input: &str) -> Option<LinkTarget> {
    // 2.x 取 `ep|ss|md` 在链接中首次出现的那一个（bangumi.py:41-49）
    let m = BANGUMI_ID.captures(input)?;
    let id: u64 = m[2].parse().ok()?;
    let target = match &m[1] {
        "ep" => BangumiRef::Episode(id),
        "ss" => BangumiRef::Season(id),
        _ => BangumiRef::Media(id),
    };
    Some(LinkTarget::Bangumi { target })
}

fn cheese(input: &str) -> Option<LinkTarget> {
    let target = if let Some(ep) = id_after(&EP, input) {
        CheeseRef::Episode(ep)
    } else {
        CheeseRef::Season(id_after(&SS, input)?)
    };
    Some(LinkTarget::Cheese { target })
}

fn lesson(input: &str) -> LinkTarget {
    // 2.x 要求三个参数都是纯数字（lesson.py:77-83）
    let id = |n| {
        query_param(input, n)
            .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|v| v.parse().ok())
    };
    LinkTarget::Lesson {
        course_id: id("courseId"),
        lesson_id: id("lessonId"),
        item_id: id("itemId"),
    }
}

fn path_mid(input: &str) -> Option<u64> {
    first_capture(&PATH_MID, path_of(input))?.parse().ok()
}

fn list(input: &str) -> LinkTarget {
    let mid = path_mid(input);
    let path = path_of(input);
    let list = match query_param(input, "type") {
        Some(t) if t.starts_with("season") => first_capture(&LISTS_ID, path)
            .and_then(|s| s.parse().ok())
            .map_or(ListRef::Unspecified, |id| ListRef::Season { id }),
        Some(t) if t.starts_with("series") => first_capture(&LISTS_ID, path)
            .and_then(|s| s.parse().ok())
            .map_or(ListRef::Unspecified, |id| ListRef::Series { id }),
        _ if path.contains("/list/") => ListRef::PlayPage {
            sid: digits(query_param(input, "sid")),
            oid: digits(query_param(input, "oid")),
            bvid: query_param(input, "bvid")
                .filter(|v| v.len() > 2 && v[..2].eq_ignore_ascii_case("bv"))
                .map(str::to_owned),
        },
        _ => ListRef::Unspecified,
    };
    LinkTarget::List { mid, list }
}

fn favlist(input: &str) -> LinkTarget {
    let media_id = id_after(&ML, input).or_else(|| digits(query_param(input, "fid")));
    let owner_mid = input
        .contains("space.bilibili.com")
        .then(|| path_mid(input))
        .flatten();
    LinkTarget::Favlist {
        media_id,
        owner_mid,
    }
}

fn audio(input: &str) -> Option<LinkTarget> {
    let target = if let Some(sid) = id_after(&AU, input) {
        AudioRef::Song(sid)
    } else {
        AudioRef::Menu(id_after(&AM, input)?)
    };
    Some(LinkTarget::Audio { target })
}

/// 识别一条链接：判断类型，并提取链接本身包含的 ID。
///
/// # Errors
///
/// 不是支持的链接时返回 [`UrlError::NotRecognized`]；能判断类型、但链接里缺少必要的 ID 时返回 [`UrlError::MissingId`]。
pub fn recognize(input: &str) -> Result<RecognizedLink, UrlError> {
    let input = input.trim();
    let kind = classify(input).ok_or(UrlError::NotRecognized)?;
    let target = match kind {
        LinkKind::Video => video(input),
        LinkKind::Bangumi => bangumi(input),
        LinkKind::Cheese => cheese(input),
        LinkKind::Lesson => Some(lesson(input)),
        LinkKind::List => Some(list(input)),
        LinkKind::Favlist => Some(favlist(input)),
        LinkKind::Space => path_mid(input).map(|mid| LinkTarget::Space { mid }),
        LinkKind::Popular => Some(LinkTarget::Popular {
            weekly_number: digits(query_param(input, "num")),
        }),
        LinkKind::WatchLater => Some(LinkTarget::WatchLater),
        LinkKind::History => Some(LinkTarget::History),
        LinkKind::Festival => Some(LinkTarget::Festival),
        LinkKind::B23 => Some(LinkTarget::ShortLink),
        LinkKind::Audio => audio(input),
    }
    .ok_or(UrlError::MissingId(kind))?;
    Ok(RecognizedLink {
        input: input.to_owned(),
        target,
    })
}

/// RFC 3986 允许的字符。用白名单而不是"到空白为止"：中文分享文案里链接常紧跟着汉字、全角标点或 emoji
/// （2.x `gui/interface/parse.py` 的 `_URL_CHARS`）。
macro_rules! bilibili_url {
    ($prefix:literal) => {
        concat!(
            $prefix,
            r"(?:[A-Za-z0-9_-]+\.)*(?:bilibili\.com|b23\.tv|bili2233\.cn)/",
            r"[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=%]+"
        )
    };
}

/// 带协议头的 B 站链接。
static LINK_IN_TEXT: LazyLock<Regex> = LazyLock::new(|| re(bilibili_url!("https?://")));
/// 不带协议头的 B 站链接（整段匹配）。
static BARE_LINK: LazyLock<Regex> = LazyLock::new(|| re(concat!(bilibili_url!("^"), "$")));

/// 自动识别的文本长度上限（字符）：App 的分享文案是标题（上限 80 字）加一条短链；再长基本是文档、日志或代码，
/// 里面夹带的链接不是"想下载这个"的意思（2.x `CLIPBOARD_MAX_CHARS`）。
const AUTO_MAX_CHARS: usize = 500;

/// 去掉链接末尾的英文标点、引号与星号：它们是合法的 URL 字符，但在句末、括号里、Markdown 里不属于链接。
fn trim_tail(s: &str) -> &str {
    s.trim_end_matches([
        '.', ',', ';', ':', '!', '?', '\'', '"', '(', ')', '[', ']', '*',
    ])
}

/// 文本中带协议头的 B 站链接，按出现顺序，去重。
fn links_with_scheme(text: &str) -> Vec<String> {
    // Markdown 的 `[链接](链接)`：`](` 也在字符白名单里，不先断开会把两条连成一条
    let text = text.replace("](", " ");
    let mut out: Vec<String> = Vec::new();
    for m in LINK_IN_TEXT.find_iter(&text) {
        let link = trim_tail(m.as_str());
        if !out.iter().any(|x| x == link) {
            out.push(link.to_owned());
        }
    }
    out
}

/// 整段就是一条不带协议头的 B 站链接，或一个 BV 号。
fn whole_link(s: &str) -> bool {
    BARE_LINK.is_match(s) || BARE[0].1.is_match(s)
}

/// 从用户主动输入的文字（粘贴的分享文案、搜索框、CLI 的标准输入）里找出全部链接与编号，按出现顺序。
///
/// 逐行判断：
/// 1. 有带协议头的 B 站链接：取出这些链接，其余文字（标题、说明）忽略；
/// 2. 有其他网站的链接：这一行放弃，不去抠里面夹带的编号；
/// 3. 否则按空白分段，取其中整段是链接或 BV 号的；av / ep / ss / md / am / au 号前缀短，
///    只在这一行的每一段都是链接或编号时才算（`AV1`、`md5` 是编码与哈希算法的名字，所以 av 号至少三位）。
pub fn find_links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut found = links_with_scheme(line);
        if found.is_empty() && !line.contains("http://") && !line.contains("https://") {
            let words: Vec<&str> = line
                .split_whitespace()
                .map(trim_tail)
                .filter(|w| !w.is_empty())
                .collect();
            let all = words.iter().all(|w| whole_link(w) || weak_id(w));
            found = words
                .into_iter()
                .filter(|w| all || whole_link(w))
                .map(str::to_owned)
                .collect();
        }
        for link in found {
            if !out.contains(&link) {
                out.push(link);
            }
        }
    }
    out
}

/// 整段是一个 av / ep / ss / md / am / au 号，且不是常见的名词（`AV1`、`md5`）。
fn weak_id(s: &str) -> bool {
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    digits >= 3 && BARE[1..].iter().any(|(_, r, _)| r.is_match(s))
}

/// 把用户输入拆成要解析的来源：每行取 [`find_links`] 的结果；一条也没有的行原样保留，由解析给出
/// "无法识别"的错误（也包括 `bili23://` 伪链接与 `av2` 这样的短编号）。空行略去。
pub fn split_inputs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let found = find_links(line);
        if found.is_empty() {
            out.push(line.to_owned());
        } else {
            out.extend(found);
        }
    }
    out
}

/// 从剪贴板内容中自动识别要解析的链接。用户没有主动要求解析，所以只认强信号，宁可漏掉也不误触发
/// （2.x #584，`8154cc02`）：
///
/// - 带协议头的 B 站链接可以出现在句子中间；有其他网站的链接时整段放弃；
/// - 不带协议头的链接与 BV 号必须整段就是它本身；
/// - av / ep / ss / md / am / au 号一律不认；超过 500 字不识别。
pub fn auto_link(text: &str) -> Option<String> {
    let text = text.trim();
    if text.chars().count() > AUTO_MAX_CHARS {
        return None;
    }
    let link = match links_with_scheme(text).into_iter().next() {
        Some(l) => l,
        None if text.contains("http://") || text.contains("https://") => return None,
        None => Some(trim_tail(text)).filter(|t| whole_link(t))?.to_owned(),
    };
    recognize(&link).is_ok().then_some(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(
            path_of("https://space.bilibili.com/123/favlist?fid=4#x"),
            "/123/favlist"
        );
        assert_eq!(path_of("space.bilibili.com/123"), "/123");
        assert_eq!(path_of("BV1xx411c7mD"), "");
        assert_eq!(query_param("a?x=1&y=2#f", "y"), Some("2"));
        assert_eq!(query_param("a?x=1", "z"), None);
        assert_eq!(query_param("a", "x"), None);
        assert_eq!(digits::<u32>(Some("12ab")), Some(12));
        assert_eq!(digits::<u32>(Some("ab")), None);
    }

    #[test]
    fn targets() {
        let t = |s: &str| recognize(s).unwrap().target;
        assert_eq!(
            t("https://www.bilibili.com/video/BV1HW1MzZERS/?p=2"),
            LinkTarget::Video {
                video: VideoRef::Bvid("BV1HW1MzZERS".into()),
                page: Some(2)
            }
        );
        assert_eq!(
            t("av170001"),
            LinkTarget::Video {
                video: VideoRef::Aid(170_001),
                page: None
            }
        );
        assert_eq!(
            t("md28222083"),
            LinkTarget::Bangumi {
                target: BangumiRef::Media(28_222_083)
            }
        );
        assert_eq!(
            t("https://www.bilibili.com/cheese/play/ep1234"),
            LinkTarget::Cheese {
                target: CheeseRef::Episode(1234)
            }
        );
        assert_eq!(
            t("https://mall.bilibili.com/lesson/play?courseId=1&lessonId=x&itemId=3"),
            LinkTarget::Lesson {
                course_id: Some(1),
                lesson_id: None,
                item_id: Some(3)
            }
        );
        assert_eq!(
            t("https://space.bilibili.com/9/lists/2546?type=season"),
            LinkTarget::List {
                mid: Some(9),
                list: ListRef::Season { id: 2546 }
            }
        );
        assert_eq!(
            t("https://space.bilibili.com/9/lists/30574?type=series"),
            LinkTarget::List {
                mid: Some(9),
                list: ListRef::Series { id: 30_574 }
            }
        );
        assert_eq!(
            t("https://space.bilibili.com/9/lists"),
            LinkTarget::List {
                mid: Some(9),
                list: ListRef::Unspecified
            }
        );
        assert_eq!(
            t("https://www.bilibili.com/list/456?sid=789&oid=123&bvid=BV1xx411c7mD"),
            LinkTarget::List {
                mid: Some(456),
                list: ListRef::PlayPage {
                    sid: Some(789),
                    oid: Some(123),
                    bvid: Some("BV1xx411c7mD".into())
                }
            }
        );
        assert_eq!(
            t("https://space.bilibili.com/123/favlist?fid=456"),
            LinkTarget::Favlist {
                media_id: Some(456),
                owner_mid: Some(123)
            }
        );
        assert_eq!(
            t("https://www.bilibili.com/medialist/play/5"),
            LinkTarget::Space { mid: 5 }
        );
        assert_eq!(
            t("au1"),
            LinkTarget::Audio {
                target: AudioRef::Song(1)
            }
        );
        assert_eq!(t("https://b23.tv/x"), LinkTarget::ShortLink);
        assert_eq!(
            recognize("  bili23://history ").unwrap().input,
            "bili23://history"
        );
    }

    #[test]
    fn errors_and_batch() {
        assert_eq!(
            recognize("https://example.com/"),
            Err(UrlError::NotRecognized)
        );
        assert_eq!(
            recognize("https://www.bilibili.com/video/"),
            Err(UrlError::NotRecognized)
        );
        assert_eq!(
            recognize("https://www.bilibili.com/video/xyz"),
            Err(UrlError::MissingId(LinkKind::Video))
        );
        assert!(
            UrlError::MissingId(LinkKind::Video)
                .to_string()
                .contains("video")
        );
        assert!(!UrlError::NotRecognized.to_string().is_empty());
    }

    /// 与 v2.22.0 `test/test_url_pattern.py` 的裸 ID 与稍后再看用例一致（2.x #525）。
    #[test]
    fn v2_22_bare_ids_and_watch_later() {
        let k = |s: &str| classify(s).map(LinkKind::as_str);
        for (input, want) in [
            (
                "https://www.bilibili.com/list/watchlater?bvid=BV1xx411c7mD",
                "watch_later",
            ),
            ("https://www.bilibili.com/list/watchlater/", "watch_later"),
            (
                "https://www.bilibili.com/list/watchlater?oid=xxx",
                "watch_later",
            ),
            (
                "bilibili.com/list/watchlater?bvid=BV1xx411c7mD",
                "watch_later",
            ),
            (
                "https://www.bilibili.com/list/456?oid=789&bvid=BV1xx411c7mD",
                "list",
            ),
            ("BV1xx411c7mD", "video"),
            ("av1230", "video"),
            ("ep456", "bangumi"),
            ("md123", "bangumi"),
            ("au789", "audio"),
            ("am789", "audio"),
            ("ss123 是第几集", "bangumi"),
            ("au789 号用户", "audio"),
            ("file.md5.txt", "bangumi"),
            ("看看BV1xx411c7mD吧", "video"),
            ("BV1xx411c7mD这是标题", "video"),
        ] {
            assert_eq!(k(input), Some(want), "{input}");
        }
        for input in [
            "BV1xx411c7mDextra",
            "BV1xx411c7m",
            "用md5",
            "md5校验",
            "看am789",
            "评分ep123很高",
            "看看av1230吧",
            "ss456看",
            "看这个au789",
            "have a nice day",
            "javascript",
            "obvious",
            "step1 finish",
            "cmd5",
            "team123",
            "plateau1",
            "今天天气不错",
            "",
        ] {
            assert_eq!(k(input), None, "{input}");
        }
        let t = |s: &str| recognize(s).unwrap().target;
        assert_eq!(
            t("https://www.bilibili.com/list/watchlater?bvid=BV1xx411c7mD"),
            LinkTarget::WatchLater
        );
        assert_eq!(
            t("看看BV1xx411c7mD吧"),
            LinkTarget::Video {
                video: VideoRef::Bvid("BV1xx411c7mD".into()),
                page: None
            }
        );
        assert_eq!(
            t("obvious BV1xx411c7mD"),
            LinkTarget::Video {
                video: VideoRef::Bvid("BV1xx411c7mD".into()),
                page: None
            }
        );
        assert_eq!(
            t("have av1230"),
            LinkTarget::Video {
                video: VideoRef::Aid(1230),
                page: None
            }
        );
        assert_eq!(
            watch_later_bvid(
                "https://www.bilibili.com/list/watchlater?oid=1&bvid=BV1xx411c7mD&spm_id_from=x"
            ),
            Some("BV1xx411c7mD".into())
        );
        assert_eq!(
            watch_later_bvid("https://www.bilibili.com/list/watchlater"),
            None
        );
    }

    const BV: &str = "BV1Yb1pzDE5g";

    /// 移植 2.x `test/test_clipboard_parse.py`（`8154cc02`）中命中的用例。
    #[test]
    fn auto_link_takes_strong_signals() {
        let url = format!("https://www.bilibili.com/video/{BV}");
        let cases = [
            (format!("看这个 {url} 挺有意思"), url.clone()),
            (format!("看 {url}。不错"), url.clone()),
            (format!("看 {url}不错"), url.clone()),
            (format!("{url}?p=2&t=10"), format!("{url}?p=2&t=10")),
            (format!("({url}), nice"), url.clone()),
            (format!("\t{BV} \r\n"), BV.to_owned()),
            (
                format!("【{}-哔哩哔哩】 https://b23.tv/AbCdEf", "标".repeat(80)),
                "https://b23.tv/AbCdEf".to_owned(),
            ),
        ];
        for (text, want) in cases {
            assert_eq!(auto_link(&text).as_deref(), Some(want.as_str()), "{text}");
        }
        let watch =
            format!("https://www.bilibili.com/list/watchlater?oid=1&bvid={BV}&spm_id_from=333.788");
        assert_eq!(auto_link(&watch), Some(watch.clone()));
        for same in [
            "https://b23.tv/abc123",
            "b23.tv/AbCdEf",
            "space.bilibili.com/123/favlist?fid=789",
            "space.bilibili.com/123/lists/456?type=season",
            "www.bilibili.com/video/BV1xx411c7mD?p=3",
            "https://www.bilibili.com/bangumi/play/ep123",
        ] {
            assert_eq!(auto_link(same).as_deref(), Some(same));
        }
        assert_eq!(
            auto_link("  b23.tv/AbCdEf.\n").as_deref(),
            Some("b23.tv/AbCdEf")
        );
        for text in [
            "see https://b23.tv/AbCdEf.",
            "[x](https://b23.tv/AbCdEf)",
            "[https://b23.tv/AbCdEf](https://b23.tv/AbCdEf)",
            "'https://b23.tv/AbCdEf'",
            "**https://b23.tv/AbCdEf**",
            "快看https://b23.tv/AbCdEf……",
            "https://b23.tv/AbCdEf——太好笑了",
            "https://b23.tv/AbCdEf😂",
        ] {
            assert_eq!(
                auto_link(text).as_deref(),
                Some("https://b23.tv/AbCdEf"),
                "{text}"
            );
        }
    }

    /// 同上，不应命中的用例。
    #[test]
    fn auto_link_ignores_everything_else() {
        let long = format!("{} https://www.bilibili.com/video/{BV}", "正文".repeat(500));
        assert_eq!(auto_link(&long), None);
        for text in [
            "b23.tv/AbCdEf这视频不错",
            "UP 主空间在 space.bilibili.com/12345 里",
            "GET www.bilibili.com/festival/2026 403",
            "https://example.com/video/BV1Yb1pzDE5g",
            "https://www.google.com",
            "https://notbilibili.com/video/BV1Yb1pzDE5g",
            "BV1Yb1pzDE5g 这是标题",
            "看看BV1Yb1pzDE5g吧",
            "[2026-12-09 10:00:01] INFO 已自动解析，链接: BV1Yb1pzDE5g",
            "av123",
            "AV1",
            "ep123",
            "ss456",
            "md5",
            "am789",
            "au3",
            "用md5校验",
            "am5月",
            "评分ep123很高",
            "step1 finish",
            "team123",
            "看看av123吧",
            "视频编码选 AV1 还是 HEVC？",
            "codec: AV1",
            "hashlib.md5(data).hexdigest()",
            "see ep1 and ep2",
            "会议 9:00 am1 号楼",
            "have a nice day",
            "java code",
            "obvious",
            "bravo123",
            "",
            "   ",
            "今天天气不错",
        ] {
            assert_eq!(auto_link(text), None, "{text}");
        }
    }

    #[test]
    fn find_links_in_typed_text() {
        let f = |s: &str| find_links(s);
        assert_eq!(
            f("【标题】 https://b23.tv/AbCdEf"),
            ["https://b23.tv/AbCdEf"]
        );
        assert_eq!(
            f("第一个 https://b23.tv/a 第二个 https://b23.tv/b\n又是 https://b23.tv/a"),
            ["https://b23.tv/a", "https://b23.tv/b"]
        );
        assert_eq!(f("BV1Yb1pzDE5g av170001 ep123"), [BV, "av170001", "ep123"]);
        assert_eq!(f("BV1Yb1pzDE5g 这是标题"), [BV]);
        assert_eq!(f("第 2 季 ep345 更新了吗"), [""; 0]);
        for none in [
            "AV1",
            "md5",
            "星海旅人",
            "https://example.com/video/BV1Yb1pzDE5g",
            "",
        ] {
            assert!(f(none).is_empty(), "{none}");
        }
    }

    /// 没有链接的行原样保留；结果再拆一次不变（恢复会话时会再经过一次）。
    #[test]
    fn split_inputs_keeps_unrecognized_lines() {
        let out = split_inputs(
            "【标题】 https://b23.tv/AbCdEf\n\nbili23://watch_later\n av2 \n随便写的\nBV1Yb1pzDE5g",
        );
        assert_eq!(
            out,
            [
                "https://b23.tv/AbCdEf",
                "bili23://watch_later",
                "av2",
                "随便写的",
                BV
            ]
        );
        assert_eq!(split_inputs(&out.join("\n")), out);
    }
}
