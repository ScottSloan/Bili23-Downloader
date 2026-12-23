//! 互动视频的增量探查（P3 清单第 4 项；草案 01 §8；2.x `parse/parser/video.py:43-200`、`parse/episode/dynamic.py:142-163`）。
//!
//! 解析到互动视频时，parser 只给出 [`Interactive`]（来源标为"可以探查"）；用户确认后，由
//! `parse.explore_interactive` 用 [`Explorer`] 逐步探查：
//!
//! 1. 用播放器接口（D02）取 `graph_version`（参数与 2.x 相同：`aid cid isGaiaAvoided=False web_location=1315873`
//!    加 `dm_img_*`）；
//! 2. 从起始节点（`cid`，`edge_id = 0`）开始广度优先：请求 P02 `edgeinfo_v2`（`bvid graph_version edge_id`），
//!    得到当前节点的标题与各选项；按 `(cid, edge_id)` 去重，节点按 `cid` 去重（剧情图可能有环）；
//! 3. 每发现一个新节点就产出一个条目，形态为 `InteractiveNode`，时长 0（未知），字段与 2.x
//!    `DynamicEpisodeParser.update` 一致。
//!
//! 每一步只发一个请求，调用方在两步之间节流、检查取消；超过节点上限时停止并报告"未探查完"。

use std::collections::{HashMap, HashSet, VecDeque};

use bili23_domain::{
    ContentKind, CoreError, LinkKind, NodeKind, ParsedGroup, ParsedItem, ParsedNode, ParsedSource,
    Shape,
};
use serde_json::Value;

use crate::endpoints;
use crate::net::{ApiClient, ApiRequest};
use crate::parse::build::{arr, s, schema, titles, u};
use crate::parse::video::{Interactive, video_url};
use crate::risk::fingerprint::DM_GRAPH;

/// 默认的节点上限（P3 清单第 4 项）。
pub const DEFAULT_MAX_NODES: usize = 500;

/// 互动视频来源的类别（2.x `ParserType.INTERACTIVE_VIDEO`）。
pub const CATEGORY: &str = "INTERACTIVE_VIDEO";

/// 剧情图中的一个选项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// 选项（边）的 ID
    pub edge_id: u64,
    /// 选项文字
    pub name: String,
    /// 指向的节点
    pub target_cid: Option<u64>,
}

/// 取 `graph_version` 的请求（D02）。
pub fn graph_version_request(aid: u64, cid: u64) -> ApiRequest {
    DM_GRAPH.apply(
        ApiRequest::new(&endpoints::PLAYER_V2)
            .param("aid", aid.to_string())
            .param("cid", cid.to_string())
            // 2.x 传的是 Python 的 False，经 urlencode 后是字符串 "False"
            .param("isGaiaAvoided", "False")
            .param("web_location", 1_315_873),
    )
}

/// 取节点信息的请求（P02）。
pub fn edge_request(bvid: &str, graph_version: u64, edge_id: u64) -> ApiRequest {
    ApiRequest::new(&endpoints::STEIN_EDGE)
        .param("bvid", bvid)
        .param("graph_version", graph_version.to_string())
        .param("edge_id", edge_id.to_string())
}

/// 节点标题（2.x `_get_node_title`）：`title`，没有时取 `story_list[0].title`。
fn node_title(data: &Value) -> String {
    let t = s(data, "title");
    if !t.is_empty() {
        return t;
    }
    arr(data, "story_list")
        .first()
        .map(|x| s(x, "title"))
        .unwrap_or_default()
}

/// 节点的选项（2.x `_build_options`）：各问题的各选项，按出现顺序。
fn choices(data: &Value) -> Vec<Choice> {
    let edges = data.get("edges").unwrap_or(&Value::Null);
    arr(edges, "questions")
        .iter()
        .flat_map(|q| arr(q, "choices"))
        .map(|c| Choice {
            edge_id: u(c, "id"),
            name: s(c, "option"),
            target_cid: c.get("cid").and_then(Value::as_u64),
        })
        .collect()
}

/// 增量探查的状态。
#[derive(Debug, Clone)]
pub struct Explorer {
    info: Interactive,
    graph_version: u64,
    pending: VecDeque<(u64, u64)>,
    visited: HashSet<(u64, u64)>,
    /// 节点 cid → 在 `items` 中的下标
    index: HashMap<u64, usize>,
    options: Vec<Vec<Choice>>,
    items: Vec<ParsedItem>,
}

impl Explorer {
    /// 开始探查：取 `graph_version`。
    ///
    /// # Errors
    ///
    /// 网络与接口错误；响应中没有 `interaction.graph_version`（不是互动视频，或剧情图失效）时返回 `PARSE_SCHEMA_CHANGED`。
    pub async fn start(api: &ApiClient, info: Interactive) -> Result<Self, CoreError> {
        let v = api.json(&graph_version_request(info.aid, info.cid)).await?;
        let gv = v
            .get("data")
            .and_then(|d| d.get("interaction"))
            .and_then(|i| i.get("graph_version"))
            .and_then(Value::as_u64)
            .ok_or_else(|| schema("D02", "missing interaction.graph_version"))?;
        Ok(Self::with_graph_version(info, gv))
    }

    /// 用已知的 `graph_version` 开始（测试用）。
    pub fn with_graph_version(info: Interactive, graph_version: u64) -> Self {
        Self {
            pending: VecDeque::from([(info.cid, 0)]),
            info,
            graph_version,
            visited: HashSet::new(),
            index: HashMap::new(),
            options: Vec::new(),
            items: Vec::new(),
        }
    }

    /// 是否已探查完（没有待访问的状态）。
    pub fn is_done(&self) -> bool {
        self.pending
            .iter()
            .all(|state| self.visited.contains(state))
    }

    /// 已发现的节点数。
    pub fn node_count(&self) -> usize {
        self.items.len()
    }

    /// `graph_version`。
    pub fn graph_version(&self) -> u64 {
        self.graph_version
    }

    /// 某个节点的选项（按发现顺序；测试与诊断用）。
    pub fn choices_of(&self, cid: u64) -> Option<&[Choice]> {
        self.index.get(&cid).map(|&i| self.options[i].as_slice())
    }

    /// 走一步：访问下一个未访问的 `(cid, edge_id)` 状态，返回这一步新发现的条目（节点已存在时为 `None`）。
    /// 已探查完时直接返回 `Ok(None)`，不发请求。
    ///
    /// # Errors
    ///
    /// 网络与接口错误。出错时这一状态不记为已访问，可以重试。
    pub async fn step(&mut self, api: &ApiClient) -> Result<Option<ParsedItem>, CoreError> {
        let Some((cid, edge_id)) = self.next_state() else {
            return Ok(None);
        };
        let v = api
            .json(&edge_request(&self.info.bvid, self.graph_version, edge_id))
            .await?;
        let data = v.get("data").unwrap_or(&Value::Null);
        self.pending.pop_front();
        Ok(self.apply(cid, edge_id, data))
    }

    /// 下一个要访问的状态（跳过已访问的）。
    fn next_state(&mut self) -> Option<(u64, u64)> {
        while let Some(&state) = self.pending.front() {
            if self.visited.contains(&state) {
                self.pending.pop_front();
            } else {
                return Some(state);
            }
        }
        None
    }

    /// 记下一次 `edgeinfo_v2` 的结果（2.x `get_edge_info` + `parse_interactive_video_episodes` 的一轮循环）。
    fn apply(&mut self, cid: u64, edge_id: u64, data: &Value) -> Option<ParsedItem> {
        let title = node_title(data);
        let (idx, new) = if let Some(&i) = self.index.get(&cid) {
            // 2.x 会更新节点对象的标题，但界面上的条目在创建时已经定下，不随之改变
            (i, None)
        } else {
            let item = self.item(cid, &title);
            self.index.insert(cid, self.items.len());
            self.items.push(item.clone());
            self.options.push(Vec::new());
            (self.items.len() - 1, Some(item))
        };
        for c in choices(data) {
            if !self.options[idx].iter().any(|o| o.edge_id == c.edge_id) {
                self.options[idx].push(c);
            }
        }
        self.visited.insert((cid, edge_id));
        for o in &self.options[idx] {
            if let Some(t) = o.target_cid
                && !self.visited.contains(&(t, o.edge_id))
            {
                self.pending.push_back((t, o.edge_id));
            }
        }
        new
    }

    /// 新节点的条目（2.x `DynamicEpisodeParser.update`）。
    fn item(&self, cid: u64, title: &str) -> ParsedItem {
        let i = &self.info;
        ParsedItem {
            order: self.items.len() as u64 + 1,
            title: title.to_owned(),
            aid: i.aid,
            bvid: i.bvid.clone(),
            cid,
            cover: i.cover.clone(),
            duration: 0,
            pubtime: i.pubtime,
            badge: i.badge.clone(),
            flags: i.flags,
            titles: titles(&[("collection_title", &i.title)]),
            url: video_url(&i.bvid, None),
            content: ContentKind::Ugc,
            shape: Some(Shape::InteractiveNode),
            meta: Some(0),
            ..ParsedItem::default()
        }
    }

    /// 到目前为止的来源：剧情图（`InteractiveGraph`）下平铺已发现的节点。
    pub fn source(&self) -> ParsedSource {
        placeholder(&self.info, self.items.clone())
    }
}

/// 互动视频来源（探查之前没有条目）。
pub fn placeholder(info: &Interactive, items: Vec<ParsedItem>) -> ParsedSource {
    let mut root = ParsedGroup::new(NodeKind::InteractiveGraph, info.title.clone());
    root.children = items
        .into_iter()
        .map(|it| ParsedNode::Item(Box::new(it)))
        .collect();
    ParsedSource {
        link_kind: LinkKind::Video,
        title: info.title.clone(),
        category: CATEGORY.to_owned(),
        page: 1,
        pagination: None,
        target: None,
        redirects: Vec::new(),
        root,
        metas: vec![info.meta.clone()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn info() -> Interactive {
        Interactive {
            aid: 1,
            bvid: "BV1".into(),
            cid: 10,
            title: "T".into(),
            cover: "c".into(),
            pubtime: 5,
            badge: String::new(),
            flags: bili23_domain::ItemFlags::empty(),
            meta: json!({}),
        }
    }

    fn edge(title: &str, choices: &[(u64, u64)]) -> Value {
        let cs: Vec<Value> = choices
            .iter()
            .map(|(id, cid)| json!({"id": id, "option": format!("o{id}"), "cid": cid}))
            .collect();
        json!({"title": title, "edges": {"questions": [{"type": 1, "choices": cs}]}})
    }

    #[test]
    fn bfs_with_cycle() {
        let mut e = Explorer::with_graph_version(info(), 7);
        assert!(!e.is_done());
        // 根节点 10 → 选项 1 到 20、选项 2 到 30
        let (cid, edge_id) = e.next_state().unwrap();
        e.pending.pop_front();
        let root = e
            .apply(cid, edge_id, &edge("开始", &[(1, 20), (2, 30)]))
            .unwrap();
        assert_eq!((root.order, root.cid, root.title.as_str()), (1, 10, "开始"));
        // 20 → 选项 3 回到 10（环）
        let (cid, edge_id) = e.next_state().unwrap();
        e.pending.pop_front();
        assert_eq!((cid, edge_id), (20, 1));
        e.apply(cid, edge_id, &edge("A", &[(3, 10)])).unwrap();
        // 30：story_list 提供标题
        let (cid, edge_id) = e.next_state().unwrap();
        e.pending.pop_front();
        let it = e
            .apply(cid, edge_id, &json!({"story_list": [{"title": "B"}]}))
            .unwrap();
        assert_eq!(it.title, "B");
        // 回到 10（经选项 3）：节点已存在，不产出条目，标题不变；10 的选项 1、2 指向的状态已访问
        let (cid, edge_id) = e.next_state().unwrap();
        e.pending.pop_front();
        assert_eq!((cid, edge_id), (10, 3));
        assert!(e.apply(cid, edge_id, &edge("改名", &[(1, 20)])).is_none());
        assert!(e.is_done());
        assert_eq!(e.node_count(), 3);
        assert_eq!(e.choices_of(10).unwrap().len(), 2);
        let src = e.source();
        assert_eq!(src.root.kind, NodeKind::InteractiveGraph);
        assert_eq!(src.root.items()[0].title, "开始");
        assert_eq!(src.root.items()[2].shape, Some(Shape::InteractiveNode));
        assert_eq!(src.category, CATEGORY);
        assert_eq!(e.graph_version(), 7);
    }

    #[test]
    fn requests_match_v2() {
        let r = graph_version_request(1, 2);
        let keys: Vec<&str> = r.params.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "aid",
                "cid",
                "isGaiaAvoided",
                "web_location",
                "dm_img_list",
                "dm_img_str",
                "dm_cover_img_str",
                "dm_img_inter"
            ]
        );
        let r = edge_request("BV1", 3, 0);
        assert_eq!(r.endpoint.id, "P02");
        assert_eq!(r.params.len(), 3);
        assert!(choices(&Value::Null).is_empty());
    }
}
