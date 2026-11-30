//! 任务状态的迁移规则（P3 清单 Q2）。只有这里列出的迁移是合法的；调度器每次改状态都先查表。
//!
//! ```text
//! queued ──▶ resolving ──▶ downloading ──▶ post_processing ──▶ registering ──▶ completed
//!   ▲           │  ▲                                                   └────▶ completed_with_warnings
//!   │           ▼  │
//!   │      awaiting_decision
//!   │
//!   ├── paused ◀── queued / resolving / downloading / awaiting_decision
//!   ├── failed ◀── resolving / downloading / post_processing / registering（可重试：failed → queued）
//!   └── cancelled / skipped（终态）
//! ```
//!
//! 合并与写元数据期间（`post_processing`）不能暂停（2.x 合并中也不能暂停），可以取消。

use bili23_domain::TaskState;

/// 是否允许从 `from` 迁移到 `to`。同状态之间的"迁移"不允许。
#[allow(clippy::unnested_or_patterns)] // 按语义分组（主路径、暂停、失败、恢复）比合并成最短形式更好核对
pub fn can_transition(from: TaskState, to: TaskState) -> bool {
    use TaskState as S;
    match (from, to) {
        // 主路径
        (S::Queued, S::Resolving)
        | (S::Resolving, S::AwaitingDecision | S::Downloading | S::Skipped)
        | (S::AwaitingDecision, S::Resolving | S::Skipped)
        | (S::Downloading, S::PostProcessing)
        | (S::PostProcessing, S::Registering)
        | (S::Registering, S::Completed | S::CompletedWithWarnings)
        // 暂停与继续
        | (S::Queued | S::Resolving | S::Downloading | S::AwaitingDecision, S::Paused)
        | (S::Paused, S::Queued)
        // 失败与重试（自动重试也走 failed → queued）
        | (S::Resolving | S::Downloading | S::PostProcessing | S::Registering, S::Failed)
        | (S::Failed, S::Queued)
        // 重启恢复：进行中的状态回到队列
        | (S::Resolving | S::Downloading | S::PostProcessing | S::Registering, S::Queued) => true,
        // 取消：除终态外都可以
        (f, S::Cancelled) => !f.is_terminal(),
        _ => false,
    }
}

/// 是否占用下载名额（取流与下载阶段）。合并阶段占用的是合并名额。
pub const fn holds_download_slot(state: TaskState) -> bool {
    matches!(state, TaskState::Resolving | TaskState::Downloading)
}

/// 是否是"正在进行"的状态（有一个运行中的工作者）。
pub const fn is_running(state: TaskState) -> bool {
    matches!(
        state,
        TaskState::Resolving
            | TaskState::Downloading
            | TaskState::PostProcessing
            | TaskState::Registering
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use TaskState as S;

    /// 穷举 12 × 12 的迁移，与期望的表逐格比对。
    #[test]
    fn exhaustive_table() {
        let allowed: &[(S, S)] = &[
            (S::Queued, S::Resolving),
            (S::Queued, S::Paused),
            (S::Queued, S::Cancelled),
            (S::Resolving, S::AwaitingDecision),
            (S::Resolving, S::Downloading),
            (S::Resolving, S::Skipped),
            (S::Resolving, S::Paused),
            (S::Resolving, S::Failed),
            (S::Resolving, S::Queued),
            (S::Resolving, S::Cancelled),
            (S::AwaitingDecision, S::Resolving),
            (S::AwaitingDecision, S::Skipped),
            (S::AwaitingDecision, S::Paused),
            (S::AwaitingDecision, S::Cancelled),
            (S::Downloading, S::PostProcessing),
            (S::Downloading, S::Paused),
            (S::Downloading, S::Failed),
            (S::Downloading, S::Queued),
            (S::Downloading, S::Cancelled),
            (S::Paused, S::Queued),
            (S::Paused, S::Cancelled),
            (S::PostProcessing, S::Registering),
            (S::PostProcessing, S::Failed),
            (S::PostProcessing, S::Queued),
            (S::PostProcessing, S::Cancelled),
            (S::Registering, S::Completed),
            (S::Registering, S::CompletedWithWarnings),
            (S::Registering, S::Failed),
            (S::Registering, S::Queued),
            (S::Registering, S::Cancelled),
            (S::Failed, S::Queued),
        ];
        for &from in S::ALL {
            for &to in S::ALL {
                assert_eq!(
                    can_transition(from, to),
                    allowed.contains(&(from, to)),
                    "{from} → {to}"
                );
            }
        }
        // 终态不能离开（failed 除外，它可以重试）
        for &t in S::ALL
            .iter()
            .filter(|s| s.is_terminal() && **s != S::Failed)
        {
            assert!(S::ALL.iter().all(|&to| !can_transition(t, to)), "{t}");
        }
        assert!(holds_download_slot(S::Resolving));
        assert!(!holds_download_slot(S::PostProcessing));
        assert!(is_running(S::Registering));
        assert!(!is_running(S::AwaitingDecision));
    }
}
