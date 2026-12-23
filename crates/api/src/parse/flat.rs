//! 平铺列表类来源的共用骨架（2.x `parse/episode/list_base.py:57-166` 的 `ListEpisodeParserBase`）。
//!
//! 合集 / 系列列表、个人空间、收藏夹、每周必看、稍后再看、历史记录这六类，接口返回的都是一个平铺的视频列表：
//! 建一个根分组（2.x 的树节点，`number` 为类别名、`title` 为来源标题）、逐条建条目、挂到根分组下。
//! 同一次解析的条目共用一份元数据（2.x 的同一个 `episode_id`），这里是 `metas[0]`。
//!
//! 搜索关键词沿用 2.x 的做法随链接传递（`parse/search_url.py`）；`ParseOptions::keyword` 给出时以它为准。

use bili23_domain::{
    LinkKind, NodeKind, PageInfo, ParsedGroup, ParsedItem, ParsedNode, ParsedSource,
};
use serde_json::Value;

use super::ParseOptions;
use super::build::{category_label, source_title};
use crate::endpoints;

/// 当前页码（2.x 的 `pn`；`ParseOptions::page` 为 0 时视为 1）。
pub fn page(opts: &ParseOptions) -> u32 {
    opts.page.max(1)
}

/// 搜索关键词（2.x `parse/search_url.py:25-35` 的 `extract_keyword`）：`opts.keyword` 优先；否则取链接查询串中
/// 名为 `param` 的参数（百分号解码、`+` 视为空格，与 `parse_qs` 一致），去掉首尾空白。
pub fn keyword(url: &str, param: &str, opts: &ParseOptions) -> String {
    if let Some(k) = &opts.keyword {
        return k.trim().to_owned();
    }
    let Some((_, query)) = url.split_once('?') else {
        return String::new();
    };
    let query = query.split('#').next().unwrap_or(query);
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == param)
        .map(|(_, v)| v.trim().to_owned())
        .unwrap_or_default()
}

/// 这类来源的接口用哪个参数传关键词（2.x `search_url.py:9-14`）；接口不支持搜索的为 `None`。
fn keyword_param(kind: LinkKind) -> Option<&'static str> {
    match kind {
        LinkKind::Space | LinkKind::Favlist | LinkKind::History => Some("keyword"),
        LinkKind::WatchLater => Some("key"),
        _ => None,
    }
}

/// 链接里带的搜索关键词；来源不支持搜索时为 `None`，没有搜索时为空串。
pub fn search_keyword(kind: LinkKind, url: &str) -> Option<String> {
    keyword_param(kind).map(|p| keyword(url, p, &ParseOptions::default()))
}

/// 把搜索关键词写进链接（2.x `build_search_url`）；关键词为空时去掉它，恢复为完整列表。来源不支持搜索时为 `None`。
pub fn search_url(kind: LinkKind, link: &str, keyword: &str) -> Option<String> {
    let param = keyword_param(kind)?;
    // 用户可以只写域名开头的链接
    let mut u = url::Url::parse(link)
        .or_else(|_| url::Url::parse(&format!("https://{link}")))
        .ok()?;
    let rest: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| k != param)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    u.set_query(None);
    let keyword = keyword.trim();
    if !rest.is_empty() || !keyword.is_empty() {
        let mut q = u.query_pairs_mut();
        q.extend_pairs(&rest);
        if !keyword.is_empty() {
            q.append_pair(param, keyword);
        }
    }
    Some(u.into())
}

/// 在来源标题中标注搜索关键词（2.x `parse/episode/base.py:17-27` 的 `with_search_keyword`）。
/// 文案取 2.x `Translator.TIP_MESSAGES("SEARCH_KEYWORD")` 的英文原文，只用于复刻 2.x 的来源标题。
pub fn with_keyword(title: &str, keyword: &str) -> String {
    if keyword.is_empty() {
        return title.to_owned();
    }
    let label = format!("Search: {keyword}");
    if title.is_empty() {
        // 历史记录、稍后再看本身没有标题，只保留关键词
        label
    } else {
        format!("{title} - {label}")
    }
}

/// 投稿页地址（2.x `list_base.py:164-166` 的 `build_video_url`）。
pub fn video_url(bvid: &str) -> String {
    format!("{}{bvid}", endpoints::VIDEO_PAGE)
}

/// Python 的真值判断（`if x:`）：`null`、`false`、`0`、空串、空数组、空对象为假；字段缺失也为假。
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
    }
}

/// 分页信息。`total` 为 2.x `get_extra_data` 读取的总数字段，接口没给时为 `None`。
pub fn pagination(page: u32, page_size: u32, total: Option<u64>) -> Option<PageInfo> {
    Some(PageInfo {
        page,
        page_size,
        total,
    })
}

/// 一个平铺来源的各项内容。
pub struct Flat {
    /// 链接类型
    pub link_kind: LinkKind,
    /// 类别键（2.x 的 `ParserType.value`，同时是 `NODE_TYPE_KEY`）
    pub category: &'static str,
    /// 根分组标题（2.x 的 `get_node_title`）
    pub node_title: String,
    /// 条目（`order` 已按出现顺序编号）
    pub items: Vec<ParsedItem>,
    /// 共用的元数据（2.x 的 `episode_data`）
    pub meta: Value,
    /// 页码
    pub page: u32,
    /// 分页信息
    pub pagination: Option<PageInfo>,
}

impl Flat {
    /// 组装成来源：根分组（`NodeKind::Root`）下挂全部条目，条目都引用 `metas[0]`；
    /// 来源标题按 2.x `update_episode_list` 的规则回退（`build::source_title`）。
    pub fn into_source(self) -> ParsedSource {
        let mut root = ParsedGroup::new(NodeKind::Root, self.node_title);
        root.children = self
            .items
            .into_iter()
            .map(|mut it| {
                it.meta = Some(0);
                ParsedNode::Item(Box::new(it))
            })
            .collect();
        let category = self.category.to_owned();
        ParsedSource {
            link_kind: self.link_kind,
            title: source_title(&root, &category),
            category,
            page: self.page,
            pagination: self.pagination,
            target: None,
            redirects: Vec::new(),
            root,
            metas: vec![self.meta],
        }
    }
}

/// 类别的显示名（历史记录、稍后再看的 `source_title` 元数据取它，2.x `list_base.py:104-106`）。
pub fn type_name(category: &str) -> &'static str {
    category_label(category)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bili23_domain::SourceKind;
    use serde_json::json;

    #[test]
    fn keyword_extraction() {
        let none = ParseOptions::default();
        assert_eq!(
            keyword("https://x/?keyword=%E7%BD%97+a%20&b=1", "keyword", &none),
            "罗 a"
        );
        assert_eq!(keyword("bili23://watch_later?key=k#f", "key", &none), "k");
        assert_eq!(keyword("bili23://watch_later?keyword=k", "key", &none), "");
        assert_eq!(keyword("bili23://history", "keyword", &none), "");
        let given = ParseOptions {
            keyword: Some(" x ".into()),
            ..ParseOptions::default()
        };
        assert_eq!(keyword("https://x/?keyword=y", "keyword", &given), "x");
        assert_eq!(page(&none), 1);
        assert_eq!(
            page(&ParseOptions {
                page: 3,
                ..ParseOptions::default()
            }),
            3
        );
    }

    #[test]
    fn search_urls_round_trip() {
        let fav = "https://space.bilibili.com/1/favlist?fid=2&keyword=old";
        let u = search_url(LinkKind::Favlist, fav, " 罗 翔&a ").unwrap();
        assert!(u.contains("fid=2") && !u.contains("old"), "{u}");
        assert_eq!(
            search_keyword(LinkKind::Favlist, &u).as_deref(),
            Some("罗 翔&a")
        );
        assert_eq!(
            search_url(LinkKind::Favlist, &u, "").unwrap(),
            "https://space.bilibili.com/1/favlist?fid=2"
        );
        let wl = search_url(LinkKind::WatchLater, "bili23://watch_later", "k").unwrap();
        assert_eq!(wl, "bili23://watch_later?key=k");
        assert_eq!(
            search_keyword(LinkKind::WatchLater, "bili23://watch_later").as_deref(),
            Some("")
        );
        assert_eq!(
            search_url(LinkKind::Space, "space.bilibili.com/1", "k").as_deref(),
            Some("https://space.bilibili.com/1?keyword=k")
        );
        assert_eq!(search_url(LinkKind::List, fav, "k"), None);
        assert_eq!(search_keyword(LinkKind::Video, fav), None);
    }

    #[test]
    fn keyword_titles_and_truthiness() {
        assert_eq!(with_keyword("T", ""), "T");
        assert_eq!(with_keyword("T", "k"), "T - Search: k");
        assert_eq!(with_keyword("", "k"), "Search: k");
        assert_eq!(video_url("BV1"), format!("{}BV1", endpoints::VIDEO_PAGE));
        let v = json!({"n": null, "f": false, "z": 0, "o": 1, "s": "", "a": [], "m": {}, "mm": {"x": 1}});
        for k in ["n", "f", "z", "s", "a", "m", "missing"] {
            assert!(!truthy(v.get(k)), "{k}");
        }
        assert!(truthy(v.get("o")) && truthy(v.get("mm")));
        assert_eq!(type_name("HISTORY"), "History");
    }

    #[test]
    fn empty_and_fallback_titles() {
        let src = Flat {
            link_kind: LinkKind::History,
            category: "HISTORY",
            node_title: String::new(),
            items: vec![],
            meta: json!({}),
            page: 1,
            pagination: pagination(1, 20, None),
        }
        .into_source();
        // 没有条目时没有可回退的标题（与 2.x 一致）
        assert_eq!(src.title, "");
        assert_eq!(src.metas.len(), 1);
        let src = Flat {
            link_kind: LinkKind::History,
            category: "HISTORY",
            node_title: String::new(),
            items: vec![ParsedItem {
                order: 1,
                source: Some(SourceKind::History),
                ..ParsedItem::default()
            }],
            meta: json!({}),
            page: 2,
            pagination: None,
        }
        .into_source();
        assert_eq!(src.title, "History");
        assert_eq!(src.root.items()[0].meta, Some(0));
    }
}
