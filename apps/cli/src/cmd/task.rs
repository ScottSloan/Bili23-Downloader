//! `task`（P4 清单 Q2）：查询不取锁；`pause / cancel / remove / resolve` 只改状态；`run / resume / retry` 在前台运行到结束。

use bili23_app::{App, Filter};
use bili23_domain::{
    ConflictDecision, CoreError, DedupAction, ErrorCode, TaskId, TaskListQuery, TaskRejection,
    TaskState,
};
use serde_json::json;

use crate::cli::{TaskCmd, TaskIds};
use crate::ctx::Ctx;
use crate::{exit, msg, wait};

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
        out.extend(page.items.iter().map(|t| t.id));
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
            c.out(&format!("{op}：{ids} 个任务"));
        } else {
            c.out(&format!("{op}：{ids} 个任务，拒绝 {} 个", r.len()));
        }
        for x in r {
            let state = x
                .error
                .context
                .get("state")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let state = if state.is_empty() {
                String::new()
            } else {
                format!("（{state}）")
            };
            c.note(&format!("  {}  {}{state}", x.id, msg::message(&x.error)));
        }
    });
    if r.is_empty() { exit::OK } else { exit::ERROR }
}

/// 在前台运行：放开派发，跟踪 `ids`（`None` 为全部未结束的任务）到结束。
async fn run_foreground(ctx: &Ctx, app: &App, ids: Option<Vec<TaskId>>) -> Result<u8, CoreError> {
    let mut sub = app.subscribe(Filter::default(), None);
    app.task_run().await?;
    let batch = wait::follow(ctx, app, &mut sub, ids).await?;
    let code = exit::for_batch(batch.outcome(), false);
    ctx.result(&batch, |c| wait::print_report(c, &batch));
    Ok(code)
}

#[allow(clippy::too_many_lines)] // 每个子命令一段
pub async fn run(ctx: &mut Ctx, c: TaskCmd) -> Result<u8, CoreError> {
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
                    c.out(&format!("{}  {:<22}  {}", t.id, t.state.as_str(), t.title));
                }
                if let Some(n) = &page.next {
                    c.note(&format!("还有更多：--after {n}"));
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
        TaskCmd::Run => run_foreground(ctx, &app, None).await,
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
            Ok(report_rejections(ctx, "暂停", ids.len(), &r))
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
            Ok(report_rejections(ctx, "取消", ids.len(), &r))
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
            Ok(report_rejections(ctx, "删除记录", ids.len(), &r))
        }
        TaskCmd::Resume(a) => {
            let ids = ids_of(&app, &a, &[TaskState::Paused]).await?;
            let r = app.task_resume(ids.clone()).await?;
            if !r.is_empty() {
                report_rejections(ctx, "继续", ids.len(), &r);
            }
            run_foreground(ctx, &app, Some(ids)).await
        }
        TaskCmd::Retry(a) => {
            let ids = ids_of(&app, &a, &[TaskState::Failed]).await?;
            let r = app.task_retry(ids.clone()).await?;
            if !r.is_empty() {
                report_rejections(ctx, "重试", ids.len(), &r);
            }
            run_foreground(ctx, &app, Some(ids)).await
        }
        TaskCmd::Resolve { ids, choice } => {
            let choice = DedupAction::from_code(&choice).ok_or_else(|| {
                CoreError::new(ErrorCode::ArgInvalid, "unknown choice")
                    .with("choice", choice.clone())
                    .with("reason", "unknown")
            })?;
            let ids = ids_of(&app, &ids, &[TaskState::AwaitingDecision]).await?;
            let decisions = ids
                .iter()
                .map(|id| ConflictDecision { id: *id, choice })
                .collect();
            let r = app.task_resolve_conflicts(decisions).await?;
            Ok(report_rejections(ctx, "回答", ids.len(), &r))
        }
    }
}
