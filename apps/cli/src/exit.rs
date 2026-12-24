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

/// 单个错误的退出码：一般由错误码决定（`ErrorCode::exit_code`）；建任务前的输出目录检查失败（`context.field =
/// "output_dir"`，例如 `-o` 指向不存在的盘符）是用户给的参数有问题，按用法错误 2（复测反馈：此前落到"未分类" 1）。
pub fn for_error(e: &bili23_domain::CoreError) -> u8 {
    if e.context.get("field").and_then(|v| v.as_str()) == Some("output_dir") {
        return USAGE;
    }
    e.code.exit_code()
}

/// 一条命令中几个对象各自出错时的退出码：都相同时用它，否则为 1。
pub fn for_errors(errors: &[&bili23_domain::CoreError]) -> u8 {
    let mut codes = errors.iter().map(|e| for_error(e));
    match codes.next() {
        Some(first) if codes.all(|c| c == first) => first,
        _ => ERROR,
    }
}

/// 一批任务的汇总（本次命令涉及的任务）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BatchOutcome {
    /// 任务总数
    pub total: usize,
    /// 失败的任务数（不含还会自动重试的）
    pub failed: usize,
    /// 全部任务都失败、且错误的退出码相同时，那个退出码
    pub all_failed_code: Option<u8>,
    /// 因查重被跳过的任务数
    pub skipped_exists: usize,
    /// 因风控暂停而没有运行完的任务数
    pub held_by_risk: usize,
}

/// 批量的退出码（W21-a）：有失败的任务为 6——但全部任务都失败、且错误的退出码相同时用那个退出码
/// （例如唯一的任务合并失败为 7、地区限制为 8；这时并不是"部分"失败）；没有失败、但有任务因风控暂停没有运行为 5；
/// 都没有、但有任务因查重被跳过且没有指定 `--on-exists` 时为 9；否则为 0。
pub fn for_batch(o: BatchOutcome, on_exists_given: bool) -> u8 {
    if o.failed > 0 {
        match o.all_failed_code {
            Some(code) if o.failed == o.total => code,
            _ => PARTIAL,
        }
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
    fn several_errors() {
        use bili23_domain::{CoreError, ErrorCode};
        let probe = CoreError::new(ErrorCode::MediaFfmpegMissing, "");
        let gone = CoreError::new(ErrorCode::IoNotFound, "");
        assert_eq!(for_errors(&[&probe, &probe]), 7);
        assert_eq!(for_errors(&[&probe, &gone]), ERROR);
    }

    #[test]
    fn batch_codes() {
        let o = |failed, skipped_exists, held_by_risk| BatchOutcome {
            total: 5,
            failed,
            all_failed_code: None,
            skipped_exists,
            held_by_risk,
        };
        assert_eq!(for_batch(o(0, 0, 0), false), OK);
        assert_eq!(for_batch(o(1, 3, 2), false), PARTIAL);
        assert_eq!(for_batch(o(0, 3, 2), false), RISK);
        assert_eq!(for_batch(o(0, 3, 0), false), EXISTS);
        assert_eq!(for_batch(o(0, 3, 0), true), OK);
        // 全部失败且退出码相同：用那个退出码；部分失败仍为 6
        let all = BatchOutcome {
            total: 1,
            failed: 1,
            all_failed_code: Some(7),
            ..BatchOutcome::default()
        };
        assert_eq!(for_batch(all, false), 7);
        assert_eq!(for_batch(BatchOutcome { total: 2, ..all }, false), PARTIAL);
    }
}
