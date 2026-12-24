//! 在前台跟踪一批任务直到结束（P4 清单 Q2、Q3、Q5 ⑥）：`download`、`task run / resume / retry` 共用。
//!
//! - 状态以事件为准（订阅在建任务之前开始，不会漏），结束时再逐个查询一次任务库，拿到最终路径与附带信息；
//! - "结束"指本批任务都到了终态（完成、完成有警告、失败且不再自动重试、取消、跳过、暂停），或只剩等待决定的任务；
//! - 交互终端中，只剩等待决定的任务时按查重情形分组询问一次（草案 03 §6.2"可以批量处理"）；
//! - 风控暂停（412）期间调度器不派发新的取流：本批中没有运行中的任务时就结束，剩下的保持排队（退出码 5）。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use bili23_app::{App, Subscription};
use bili23_domain::{
    ConflictDecision, CoreError, DedupAction, DedupCase, EventKind, Lang, TaskId, TaskListQuery,
    TaskRejection, TaskState, TaskTransition,
};
use indicatif::{ProgressBar, ProgressStyle};
use serde::Serialize;
use serde_json::Value;

use crate::ctx::Ctx;
use crate::exit::BatchOutcome;
use crate::{msg, show, t};

/// 一个任务的结果（`--json` 输出的一部分，CLI 契约）。
#[derive(Debug, Clone, Serialize)]
pub struct TaskOutcome {
    /// 任务
    pub id: TaskId,
    /// 标题
    pub title: String,
    /// 来源键
    pub source_key: String,
    /// 最终状态
    pub state: TaskState,
    /// 最终路径（不含扩展名的基名）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_path: Option<String>,
    /// 失败的错误、警告、跳过的原因或待回答的问题
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
    /// 因库中已有而跳过时，已有的主文件（查重不分输出目录，告诉用户它在哪里）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub existing: Option<String>,
}

/// 一批任务的结果（CLI 契约）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchReport {
    /// 各任务
    pub tasks: Vec<TaskOutcome>,
    /// 各状态的任务数
    pub counts: BTreeMap<TaskState, usize>,
    /// 因风控暂停而停止（剩下的任务保持排队，之后用 `bili23 task run` 继续）
    pub risk_paused: bool,
    /// 没有接受的任务与原因（`task resume / retry / keep-streams`），不在 `tasks` 中
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rejected: Vec<TaskRejection>,
    /// 过程中已经逐条提示过的任务（汇总时不再重复）
    #[serde(skip)]
    pub shown: HashSet<TaskId>,
}

impl BatchReport {
    /// 汇总，用来算退出码。
    pub fn outcome(&self) -> BatchOutcome {
        let mut o = BatchOutcome {
            total: self.tasks.len() + self.rejected.len(),
            failed: self.rejected.len(),
            ..BatchOutcome::default()
        };
        let mut codes: std::collections::BTreeSet<u8> =
            self.rejected.iter().map(|_| crate::exit::ERROR).collect();
        for t in &self.tasks {
            match t.state {
                TaskState::Failed => {
                    o.failed += 1;
                    codes.insert(
                        failure(t.detail.as_ref())
                            .map_or(crate::exit::ERROR, |e| e.code.exit_code()),
                    );
                }
                TaskState::Skipped
                    if t.detail
                        .as_ref()
                        .and_then(|d| d.get("kind"))
                        .and_then(Value::as_str)
                        == Some("exists") =>
                {
                    o.skipped_exists += 1;
                }
                TaskState::Queued if self.risk_paused => o.held_by_risk += 1,
                _ => {}
            }
        }
        if codes.len() == 1 {
            o.all_failed_code = codes.pop_first();
        }
        o
    }
}

/// 失败任务附带的错误（`detail.error`，或者 `detail` 本身就是错误）。
fn failure(detail: Option<&Value>) -> Option<CoreError> {
    detail
        .and_then(|d| d.get("error").or(Some(d)))
        .and_then(|v| serde_json::from_value::<CoreError>(v.clone()).ok())
}

fn running(s: TaskState) -> bool {
    matches!(
        s,
        TaskState::Resolving
            | TaskState::Downloading
            | TaskState::PostProcessing
            | TaskState::Registering
    )
}

/// 是否停在这里不会再动（自动重试排队中的失败不算）。
fn settled(s: TaskState, detail: Option<&Value>) -> bool {
    match s {
        TaskState::Completed
        | TaskState::CompletedWithWarnings
        | TaskState::Cancelled
        | TaskState::Skipped
        | TaskState::Paused => true,
        TaskState::Failed => detail.and_then(|d| d.get("auto_retry_in_secs")).is_none(),
        _ => false,
    }
}

fn state_name(l: Lang, s: TaskState) -> &'static str {
    match s {
        TaskState::Queued => t!(l, "排队"),
        TaskState::Resolving => t!(l, "取流"),
        TaskState::AwaitingDecision => t!(l, "等待决定"),
        TaskState::Downloading => t!(l, "下载中"),
        TaskState::PostProcessing => t!(l, "合并中"),
        TaskState::Registering => t!(l, "入库中"),
        TaskState::Completed => t!(l, "完成"),
        TaskState::CompletedWithWarnings => t!(l, "完成（有警告）"),
        TaskState::Paused => t!(l, "已暂停"),
        TaskState::Failed => t!(l, "失败"),
        TaskState::Cancelled => t!(l, "已取消"),
        TaskState::Skipped => t!(l, "已跳过"),
    }
}

fn action_name(l: Lang, a: DedupAction) -> &'static str {
    match a {
        DedupAction::Skip => t!(l, "跳过"),
        DedupAction::DownloadAnyway => t!(l, "仍然下载（另存一份）"),
        DedupAction::NewVariant => t!(l, "下载为新版本"),
        DedupAction::Replace => t!(l, "替换（新版本完成后旧版本移入回收站）"),
        DedupAction::Overwrite => t!(l, "覆盖（旧文件移入回收站）"),
        DedupAction::FindFirst => t!(l, "先查找移动过的文件"),
        DedupAction::Proceed => t!(l, "直接下载"),
        DedupAction::Ask => t!(l, "询问"),
    }
}

fn case_name(l: Lang, c: DedupCase) -> &'static str {
    match c {
        DedupCase::SameVariantPresent => t!(l, "库中已有相同的版本"),
        DedupCase::OtherVariant => t!(l, "库中已有其他版本（画质、编码等不同）"),
        DedupCase::Missing => t!(l, "以前下载过，但文件已不在"),
        DedupCase::Unreachable => t!(l, "已有的文件在无法访问的位置"),
        DedupCase::NotInLibrary => t!(l, "库中没有"),
    }
}

/// 一条警告：附加内容没有取到，或者覆盖 / 替换时旧文件没有移入回收站（`context.dedup`，旧文件保留）。
fn warning_text(l: Lang, w: &Value) -> String {
    match serde_json::from_value::<CoreError>(w.clone()) {
        Ok(e) if e.context.contains_key("dedup") => {
            t!(l, "旧文件未移入回收站：{0}", msg::message(l, &e))
        }
        Ok(e) => msg::message(l, &e),
        Err(_) => w.to_string(),
    }
}

/// 一行结果的说明。
fn describe(l: Lang, t: &TaskOutcome) -> String {
    let mut line = format!("{}  {}", state_name(l, t.state), t.title);
    let detail = t.detail.as_ref();
    match t.state {
        TaskState::Failed => {
            if let Some(e) = failure(detail) {
                line = t!(l, "{0}：{1}", line, msg::message(l, &e));
            }
            line.push_str(&format!("\n    {}", t!(l, "任务 {0}", t.id)));
        }
        TaskState::Skipped => {
            if let Some(c) = detail
                .and_then(|d| d.get("case"))
                .and_then(Value::as_str)
                .and_then(DedupCase::from_code)
            {
                line = t!(l, "{0}：{1}", line, case_name(l, c));
            }
            if let Some(p) = &t.existing {
                line.push_str(&format!("\n    {}", t!(l, "已有：{0}", p)));
            }
        }
        TaskState::CompletedWithWarnings => {
            let warnings = detail
                .and_then(|d| d.get("warnings"))
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let texts: Vec<String> = warnings.iter().map(|w| warning_text(l, w)).collect();
            line = t!(
                l,
                "{0}：{1} 个警告：{2}",
                line,
                warnings.len(),
                texts.join(t!(l, "；"))
            );
        }
        _ => {}
    }
    if let Some(p) = &t.final_path
        && matches!(
            t.state,
            TaskState::Completed | TaskState::CompletedWithWarnings
        )
    {
        let sel = selected_of(detail);
        let path = match sel.as_ref().and_then(|s| s.container.as_deref()) {
            Some(ext) => format!("{p}.{ext}"),
            None => p.clone(),
        };
        if let Some(s) = &sel {
            line.push_str(&format!("  {}", show::profile(l, s)));
        }
        if let Ok(m) = std::fs::metadata(&path) {
            line.push_str(&format!("  {}", show::bytes(m.len())));
        }
        line.push_str(&format!("\n    {path}"));
        for n in detail
            .and_then(|d| d.get("notes"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            line.push_str(&format!("\n    {}", t!(l, "注意：{0}", note_text(l, n))));
        }
    }
    line
}

/// 完成时的附带说明（`detail.notes`）。
fn note_text(l: Lang, code: &str) -> &str {
    match code {
        "no_matching_subtitles" => t!(l, "这个条目没有所选语言的字幕，没有写出字幕文件"),
        "no_subtitles" => t!(l, "这个条目没有字幕，没有写出字幕文件"),
        "no_chapters" => t!(l, "这个条目没有章节，没有嵌入章节"),
        other => other,
    }
}

/// 取流之后各状态附带的 `selected`（实际选中的流）。
fn selected_of(detail: Option<&Value>) -> Option<bili23_domain::SelectedStreams> {
    detail
        .and_then(|d| d.get("selected"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
}

/// 本批任务的当前状态。
struct Tracker {
    states: HashMap<TaskId, (TaskState, Option<Value>)>,
    bytes: HashMap<TaskId, (u64, u64)>,
    /// 已经提示过"开始"的任务（重试时不重复提示）
    started: HashSet<TaskId>,
    /// 最近进入运行状态的任务（进度条上显示它的标题）
    current: Option<TaskId>,
    /// 过程中已经逐条提示过的任务
    shown: HashSet<TaskId>,
}

impl Tracker {
    fn apply(&mut self, t: &TaskTransition) {
        if let Some(s) = self.states.get_mut(&t.id) {
            *s = (t.to, t.detail.clone());
        }
    }

    fn all_settled(&self) -> bool {
        self.states
            .values()
            .all(|(s, d)| settled(*s, d.as_ref()) || *s == TaskState::AwaitingDecision)
    }

    fn awaiting(&self) -> Vec<(TaskId, Option<Value>)> {
        self.states
            .iter()
            .filter(|(_, (s, _))| *s == TaskState::AwaitingDecision)
            .map(|(id, (_, d))| (*id, d.clone()))
            .collect()
    }

    fn any_running(&self) -> bool {
        self.states.values().any(|(s, _)| running(*s))
    }
}

/// 交互终端中按查重情形分组询问（草案 03 §6.2）；返回是否回答了任何问题。
async fn ask_conflicts(
    ctx: &Ctx,
    app: &App,
    awaiting: Vec<(TaskId, Option<Value>)>,
    titles: &HashMap<TaskId, String>,
) -> Result<bool, CoreError> {
    let l = ctx.lang;
    let mut groups: BTreeMap<DedupCase, Vec<TaskId>> = BTreeMap::new();
    for (id, d) in awaiting {
        let case = d
            .as_ref()
            .and_then(|d| d.get("case"))
            .and_then(Value::as_str)
            .and_then(DedupCase::from_code)
            .unwrap_or(DedupCase::SameVariantPresent);
        groups.entry(case).or_default().push(id);
    }
    let mut decisions = Vec::new();
    for (case, ids) in groups {
        let choices: Vec<DedupAction> = case
            .allowed_actions()
            .iter()
            .copied()
            .filter(|a| {
                !matches!(
                    a,
                    DedupAction::Ask | DedupAction::FindFirst | DedupAction::Proceed
                )
            })
            .collect();
        ctx.note(&format!(
            "\n{}",
            t!(l, "{0}：{1} 个条目", case_name(l, case), ids.len())
        ));
        for id in ids.iter().take(10) {
            ctx.note(&format!(
                "  - {}",
                titles.get(id).map_or("", String::as_str)
            ));
        }
        if ids.len() > 10 {
            ctx.note(&format!("  {}", t!(l, "……另有 {0} 个", ids.len() - 10)));
        }
        for (i, a) in choices.iter().enumerate() {
            ctx.note(&format!("  {}) {}", i + 1, action_name(l, *a)));
        }
        let choice = loop {
            let Some(ans) = ctx.ask(&t!(l, "选择 [1-{0}，回车=跳过]：", choices.len()))
            else {
                break DedupAction::Skip;
            };
            if ans.is_empty() {
                break DedupAction::Skip;
            }
            match ans
                .parse::<usize>()
                .ok()
                .and_then(|n| choices.get(n.wrapping_sub(1)))
            {
                Some(a) => break *a,
                None => ctx.note(t!(l, "无效序号")),
            }
        };
        decisions.extend(ids.into_iter().map(|id| ConflictDecision { id, choice }));
    }
    if decisions.is_empty() {
        return Ok(false);
    }
    app.task_resolve_conflicts(decisions).await?;
    Ok(true)
}

/// 处理一个事件：更新本批任务的状态与进度，提示没有成功结束的任务与 sticky 通知。
fn on_event(
    ctx: &Ctx,
    e: &bili23_app::Event,
    tracker: &mut Tracker,
    wanted: &HashSet<TaskId>,
    titles: &HashMap<TaskId, String>,
    bar: Option<&ProgressBar>,
) {
    let l = ctx.lang;
    ctx.event(e);
    match e.kind {
        EventKind::TasksCreated | EventKind::TaskStateChanged => {
            let items: Vec<TaskTransition> =
                serde_json::from_value(e.payload["items"].clone()).unwrap_or_default();
            for t in items.iter().filter(|t| wanted.contains(&t.id)) {
                tracker.apply(t);
                if running(t.to) {
                    tracker.current = Some(t.id);
                }
                if t.to == TaskState::Downloading
                    && !ctx.g.machine()
                    && tracker.started.insert(t.id)
                    && let Some(s) = selected_of(t.detail.as_ref())
                {
                    let mut lines = vec![format!(
                        "{}  {}  {}",
                        t!(l, "开始"),
                        titles.get(&t.id).map_or("", String::as_str),
                        show::selected(l, &s)
                    )];
                    lines.extend(
                        show::selected_warnings(l, &s)
                            .into_iter()
                            .map(|w| format!("    {w}")),
                    );
                    for line in lines {
                        match bar {
                            Some(b) => b.println(line),
                            None => ctx.note(&line),
                        }
                    }
                }
                // 过程中只提示没有成功的（成功的连同最终路径在结果中列出，避免重复）
                let success = matches!(
                    t.to,
                    TaskState::Completed | TaskState::CompletedWithWarnings
                );
                // 跳过的不在这里提示：汇总时连同已有文件的位置列一次（复测反馈：同一行打印了两次）
                if settled(t.to, t.detail.as_ref())
                    && !success
                    && t.to != TaskState::Skipped
                    && !ctx.g.machine()
                {
                    tracker.shown.insert(t.id);
                    let outcome = TaskOutcome {
                        id: t.id,
                        title: titles.get(&t.id).cloned().unwrap_or_default(),
                        source_key: String::new(),
                        state: t.to,
                        final_path: None,
                        detail: t.detail.clone(),
                        existing: None,
                    };
                    let line = describe(l, &outcome);
                    match bar {
                        Some(b) => b.println(line),
                        None => ctx.note(&line),
                    }
                }
            }
        }
        EventKind::TaskProgress => {
            for p in e.payload["items"].as_array().into_iter().flatten() {
                if let Ok(p) = serde_json::from_value::<bili23_domain::TaskProgress>(p.clone())
                    && wanted.contains(&p.id)
                {
                    tracker.bytes.insert(p.id, (p.done, p.total));
                }
            }
        }
        EventKind::Notice => {
            if let Some(code) = e.payload["code"].as_str()
                && let Some(code) = bili23_domain::ErrorCode::from_code(code)
            {
                let err = CoreError::new(code, String::new());
                tracing::info!(%code, "notice");
                if e.payload["sticky"] == Value::Bool(true) {
                    ctx.note(&t!(l, "提示：{0}", msg::message(l, &err)));
                }
            }
        }
        _ => {}
    }
    if let Some(b) = bar {
        refresh_bar(l, b, tracker, titles);
    }
}

/// 进度条：百分比、速度与剩余时间只按运行中的任务计算（一个一个下载时就是当前任务的进度），
/// 后面写"已结束数/总数"、阶段与当前任务的标题。
fn refresh_bar(l: Lang, b: &ProgressBar, tracker: &Tracker, titles: &HashMap<TaskId, String>) {
    let (done, total) = tracker
        .states
        .iter()
        .filter(|(_, (s, _))| running(*s))
        .filter_map(|(id, _)| tracker.bytes.get(id))
        .fold((0, 0), |(d, t), (a, b)| (d + a, t + b));
    b.set_length(total.max(done));
    b.set_position(done);
    let finished = tracker
        .states
        .values()
        .filter(|(s, d)| settled(*s, d.as_ref()))
        .count();
    let current = tracker
        .current
        .and_then(|id| Some((tracker.states.get(&id)?.0, titles.get(&id)?)))
        .filter(|(s, _)| running(*s))
        .map(|(s, title)| format!("  {} {title}", state_name(l, s)))
        .unwrap_or_default();
    b.set_message(format!("{finished}/{}{current}", tracker.states.len()));
}

/// 跟踪 `ids` 直到结束；`ids` 为 `None` 时跟踪库中全部未结束的任务（`task run`）。
#[allow(clippy::too_many_lines)] // 一个事件循环：状态、进度、询问、风控暂停
pub(crate) async fn follow(
    ctx: &Ctx,
    app: &App,
    sub: &mut Subscription,
    ids: Option<Vec<TaskId>>,
) -> Result<BatchReport, CoreError> {
    // 刚才的重试、继续可能还没有写进任务库：不等它写完，读到的还是"失败"，会以为已经结束
    app.task_sync().await?;
    let ids = if let Some(ids) = ids {
        ids
    } else {
        let mut out = Vec::new();
        let mut q = TaskListQuery {
            states: vec![
                TaskState::Queued,
                TaskState::Resolving,
                TaskState::Downloading,
                TaskState::PostProcessing,
                TaskState::Registering,
                TaskState::AwaitingDecision,
            ],
            limit: 1000,
            ..TaskListQuery::default()
        };
        loop {
            let page = app.task_list(q.clone()).await?;
            out.extend(page.items.iter().map(|t| t.id));
            match page.next {
                Some(n) => q.after = Some(n),
                None => break,
            }
        }
        out
    };
    let mut titles = HashMap::new();
    let mut tracker = Tracker {
        states: HashMap::new(),
        bytes: HashMap::new(),
        started: HashSet::new(),
        current: None,
        shown: HashSet::new(),
    };
    for id in &ids {
        if let Some(t) = app.task_get(*id).await? {
            titles.insert(*id, t.title.clone());
            tracker.states.insert(*id, (t.state, t.outcome.clone()));
            tracker
                .bytes
                .insert(*id, (t.done_bytes, t.total_bytes.unwrap_or(0)));
        }
    }
    let wanted: HashSet<TaskId> = tracker.states.keys().copied().collect();
    let bar = ctx.progress().then(|| {
        let b = ProgressBar::new(0);
        b.set_style(
            ProgressStyle::with_template(
                &[
                    "{spinner} [{bar:24}] {percent:>3}% {bytes}/{total_bytes} {binary_bytes_per_sec} ",
                    t!(ctx.lang, "剩余 {eta}"),
                    "  {wide_msg}",
                ]
                .concat(),
            )
            .unwrap_or_else(|_| ProgressStyle::default_bar())
            .progress_chars("=> "),
        );
        b
    });
    let mut risk_paused = false;
    let mut asked_once = false;
    loop {
        if tracker.all_settled() {
            let awaiting = tracker.awaiting();
            if awaiting.is_empty() || !ctx.interactive() || asked_once {
                break;
            }
            if let Some(b) = &bar {
                b.suspend(|| ());
            }
            asked_once = true;
            if !ask_conflicts(ctx, app, awaiting, &titles).await? {
                break;
            }
        }
        // 风控暂停：调度器不再派发新的取流，本批中没有运行中的任务时结束。
        // 调度器按 tick 攒批发出状态变化，风控标志却在 412 当时同步置上——这时事件里可能还看不到刚开始运行的任务。
        // 所以先让调度器把已经发生的变化发出来（屏障）、读完，再判断一次
        if app.risk_paused() && !tracker.any_running() {
            app.task_sync().await?;
            for e in sub.drain() {
                on_event(ctx, &e, &mut tracker, &wanted, &titles, bar.as_ref());
            }
            if !tracker.any_running() {
                risk_paused = true;
                break;
            }
        }
        let e = match tokio::time::timeout(Duration::from_millis(500), sub.recv()).await {
            Ok(Some(e)) => e,
            Ok(None) => break,
            Err(_) => continue,
        };
        on_event(ctx, &e, &mut tracker, &wanted, &titles, bar.as_ref());
    }
    if let Some(b) = bar {
        b.finish_and_clear();
    }
    let mut tasks = Vec::with_capacity(ids.len());
    let mut counts: BTreeMap<TaskState, usize> = BTreeMap::new();
    for id in ids {
        if let Some(t) = app.task_get(id).await? {
            *counts.entry(t.state).or_default() += 1;
            let existing = if t.state == TaskState::Skipped && !t.source_key.is_empty() {
                existing_main(app, &t.source_key, t.outcome.as_ref()).await
            } else {
                None
            };
            tasks.push(TaskOutcome {
                id,
                title: t.title,
                source_key: t.source_key,
                state: t.state,
                final_path: t.final_path,
                detail: t.outcome,
                existing,
            });
        }
    }
    Ok(BatchReport {
        tasks,
        counts,
        risk_paused,
        rejected: Vec::new(),
        shown: tracker.shown,
    })
}

/// 失败的任务是否因为合并失败、可以不合并直接保留文件（`outcome` 中的错误）。
pub(crate) fn can_keep_streams(outcome: Option<&Value>) -> bool {
    outcome.and_then(|d| d.pointer("/error/context/can_keep_streams")) == Some(&Value::Bool(true))
}

/// 因库中已有而跳过时，库中已有的主文件：跳过原因中实际变体的那一个，找不到时取第一个主文件。
async fn existing_main(app: &App, source_key: &str, detail: Option<&Value>) -> Option<String> {
    if detail.and_then(|d| d.get("kind")).and_then(Value::as_str) != Some("exists") {
        return None;
    }
    let item = app.library_item(source_key).await.ok()?;
    let wanted = detail
        .and_then(|d| d.get("profile"))
        .and_then(|p| serde_json::from_value::<bili23_domain::VariantProfile>(p.clone()).ok());
    let main_of = |v: &bili23_domain::VariantView| {
        v.files
            .iter()
            .find(|f| f.role == bili23_domain::FileRole::Main)
            .map(|f| f.path.clone())
    };
    item.variants
        .iter()
        .filter(|v| wanted.as_ref().is_some_and(|w| *w == v.profile))
        .find_map(main_of)
        .or_else(|| item.variants.iter().find_map(main_of))
}

/// 人类可读的汇总。结果（各任务的结局与计数）都写标准输出，按顺序出现；出路与提示写标准错误。
/// 此前计数写在标准错误，与标准输出的完成行分开缓冲、分开读取时顺序会颠倒（复测反馈）。
pub(crate) fn print_report(ctx: &Ctx, r: &BatchReport) {
    let l = ctx.lang;
    for t in &r.tasks {
        if matches!(
            t.state,
            TaskState::Completed | TaskState::CompletedWithWarnings
        ) {
            ctx.out(&describe(l, t));
        }
    }
    // 没有成功、过程中又没有提示过的（例如在开始跟踪之前就已经失败了）：这里补上原因
    for t in &r.tasks {
        if matches!(t.state, TaskState::Failed | TaskState::Skipped) && !r.shown.contains(&t.id) {
            ctx.out(&describe(l, t));
        }
    }
    let parts: Vec<String> = r
        .counts
        .iter()
        .map(|(s, n)| format!("{} {n}", state_name(l, *s)))
        .collect();
    ctx.out(&t!(
        l,
        "共 {0} 个任务：{1}",
        r.tasks.len(),
        parts.join(t!(l, "，"))
    ));
    let failed: Vec<&TaskOutcome> = r
        .tasks
        .iter()
        .filter(|t| t.state == TaskState::Failed)
        .collect();
    // 失败的原因已经逐条列出；这里给出出路
    if !failed.is_empty() {
        let ids: Vec<String> = failed.iter().map(|t| t.id.to_string()).collect();
        let ids = ids.join(" ");
        ctx.note(&t!(
            l,
            "处理失败的任务：重试 bili23 task retry {0}；放弃 bili23 task remove {0}；改了选项（例如 -o、--quality）时直接重新运行 download，会按新选项重新下载",
            ids
        ));
        let keep: Vec<String> = failed
            .iter()
            .filter(|t| can_keep_streams(t.detail.as_ref()))
            .map(|t| t.id.to_string())
            .collect();
        if !keep.is_empty() {
            ctx.note(&t!(
                l,
                "合并失败的任务可以不合并，直接保留视频和音频：bili23 task keep-streams {0}",
                keep.join(" ")
            ));
        }
    }
    if r.risk_paused {
        ctx.note(t!(l, "风控暂停：其余任务保持排队（稍后 bili23 task run）"));
    }
    if r.counts.contains_key(&TaskState::AwaitingDecision) {
        ctx.note(t!(
            l,
            "有任务等待决定（bili23 task list --state awaiting_decision；bili23 task resolve）"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bili23_domain::ErrorCode;
    use serde_json::json;

    /// 端到端测试依赖本地录制，这里直接核对各种结局的说明（中文与英文）。
    #[test]
    fn outcomes_in_chinese_and_english() {
        let id = "tsk_0190f5a0000070008000000000000001";
        let t = |state, detail, existing: Option<&str>| TaskOutcome {
            id: id.parse().unwrap(),
            title: "标题".into(),
            source_key: String::new(),
            state,
            final_path: None,
            detail: Some(detail),
            existing: existing.map(ToOwned::to_owned),
        };
        let timeout = CoreError::new(ErrorCode::NetTimeout, "");
        let failed = t(TaskState::Failed, json!({"error": timeout}), None);
        let skipped = t(
            TaskState::Skipped,
            json!({"kind": "exists", "case": DedupCase::Missing}),
            Some("D:/a.mp4"),
        );
        let trash = CoreError::new(ErrorCode::IoTrashUnsupported, "").with("dedup", "x");
        let warned = t(
            TaskState::CompletedWithWarnings,
            json!({"warnings": [timeout, trash]}),
            None,
        );
        for (l, o, want) in [
            (
                Lang::ZhCn,
                &failed,
                format!("失败  标题：网络超时\n    任务 {id}"),
            ),
            (
                Lang::EnUs,
                &failed,
                format!("Failed  标题: Network timeout\n    Task {id}"),
            ),
            (
                Lang::ZhCn,
                &skipped,
                "已跳过  标题：以前下载过，但文件已不在\n    已有：D:/a.mp4".into(),
            ),
            (
                Lang::EnUs,
                &skipped,
                "Skipped  标题: Downloaded before, but the file is gone\n    Existing file: D:/a.mp4"
                    .into(),
            ),
            (
                Lang::ZhCn,
                &warned,
                "完成（有警告）  标题：2 个警告：网络超时；旧文件未移入回收站：这个位置不支持回收站（不会改为永久删除）"
                    .into(),
            ),
        ] {
            assert_eq!(describe(l, o), want);
        }
    }
}
