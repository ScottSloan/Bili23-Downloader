//! `parse`：解析链接并列出条目（Plan 9.3）。

use bili23_app::{App, Filter};
use bili23_domain::{
    Availability, CoreError, ExpandPolicy, NodeId, NodeKind, NodeView, Projection, SessionId,
    SourceState, SourceSummary, StreamOptions,
};
use serde::Serialize;

use crate::cli::ParseArgs;
use crate::ctx::Ctx;
use crate::exit;

/// `parse` 的结果（CLI 契约）。
#[derive(Debug, Serialize)]
pub struct ParseReport {
    /// 会话
    pub session_id: SessionId,
    /// 各来源
    pub sources: Vec<SourceSummary>,
    /// 条目（平铺；给了 `--select` 时只有被选中的）
    pub items: Vec<NodeView>,
    /// 给了 `--streams` 时：前几个条目可选的清晰度、编码与音质
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streams: Option<Vec<StreamOptions>>,
}

fn availability_note(a: Availability) -> &'static str {
    match a {
        Availability::Available => "",
        Availability::Expired => "（已失效）",
        Availability::NeedsLogin => "（需要登录）",
        Availability::PaidOnly => "（付费）",
        Availability::VipOnly => "（大会员）",
        Availability::ChargeOnly => "（充电专属）",
        Availability::RegionLocked => "（地区限制）",
        Availability::Unknown => "（状态未知）",
    }
}

/// 打开会话、加入来源并等待解析完成；`load_all` 时加载列表类来源的剩余页。来源全部失败时返回第一个错误。
pub(crate) async fn open_and_parse(
    ctx: &Ctx,
    app: &App,
    urls: Vec<String>,
    load_all: Option<u32>,
) -> Result<SessionId, CoreError> {
    if urls.is_empty() {
        return Err(super::usage("no url given").with("reason", "no_url"));
    }
    let mut sub = app.subscribe(Filter::default(), None);
    let _ = app.bootstrap().await;
    let s = app.open_session(None, ExpandPolicy::Natural).await;
    let (op, _) = app.add_sources(s, urls).await?;
    app.wait_operation(op).await;
    if let Some(cap) = load_all {
        let snap = app
            .session_snapshot(s, Projection::Items, Some(0..0))
            .await?;
        for src in snap.sources.iter().filter(|x| !x.exhausted) {
            if let Ok(op) = app.load_all(s, src.source_id, cap).await {
                app.wait_operation(op).await;
            }
        }
    }
    for e in sub.drain() {
        ctx.event(&e);
    }
    let snap = app
        .session_snapshot(s, Projection::Items, Some(0..0))
        .await?;
    let failed: Vec<&SourceSummary> = snap
        .sources
        .iter()
        .filter(|x| x.state == SourceState::Failed || x.state == SourceState::Paused)
        .collect();
    if !failed.is_empty()
        && failed.len() == snap.sources.len()
        && let Some(e) = failed.iter().find_map(|x| x.error.clone())
    {
        return Err(e);
    }
    for f in failed {
        if let Some(e) = &f.error {
            ctx.note(&format!(
                "来源解析失败：{}：{}",
                f.input,
                crate::msg::message(e)
            ));
        }
    }
    Ok(s)
}

pub async fn run(ctx: &mut Ctx, a: ParseArgs) -> Result<u8, CoreError> {
    let app = ctx.app()?;
    let urls = ctx.urls(&a.urls);
    let s = open_and_parse(ctx, &app, urls, a.load_all).await?;
    let snap = app.session_snapshot(s, Projection::Items, None).await?;
    let mut items: Vec<NodeView> = snap
        .nodes
        .into_iter()
        .filter(|n| n.kind == NodeKind::Item)
        .collect();
    if let Some(expr) = &a.select {
        let sel = app.resolve_selection(s, expr).await?;
        let keep: std::collections::HashSet<NodeId> = sel.node_ids.into_iter().collect();
        items.retain(|n| keep.contains(&n.node_id));
    }
    let streams = if a.streams && !items.is_empty() {
        let ids: Vec<NodeId> = items.iter().take(4).map(|n| n.node_id).collect();
        Some(app.stream_options(s, ids, false).await?)
    } else {
        None
    };
    let report = ParseReport {
        session_id: s,
        sources: snap.sources,
        items,
        streams,
    };
    ctx.result(&report, |c| {
        for src in &report.sources {
            c.out(&format!(
                "{}  [{}] {} 个条目{}",
                if src.title.is_empty() {
                    &src.input
                } else {
                    &src.title
                },
                src.category,
                src.item_count,
                if src.exhausted {
                    String::new()
                } else {
                    format!(
                        "（已加载 {} 页，还有更多：--load-all）",
                        src.loaded_pages.len()
                    )
                }
            ));
        }
        for (i, n) in report.items.iter().enumerate() {
            let (key, avail) = n.item.as_ref().map_or((String::new(), ""), |it| {
                (
                    it.source_key
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                    availability_note(it.availability),
                )
            });
            c.out(&format!("{:>4}. {}{}  {}", i + 1, n.title, avail, key));
        }
        if let Some(st) = &report.streams {
            for o in st {
                c.out(&serde_json::to_string(o).unwrap_or_default().clone());
            }
        }
    });
    Ok(exit::OK)
}
