//! `parse`：解析链接并列出条目（Plan 9.3）。

use bili23_app::{App, Filter};
use bili23_domain::{
    Availability, CoreError, ExpandPolicy, Lang, NodeId, NodeKind, NodeView, Projection, SessionId,
    SourceState, SourceSummary, StreamOptions,
};
use serde::Serialize;

use crate::cli::ParseArgs;
use crate::ctx::Ctx;
use crate::{exit, show, t};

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

fn availability_note(l: Lang, a: Availability) -> &'static str {
    match a {
        Availability::Available => "",
        Availability::Expired => t!(l, "（已失效）"),
        Availability::NeedsLogin => t!(l, "（需要登录）"),
        Availability::PaidOnly => t!(l, "（付费）"),
        Availability::VipOnly => t!(l, "（大会员）"),
        Availability::ChargeOnly => t!(l, "（充电专属）"),
        Availability::RegionLocked => t!(l, "（地区限制）"),
        Availability::Unknown => t!(l, "（状态未知）"),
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
            ctx.note(&t!(
                ctx.lang,
                "来源解析失败：{0}：{1}",
                f.input,
                crate::msg::message(ctx.lang, e)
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
    // 章节标题（根分组是来源本身，不单独列出）
    let groups: std::collections::HashMap<NodeId, String> = snap
        .nodes
        .iter()
        .filter(|n| n.kind != NodeKind::Item && n.depth > 0)
        .map(|n| (n.node_id, n.title.clone()))
        .collect();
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
    // UP 主：条目自带的（空间、收藏夹等），否则取来源第一个条目的元数据快照（单个稿件）
    let mut uploaders = std::collections::HashMap::new();
    if !ctx.g.machine() {
        for src in &report.sources {
            let mine = report.items.iter().filter(|n| n.source_id == src.source_id);
            let own = mine
                .clone()
                .filter_map(|n| n.item.as_ref()?.item.uploader.as_ref())
                .map(|u| u.name.clone())
                .find(|n| !n.is_empty());
            let name = match (own, mine.clone().next()) {
                (Some(n), _) => Some(n),
                (None, Some(first)) => app
                    .node_detail(s, first.node_id)
                    .await
                    .ok()
                    .and_then(|(_, meta)| meta?.get("uploader")?.as_str().map(ToOwned::to_owned))
                    .filter(|n| !n.is_empty()),
                (None, None) => None,
            };
            if let Some(n) = name {
                uploaders.insert(src.source_id, n);
            }
        }
    }
    let pref = app.stream_preference();
    ctx.result(&report, |c| {
        print_human(c, &app, &report, &groups, &uploaders, &pref);
    });
    Ok(exit::OK)
}

/// 人类可读的列表：来源一行（标题、类别、UP 主、条目数），条目按章节分组，每条一行
/// （来源内的序号——与 `--select` 的序号一致、标题、时长、日期、可用性或角标、来源键）；`--streams` 时每个条目下列出可选流。
fn print_human(
    c: &Ctx,
    app: &App,
    report: &ParseReport,
    groups: &std::collections::HashMap<NodeId, String>,
    uploaders: &std::collections::HashMap<bili23_domain::SourceId, String>,
    pref: &bili23_domain::StreamPreference,
) {
    let l = c.lang;
    let multi = report.sources.len() > 1;
    for (i, src) in report.sources.iter().enumerate() {
        let uploader = uploaders.get(&src.source_id);
        c.out(&format!(
            "{}{}  [{}]{}  {}{}",
            if multi {
                format!("{} ", t!(l, "[来源 {0}]", i + 1))
            } else {
                String::new()
            },
            if src.title.is_empty() {
                &src.input
            } else {
                &src.title
            },
            show::category(l, &src.category),
            uploader
                .map(|u| format!("  {}", t!(l, "UP 主：{0}", u)))
                .unwrap_or_default(),
            t!(l, "{0} 个条目", src.item_count),
            if src.exhausted {
                String::new()
            } else {
                t!(
                    l,
                    "（已加载 {0} 页，还有更多：--load-all）",
                    src.loaded_pages.len()
                )
            }
        ));
        print_items(c, app, report, src.source_id, groups, pref);
    }
}

/// 一个来源的条目。
fn print_items(
    c: &Ctx,
    app: &App,
    report: &ParseReport,
    source: bili23_domain::SourceId,
    groups: &std::collections::HashMap<NodeId, String>,
    pref: &bili23_domain::StreamPreference,
) {
    let streams: std::collections::HashMap<NodeId, &StreamOptions> = report
        .streams
        .iter()
        .flatten()
        .map(|o| (o.node_id, o))
        .collect();
    let mut last_group = None;
    for n in report.items.iter().filter(|n| n.source_id == source) {
        let Some(it) = n.item.as_ref() else { continue };
        if let Some(g) = n.parent_id.and_then(|p| groups.get(&p))
            && last_group != n.parent_id
        {
            c.out(&format!("  {}", t!(c.lang, "【{0}】", g)));
        }
        last_group = n.parent_id;
        let mut cols = vec![format!("{:>4}. {}", it.item.order, n.title)];
        let d = show::duration(it.item.duration);
        if !d.is_empty() {
            cols.push(d);
        }
        if let Some(date) = app.display_date(it.item.pubtime) {
            cols.push(date);
        }
        let note = availability_note(c.lang, it.availability);
        if !note.is_empty() {
            cols.push(note.to_owned());
        } else if !it.item.badge.is_empty() {
            cols.push(t!(c.lang, "（{0}）", it.item.badge));
        }
        if let Some(k) = &it.source_key {
            cols.push(k.to_string());
        }
        c.out(&cols.join("  "));
        if let Some(o) = streams.get(&n.node_id) {
            for line in show::stream_table(c.lang, o, pref) {
                c.out(&line);
            }
        }
    }
}
