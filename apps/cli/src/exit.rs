//! 退出码（Plan 9.3；ADR-006 §6 与文末"W21 的结论" a）。
//!
//! 单个错误的退出码由错误码决定（`ErrorCode::exit_code`）；批量下载的 6 与 9 由本次任务的汇总状态得出
//! （[`for_batch`]），130 由中断得出。

/// 成功
pub const OK: u8 = 0;
/// 未分类错误
pub const ERROR: u8 = 1;
/// 用法错误
pub const USAGE: u8 = 2;
/// 被风控拦截
pub const RISK: u8 = 5;
/// 部分失败
pub const PARTIAL: u8 = 6;
/// 已存在（查重跳过，且没有指定 `--on-exists`）
pub const EXISTS: u8 = 9;
/// 被中断
pub const INTERRUPTED: u8 = 130;

/// 一批任务的汇总（本次命令涉及的任务）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchOutcome {
    /// 失败的任务数（不含还会自动重试的）
    pub failed: usize,
    /// 因查重被跳过的任务数
    pub skipped_exists: usize,
    /// 因风控暂停而没有运行完的任务数
    pub held_by_risk: usize,
}

/// 批量的退出码（W21-a）：有失败的任务为 6；没有失败、但有任务因风控暂停没有运行为 5；
/// 都没有、但有任务因查重被跳过且没有指定 `--on-exists` 时为 9；否则为 0。
pub fn for_batch(o: BatchOutcome, on_exists_given: bool) -> u8 {
    if o.failed > 0 {
        PARTIAL
    } else if o.held_by_risk > 0 {
        RISK
    } else if o.skipped_exists > 0 && !on_exists_given {
        EXISTS
    } else {
        OK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_codes() {
        let o = |failed, skipped_exists, held_by_risk| BatchOutcome {
            failed,
            skipped_exists,
            held_by_risk,
        };
        assert_eq!(for_batch(o(0, 0, 0), false), OK);
        assert_eq!(for_batch(o(1, 3, 2), false), PARTIAL);
        assert_eq!(for_batch(o(0, 3, 2), false), RISK);
        assert_eq!(for_batch(o(0, 3, 0), false), EXISTS);
        assert_eq!(for_batch(o(0, 3, 0), true), OK);
    }
}
