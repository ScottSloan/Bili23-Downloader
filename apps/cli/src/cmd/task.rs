//! `task`（P4 清单 Q2）：查询不取锁；`pause / cancel / remove / resolve` 只改状态；`run / resume / retry` 在前台运行到结束。

use bili23_app::{App, Filter};
use bili23_domain::{
    ConflictDecision, CoreError, DedupAction, DedupCase, DedupPolicy, ErrorCode, Lang, TaskId,
    TaskListQuery, TaskRejection, TaskState, TaskSummary,
};
use serde_json::json;

use crate::cli::{TaskCmd, TaskIds};
use crate::ctx::Ctx;
use crate::wait::BatchReport;
use crate::{exit, msg, show, t, wait};

fn parse_id(s: &str) -> Result<TaskId, CoreError> {
    s.parse().map_err(|e: bili23_domain::IdParseError| {
        CoreError::new(ErrorCode::ArgInvalid, e.to_string()).with("task_id", s.to_owned())
    })
}

fn parse_state(s: &str) -> Result<TaskState, CoreError> {
    TaskState::from_code(s).ok_or_else(|| {
        CoreError::new(ErrorCode::ArgInvalid, "unknown task state").with("state", s.to_owned())
    })
}

/// 任务 ID；`--all` 时为处于 `states` 中的全部任务。
async fn ids_of(app: &App, a: &TaskIds, states: &[TaskState]) -> Result<Vec<TaskId>, CoreError> {
    ids_where(app, a, states, |_| true).await
}

/// 同 [`ids_of`]，`--all` 时只取符合 `pick` 的。
async fn ids_where(
    app: &App,
    a: &TaskIds,
    states: &[TaskState],
    pick: impl Fn(&TaskSummary) -> bool,
) -> Result<Vec<TaskId>, CoreError> {
    if !a.all {
        return a.ids.iter().map(|s| parse_id(s)).collect();
    }
    let mut out = Vec::new();
    let mut q = TaskListQuery {
        states: states.to_vec(),
        limit: 1000,
        ..TaskListQuery::default()
    };
    loop {
        let page = app.task_list(q.clone()).await?;
        out.extend(page.items.iter().filter(|t| pick(t)).map(|t| t.id));
        match page.next {
            Some(n) => q.after = Some(n),
            None => break,
        }
    }
    Ok(out)
}

fn report_rejections(ctx: &Ctx, op: &str, ids: usize, r: &[TaskRejection]) -> u8 {
    let v = json!({"requested": ids, "rejected": r});
    ctx.result(&v, |c| {
        if r.is_empty() {
            c.out(&t!(c.lang, "{0}：{1} 个任务", op, ids));
        } else {
            c.out(&t!(
                c.lang,
                "{0}：{1} 个任务，拒绝 {2} 个",
                op,
                ids,
                r.len()
            ));
        }
        list_rejections(c, r);
    });
    if r.is_empty() { exit::OK } else { exit::ERROR }
}

/// 逐个写出被拒绝的任务与原因（标准错误）。
fn list_rejections(c: &Ctx, r: &[TaskRejection]) {
    for x in r {
        let state = x
            .error
            .context
            .get("state")
            .and_then(|s| s.as_str())
            .unwrap_or("");
        let mut why = msg::message(c.lang, &x.error);
        if !state.is_empty() {
            why = t!(c.lang, "{0}（{1}）", why, state);
        }
        c.note(&format!("  {}  {why}", x.id));
    }
}

/// `task list` 的一行：ID、状态、创建日期、进度或大小、标题。
fn list_line(l: Lang, app: &App, t: &TaskSummary) -> String {
    let date = app.display_date(t.created_at_ms / 1000).unwrap_or_default();
    let size = match (t.state, t.total_bytes) {
        (TaskState::Completed | TaskState::CompletedWithWarnings, Some(n)) => show::bytes(n),
        (_, Some(n)) if n > 0 => {
            #[allow(clippy::cast_precision_loss)]
            let pct = t.done_bytes as f64 * 100.0 / n as f64;
            format!("{pct:.0}% / {}", show::bytes(n))
        }
        _ => "-".to_owned(),
    };
    // 上次运行被强行结束、还没有进程接手的任务（`outcome.interrupted`）：标出来，`task run` 续传
    let interrupted = t
        .outcome
        .as_ref()
        .is_some_and(|o| o.get("interrupted") == Some(&json!(true)));
    let state = if interrupted {
        t!(l, "{0}（中断）", t.state.as_str())
    } else {
        t.state.as_str().to_owned()
    };
    format!("{}  {state:<22}  {date:<10}  {size:>18}  {}", t.id, t.title)
}

/// 意图（保留两份 / 替换）在某个查重情形下对应的动作（`DedupPolicy::on_exists` 的同一套映射）。
fn intent_action(intent: DedupAction, case: Option<DedupCase>) -> DedupAction {
    let Some(p) = DedupPolicy::default().on_exists(intent) else {
        return intent;
    };
    match case {
        Some(DedupCase::OtherVariant) => p.other_variant,
        Some(DedupCase::Unreachable) => p.unreachable,
        _ => p.same_variant,
    }
}

/// 在前台运行：放开派发，跟踪 `ids`（`None` 为全部未结束的任务）到结束。
async fn run_foreground(
    ctx: &Ctx,
    app: &App,
    ids: Option<Vec<TaskId>>,
) -> Result<BatchReport, CoreError> {
    let mut sub = app.subscribe(Filter::default(), None);
    app.task_run().await?;
    wait::follow(ctx, app, &mut sub, ids).await
}

/// 输出一批任务的结果，返回退出码。
fn finish(ctx: &Ctx, batch: &BatchReport) -> u8 {
    ctx.result(batch, |c| {
        // 全部被拒绝时已经逐个写出原因，没有别的可汇总
        if batch.rejected.is_empty() || !batch.tasks.is_empty() {
            wait::print_report(c, batch);
        }
    });
    exit::for_batch(batch.outcome(), false)
}

/// `resume` / `retry` / `keep-streams`：在前台运行没有被拒绝的任务。被拒绝的写进同一份结果里
/// （`--json` 只输出一个文档），退出码按失败算；全部被拒绝时没有要运行的，不放开派发。
async fn run_accepted(
    ctx: &Ctx,
    app: &App,
    op: &str,
    mut ids: Vec<TaskId>,
    rejected: Vec<TaskRejection>,
) -> Result<u8, CoreError> {
    if !rejected.is_empty() && !ctx.g.machine() {
        ctx.note(&t!(
            ctx.lang,
            "{0}：{1} 个任务，拒绝 {2} 个",
            op,
            ids.len(),
            rejected.len()
        ));
        list_rejections(ctx, &rejected);
    }
    ids.retain(|id| rejected.iter().all(|x| x.id != *id));
    let mut batch = if ids.is_empty() && !rejected.is_empty() {
        BatchReport::default()
    } else {
        run_foreground(ctx, app, Some(ids)).await?
    };
    batch.rejected = rejected;
    Ok(finish(ctx, &batch))
}

#[allow(clippy::too_many_lines)] // 每个子命令一段
pub async fn run(ctx: &mut Ctx, c: TaskCmd) -> Result<u8, CoreError> {
    if let TaskCmd::Run { jobs } = &c {
        ctx.set_jobs(*jobs);
    }
    let app = ctx.app()?;
    match c {
        TaskCmd::List {
            states,
            limit,
            after,
        } => {
            let q = TaskListQuery {
                states: states
                    .iter()
                    .map(|s| parse_state(s))
                    .collect::<Result<_, _>>()?,
                limit: limit.clamp(1, 1000),
                after,
                ..TaskListQuery::default()
            };
            let page = app.task_list(q).await?;
            ctx.result(&page, |c| {
                for t in &page.items {
                    c.out(&list_line(c.lang, &app, t));
                }
                if let Some(n) = &page.next {
                    c.note(&t!(c.lang, "还有更多：--after {0}", n));
                }
            });
            Ok(exit::OK)
        }
        TaskCmd::Get { id } => {
            let id = parse_id(&id)?;
            let t = app.task_get(id).await?.ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "no such task")
                    .with("task_id", id.to_string())
                    .with("reason", "not_found")
            })?;
            ctx.result(&t, |c| {
                c.out(&serde_json::to_string_pretty(&t).unwrap_or_default());
            });
            Ok(exit::OK)
        }
        TaskCmd::Run { .. } => Ok(finish(ctx, &run_foreground(ctx, &app, None).await?)),
        TaskCmd::Pause(a) => {
            let ids = ids_of(
                &app,
                &a,
                &[
                    TaskState::Queued,
                    TaskState::Downloading,
                    TaskState::Resolving,
                ],
            )
            .await?;
            let r = app.task_pause(ids.clone()).await?;
            Ok(report_rejections(ctx, t!(ctx.lang, "暂停"), ids.len(), &r))
        }
        TaskCmd::Cancel(a) => {
            let ids = ids_of(
                &app,
                &a,
                &[
                    TaskState::Queued,
                    TaskState::Paused,
                    TaskState::AwaitingDecision,
                    TaskState::Failed,
                ],
            )
            .await?;
            let r = app.task_cancel(ids.clone()).await?;
            Ok(report_rejections(ctx, t!(ctx.lang, "取消"), ids.len(), &r))
        }
        TaskCmd::Remove(a) => {
            let ids = ids_of(
                &app,
                &a,
                &[
                    TaskState::Completed,
                    TaskState::CompletedWithWarnings,
                    TaskState::Cancelled,
                    TaskState::Skipped,
                    TaskState::Failed,
                ],
            )
            .await?;
            let r = app.task_remove(ids.clone()).await?;
            Ok(report_rejections(
                ctx,
                t!(ctx.lang, "删除记录"),
                ids.len(),
                &r,
            ))
        }
        TaskCmd::Resume(a) => {
            let ids = ids_of(&app, &a, &[TaskState::Paused]).await?;
            let r = app.task_resume(ids.clone()).await?;
            run_accepted(ctx, &app, t!(ctx.lang, "继续"), ids, r).await
        }
        TaskCmd::Retry(a) => {
            let ids = ids_of(&app, &a, &[TaskState::Failed]).await?;
            let r = app.task_retry(ids.clone()).await?;
            run_accepted(ctx, &app, t!(ctx.lang, "重试"), ids, r).await
        }
        TaskCmd::KeepStreams(a) => {
            // `--all` 只选合并失败的：别的原因失败的没有可以保留的文件
            let ids = ids_where(&app, &a, &[TaskState::Failed], |t| {
                wait::can_keep_streams(t.outcome.as_ref())
            })
            .await?;
            let r = app.task_keep_streams(ids.clone()).await?;
            run_accepted(ctx, &app, t!(ctx.lang, "保留原始文件"), ids, r).await
        }
        TaskCmd::Resolve { ids, choice } => {
            let unknown = || {
                CoreError::new(ErrorCode::ArgInvalid, "unknown choice")
                    .with("choice", choice.clone())
                    .with("reason", "unknown")
            };
            // keep_both / replace 是意图（与 download --on-exists 相同），按各任务的情形换成具体的动作
            let intent = match choice.as_str() {
                "keep_both" | "keep-both" => Some(DedupAction::DownloadAnyway),
                "replace" => Some(DedupAction::Overwrite),
                _ => None,
            };
            let explicit = if intent.is_some() {
                None
            } else {
                Some(DedupAction::from_code(&choice).ok_or_else(unknown)?)
            };
            let ids = ids_of(&app, &ids, &[TaskState::AwaitingDecision]).await?;
            let mut decisions = Vec::with_capacity(ids.len());
            for id in &ids {
                let choice = match (explicit, intent) {
                    (Some(a), _) => a,
                    (None, Some(a)) => {
                        let case = app
                            .task_get(*id)
                            .await?
                            .and_then(|t| t.outcome)
                            .and_then(|o| {
                                o.get("case")
                                    .and_then(|c| c.as_str())
                                    .and_then(DedupCase::from_code)
                            });
                        intent_action(a, case)
                    }
                    (None, None) => return Err(unknown()),
                };
                decisions.push(ConflictDecision { id: *id, choice });
            }
            let r = app.task_resolve_conflicts(decisions).await?;
            Ok(report_rejections(ctx, t!(ctx.lang, "回答"), ids.len(), &r))
        }
    }
}
