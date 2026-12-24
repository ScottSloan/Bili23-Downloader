//! 选择表达式（`selection.resolve`，草案 01 §6）。CLI 的 `--select` 与 GUI 的"批量选择"共用一套语法。
//!
//! | 子句 | 含义 |
//! |---|---|
//! | `all` | 来源内全部条目，包括尚未加载的页（结果中列出需要先加载的来源，#489） |
//! | `loaded` | 已加载的全部条目 |
//! | `target` | 目标条目 |
//! | `1,3-5,8-` | 按来源内全局序号 |
//! | `main` | 番剧正片（其他内容类型的条目都算） |
//! | `section:2`、`section:"花絮"` | 按章节（序号从 1 开始，或标题） |
//! | `page:1-3` | 按页码 |
//! | `source:2` | 限定到第 2 个来源（批量模式） |
//! | `available` | 去掉不可用的条目（失效、需付费等） |
//! | `not-in-library` | 去掉媒体库中已经完整的条目（草案 03 §6.3）；查不了库时不过滤，结果中标记 `library_unavailable` |
//! | `!子句` | 排除 |
//!
//! 多个子句用空格分隔，表示取交集；只有排除子句时，从 `loaded` 开始排除。

use std::collections::{HashMap, HashSet};

use bili23_domain::{
    ContentKind, CoreError, ErrorCode, ItemAccess, NodeId, NodeKind, NodeView, SelectionResult,
    SessionId, TargetState,
};

use crate::App;
use bili23_api::parse::bangumi::MAIN_SECTION;

use crate::session::{build_nodes, locate};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Clause {
    All,
    Loaded,
    Target,
    Main,
    Available,
    NotInLibrary,
    Orders(Vec<(u64, Option<u64>)>),
    Section(SectionRef),
    Pages(Vec<(u64, Option<u64>)>),
    Source(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SectionRef {
    Index(usize),
    Title(String),
}

fn bad(expr: &str, why: &str) -> CoreError {
    CoreError::new(ErrorCode::ArgBadSelection, format!("bad selection: {why}")).with("expr", expr)
}

/// `1,3-5,8-` → 闭区间列表（`None` 表示到末尾）。
fn ranges(text: &str, expr: &str) -> Result<Vec<(u64, Option<u64>)>, CoreError> {
    text.split(',')
        .map(|part| {
            let num = |s: &str| {
                s.trim()
                    .parse::<u64>()
                    .map_err(|_| bad(expr, "not a number"))
            };
            match part.split_once('-') {
                Some((a, "")) => Ok((num(a)?, None)),
                Some((a, b)) => {
                    let (a, b) = (num(a)?, num(b)?);
                    if a > b {
                        Err(bad(expr, "range start after end"))
                    } else {
                        Ok((a, Some(b)))
                    }
                }
                None => {
                    let n = num(part)?;
                    Ok((n, Some(n)))
                }
            }
        })
        .collect()
}

fn in_ranges(v: u64, r: &[(u64, Option<u64>)]) -> bool {
    r.iter().any(|(a, b)| v >= *a && b.is_none_or(|b| v <= b))
}

/// 按空白切分，但引号内的空白不切分。
fn tokens(expr: &str) -> Result<Vec<String>, CoreError> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in expr.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if quoted {
        return Err(bad(expr, "unbalanced quote"));
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

fn parse_clause(tok: &str, expr: &str) -> Result<Clause, CoreError> {
    Ok(match tok {
        "all" => Clause::All,
        "loaded" => Clause::Loaded,
        "target" => Clause::Target,
        "main" => Clause::Main,
        "available" => Clause::Available,
        "not-in-library" => Clause::NotInLibrary,
        _ if tok.starts_with("section:") => {
            let v = &tok["section:".len()..];
            if let Some(t) = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
                Clause::Section(SectionRef::Title(t.to_owned()))
            } else if let Ok(n) = v.parse::<usize>() {
                Clause::Section(SectionRef::Index(n))
            } else if v.is_empty() {
                return Err(bad(expr, "empty section"));
            } else {
                Clause::Section(SectionRef::Title(v.to_owned()))
            }
        }
        _ if tok.starts_with("page:") => Clause::Pages(ranges(&tok["page:".len()..], expr)?),
        _ if tok.starts_with("source:") => Clause::Source(
            tok["source:".len()..]
                .parse()
                .map_err(|_| bad(expr, "bad source index"))?,
        ),
        _ if tok
            .chars()
            .all(|c| c.is_ascii_digit() || c == ',' || c == '-') =>
        {
            Clause::Orders(ranges(tok, expr)?)
        }
        _ => return Err(bad(expr, "unknown clause")),
    })
}

/// 解析表达式。
///
/// # Errors
///
/// 语法错误返回 `ARG_BAD_SELECTION`。
fn parse(expr: &str) -> Result<Vec<(bool, Clause)>, CoreError> {
    let toks = tokens(expr)?;
    if toks.is_empty() {
        return Err(bad(expr, "empty expression"));
    }
    toks.iter()
        .map(|t| match t.strip_prefix('!') {
            Some(rest) => parse_clause(rest, expr).map(|c| (false, c)),
            None => parse_clause(t, expr).map(|c| (true, c)),
        })
        .collect()
}

/// 一个条目及其上下文。
struct Row<'a> {
    node: &'a NodeView,
    source_index: usize,
    /// 所在章节：(章节在来源内的序号, 标题)
    section: Option<(usize, String)>,
    is_target: bool,
}

fn matches(c: &Clause, r: &Row<'_>) -> bool {
    let Some(it) = &r.node.item else { return false };
    match c {
        Clause::All | Clause::Loaded | Clause::NotInLibrary => true,
        Clause::Target => r.is_target,
        Clause::Main => {
            it.item.content != ContentKind::Pgc
                || r.section.as_ref().is_some_and(|(_, t)| t == MAIN_SECTION)
        }
        Clause::Available => it.access == ItemAccess::Allowed,
        Clause::Orders(rs) => in_ranges(it.item.order, rs),
        Clause::Pages(rs) => in_ranges(u64::from(it.page), rs),
        Clause::Section(SectionRef::Index(n)) => r.section.as_ref().is_some_and(|(i, _)| i == n),
        Clause::Section(SectionRef::Title(t)) => r.section.as_ref().is_some_and(|(_, s)| s == t),
        Clause::Source(n) => r.source_index + 1 == *n,
    }
}

impl App {
    /// `selection.prepare`：为建任务准备选择（W21-c：编排在调用方，这里把 CLI 与 GUI 共用的那一段做成用例）——
    /// 求值选择表达式；表达式要求"全部"而来源还有未加载的页时，逐个来源加载剩余页（至多 `load_cap` 页）；
    /// 选中的条目还没有展开时二次解析；然后再求值一次。返回的 `node_ids` 都已展开，可以直接交给 `task.create`；
    /// 加载或展开失败的仍列在 `needs_loading` / `unresolved` 中。
    ///
    /// # Errors
    ///
    /// 见 [`App::resolve_selection`]。
    pub async fn prepare_selection(
        &self,
        session: SessionId,
        expr: &str,
        load_cap: u32,
    ) -> Result<SelectionResult, CoreError> {
        let mut r = self.resolve_selection(session, expr).await?;
        if !r.needs_loading.is_empty() {
            for src in r.needs_loading.clone() {
                if let Ok(op) = self.load_all(session, src, load_cap).await {
                    self.wait_operation(op).await;
                }
            }
            r = self.resolve_selection(session, expr).await?;
        }
        if !r.unresolved.is_empty() {
            if let Ok(op) = self.resolve_nodes(session, r.unresolved.clone()).await {
                self.wait_operation(op).await;
            }
            r = self.resolve_selection(session, expr).await?;
        }
        // 仍未展开的不交给 task.create（它只接受已展开的节点）
        let pending: HashSet<NodeId> = r.unresolved.iter().copied().collect();
        r.node_ids.retain(|n| !pending.contains(n));
        Ok(r)
    }

    /// 把点选的节点换成可以建任务的条目：已展开的条目原样保留；展开成多P的稿件（以及其他分组）换成其中的全部条目；
    /// 还没有展开的列在 `unresolved` 中，由调用方先 [`App::resolve_nodes`] 再调用一次。不发请求，结果去重、保持顺序。
    ///
    /// # Errors
    ///
    /// 会话或节点不存在（`ARG_INVALID`）。
    pub async fn expand_nodes(
        &self,
        session: SessionId,
        node_ids: &[NodeId],
    ) -> Result<SelectionResult, CoreError> {
        let nodes = self
            .session_snapshot(session, bili23_domain::Projection::Tree, None)
            .await?
            .nodes;
        let index: HashMap<NodeId, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.node_id, i))
            .collect();
        let mut out = SelectionResult::default();
        let mut seen = HashSet::new();
        for id in node_ids {
            let at = *index.get(id).ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "node not found")
                    .with("node_id", id.to_string())
            })?;
            // 快照按深度优先排列：分组之后、深度更大的一段就是它的全部后代
            let depth = nodes[at].depth;
            let below = nodes[at + 1..].iter().take_while(|n| n.depth > depth);
            for n in std::iter::once(&nodes[at]).chain(below) {
                let Some(it) = &n.item else { continue };
                if !seen.insert(n.node_id) {
                    continue;
                }
                if it.item.unresolved {
                    out.unresolved.push(n.node_id);
                } else {
                    out.node_ids.push(n.node_id);
                }
            }
        }
        Ok(out)
    }

    /// 把选择表达式展开为条目节点（`selection.resolve`）。
    ///
    /// # Errors
    ///
    /// 会话不存在（`ARG_INVALID`）；表达式语法错误（`ARG_BAD_SELECTION`）。
    #[allow(clippy::too_many_lines)] // 一次遍历算出章节、父子关系与各子句，拆开要重复构造这些表
    pub async fn resolve_selection(
        &self,
        session: SessionId,
        expr: &str,
    ) -> Result<SelectionResult, CoreError> {
        let clauses = parse(expr)?;
        let viewer = if clauses.iter().any(|(_, c)| *c == Clause::Available) {
            self.known_viewer().await
        } else {
            self.viewer()
        };
        let (all_nodes, targets, pending_sources) = self.with_sources(session, |sources| {
            let mut nodes = Vec::new();
            let mut targets: HashSet<NodeId> = HashSet::new();
            let mut pending = Vec::new();
            for (idx, e) in sources.iter().enumerate() {
                let ns = build_nodes(session, e, &HashSet::new(), viewer);
                if let TargetState::Located { node_ids } = locate(e, &ns) {
                    targets.extend(node_ids);
                }
                if !e.exhausted() {
                    pending.push(e.id);
                }
                nodes.extend(ns.into_iter().map(|n| (idx, n)));
            }
            (nodes, targets, pending)
        })?;
        // 章节：按深度优先顺序给每个来源内的章节编号
        let mut section_of: std::collections::HashMap<NodeId, (usize, String)> =
            std::collections::HashMap::new();
        let mut counters: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        for (idx, n) in &all_nodes {
            if n.kind == NodeKind::Section {
                let c = counters.entry(*idx).or_insert(0);
                *c += 1;
                section_of.insert(n.node_id, (*c, n.title.clone()));
            }
        }
        let parent: std::collections::HashMap<NodeId, Option<NodeId>> = all_nodes
            .iter()
            .map(|(_, n)| (n.node_id, n.parent_id))
            .collect();
        let section_for = |mut id: NodeId| -> Option<(usize, String)> {
            while let Some(Some(p)) = parent.get(&id) {
                if let Some(s) = section_of.get(p) {
                    return Some(s.clone());
                }
                id = *p;
            }
            None
        };
        let rows: Vec<Row<'_>> = all_nodes
            .iter()
            .filter(|(_, n)| n.item.is_some())
            .map(|(idx, n)| Row {
                node: n,
                source_index: *idx,
                section: section_for(n.node_id),
                is_target: targets.contains(&n.node_id),
            })
            .collect();
        let positives: Vec<&Clause> = clauses.iter().filter(|(p, _)| *p).map(|(_, c)| c).collect();
        let negatives: Vec<&Clause> = clauses
            .iter()
            .filter(|(p, _)| !*p)
            .map(|(_, c)| c)
            .collect();
        let mut chosen: Vec<&Row<'_>> = rows
            .iter()
            .filter(|r| positives.iter().all(|c| matches(c, r)))
            // `!not-in-library` 不在这里处理（它的 `matches` 恒为真），见下方的媒体库过滤
            .filter(|r| {
                !negatives
                    .iter()
                    .any(|c| !matches!(c, Clause::NotInLibrary) && matches(c, r))
            })
            .collect();
        // `not-in-library`：去掉媒体库中已经完整的条目（`!not-in-library` 只保留它们）。查不了库时不过滤，并在结果中标记
        let lib_pos = positives.iter().any(|c| matches!(c, Clause::NotInLibrary));
        let lib_neg = negatives.iter().any(|c| matches!(c, Clause::NotInLibrary));
        let mut library_unavailable = false;
        if lib_pos || lib_neg {
            let key_of = |r: &Row<'_>| {
                r.node
                    .item
                    .as_ref()
                    .and_then(|i| i.source_key.as_ref())
                    .map(ToString::to_string)
            };
            let keys: Vec<String> = chosen.iter().filter_map(|r| key_of(r)).collect();
            // 还没有展开的稿件要用分P总数判断是否都已下载
            let pages: HashMap<String, u32> = chosen
                .iter()
                .filter_map(|r| Some((key_of(r)?, r.node.item.as_ref()?.item.page_count)))
                .collect();
            match self.inner.library.lookup(keys).await {
                Ok(entries) => {
                    let complete: HashSet<String> = entries
                        .into_iter()
                        .filter(|e| {
                            let n = pages.get(&e.source_key).copied().unwrap_or(0);
                            crate::item_states::library_state(e, n)
                                .is_some_and(|s| s.status == bili23_domain::ItemStatus::Complete)
                        })
                        .map(|e| e.source_key)
                        .collect();
                    chosen.retain(|r| {
                        let in_lib = key_of(r).is_some_and(|k| complete.contains(&k));
                        if lib_pos { !in_lib } else { in_lib }
                    });
                }
                Err(_) => library_unavailable = true,
            }
        }
        let wants_all = positives.iter().any(|c| matches!(c, Clause::All));
        let source_filter: Vec<usize> = positives
            .iter()
            .filter_map(|c| {
                if let Clause::Source(n) = c {
                    Some(*n)
                } else {
                    None
                }
            })
            .collect();
        let needs_loading = if wants_all {
            let ids = self.source_ids(session).await?;
            pending_sources
                .into_iter()
                .filter(|id| {
                    source_filter.is_empty()
                        || ids
                            .iter()
                            .position(|x| x == id)
                            .is_some_and(|i| source_filter.contains(&(i + 1)))
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(SelectionResult {
            node_ids: chosen.iter().map(|r| r.node.node_id).collect(),
            unresolved: chosen
                .iter()
                .filter(|r| r.node.item.as_ref().is_some_and(|i| i.item.unresolved))
                .map(|r| r.node.node_id)
                .collect(),
            needs_loading,
            library_unavailable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar() {
        let p = parse(r#"main section:"花 絮" !3 1,3-5,8- page:2 source:1 available not-in-library all loaded target section:2 section:PV"#).unwrap();
        assert_eq!(p.len(), 13);
        assert_eq!(p[1].1, Clause::Section(SectionRef::Title("花 絮".into())));
        assert_eq!(p[2], (false, Clause::Orders(vec![(3, Some(3))])));
        assert_eq!(
            p[3].1,
            Clause::Orders(vec![(1, Some(1)), (3, Some(5)), (8, None)])
        );
        assert_eq!(p[11].1, Clause::Section(SectionRef::Index(2)));
        assert_eq!(p[12].1, Clause::Section(SectionRef::Title("PV".into())));
        for bad_expr in [
            "", "  ", "5-3", "x", "section:", "source:x", "page:a", "\"open", "1,,2",
        ] {
            assert!(parse(bad_expr).is_err(), "{bad_expr:?}");
        }
        assert!(in_ranges(9, &[(8, None)]) && !in_ranges(2, &[(3, Some(5))]));
    }
}
