//! 汇总状态与查重判定（草案 03 §3、§6）。纯函数，不做 IO。
//!
//! 查重的两个检查点（草案 03 §6.1）都调用这里：
//! 1. 建任务时（`task.create`）：`wanted` 是用户的**偏好**（未知的字段为 `None`，表示不限）；
//! 2. 选定码流后、写入第一个字节之前：`wanted` 是**实际**变体。
//!
//! 先用 [`assess`] 判断命中的情形，再用 [`decide`] 按配置的策略得到动作。`Ask` 在非交互模式下按"跳过"处理。
//! 任务进入 `awaiting_decision`、批量汇总询问由任务侧（第 B6 批）负责。

use bili23_domain::{
    DedupAction, DedupCase, DedupPolicy, FileRole, FileState, ItemStatus, VariantKind,
    VariantProfile,
};

/// 文件状态是否算"存在"（已变更、未检查都算：文件在那里，只是内容或时效未确认）。
pub const fn present_like(s: FileState) -> bool {
    matches!(
        s,
        FileState::Present | FileState::Changed | FileState::Unknown
    )
}

/// 一个变体的汇总状态。`files` 是该变体关联的文件（不含组级共享文件）。
pub fn variant_status(kind: VariantKind, files: &[(FileRole, FileState)]) -> ItemStatus {
    if files.is_empty() {
        return ItemStatus::Missing;
    }
    if files.iter().all(|(_, s)| *s == FileState::Unreachable) {
        return ItemStatus::Unreachable;
    }
    let is_key = |r: &FileRole| {
        if kind == VariantKind::AttachmentsOnly {
            true
        } else {
            r.is_main()
        }
    };
    let key: Vec<FileState> = files
        .iter()
        .filter(|(r, _)| is_key(r))
        .map(|(_, s)| *s)
        .collect();
    let others: Vec<FileState> = files
        .iter()
        .filter(|(r, _)| !is_key(r))
        .map(|(_, s)| *s)
        .collect();
    if key.is_empty() {
        // 没有主文件的变体（数据不完整）：按附加文件判断
        return if others.iter().copied().all(present_like) {
            ItemStatus::Partial
        } else {
            ItemStatus::Missing
        };
    }
    if key.iter().copied().all(present_like) {
        if others.iter().copied().all(present_like) {
            ItemStatus::Complete
        } else {
            ItemStatus::Partial
        }
    } else if key.iter().copied().any(present_like) {
        ItemStatus::Partial
    } else if key.iter().all(|s| *s == FileState::Unreachable) {
        ItemStatus::Unreachable
    } else {
        ItemStatus::Missing
    }
}

/// 条目的汇总状态。
pub fn item_status(variants: &[ItemStatus]) -> ItemStatus {
    if variants.contains(&ItemStatus::Complete) {
        ItemStatus::Complete
    } else if variants.contains(&ItemStatus::Partial) {
        ItemStatus::Partial
    } else if !variants.is_empty() && variants.iter().all(|s| *s == ItemStatus::Unreachable) {
        ItemStatus::Unreachable
    } else {
        ItemStatus::Missing
    }
}

/// 判断命中的情形。`variants` 是条目现有的各变体（profile 与汇总状态）。
pub fn assess(variants: &[(VariantProfile, ItemStatus)], wanted: &VariantProfile) -> DedupCase {
    if variants.is_empty() {
        return DedupCase::NotInLibrary;
    }
    let same: Vec<ItemStatus> = variants
        .iter()
        .filter(|(p, _)| p.satisfies(wanted))
        .map(|(_, s)| *s)
        .collect();
    if same.is_empty() {
        DedupCase::OtherVariant
    } else if same
        .iter()
        .any(|s| matches!(s, ItemStatus::Complete | ItemStatus::Partial))
    {
        DedupCase::SameVariantPresent
    } else if same.contains(&ItemStatus::Unreachable) {
        DedupCase::Unreachable
    } else {
        DedupCase::Missing
    }
}

/// 按策略得到动作。`interactive` 为假（CLI `--non-interactive`）时，`Ask` 一律按 `Skip` 处理（草案 03 §6.1）。
pub fn decide(case: DedupCase, policy: &DedupPolicy, interactive: bool) -> DedupAction {
    let action = match case {
        DedupCase::NotInLibrary => DedupAction::Proceed,
        DedupCase::SameVariantPresent => policy.same_variant,
        DedupCase::OtherVariant => policy.other_variant,
        DedupCase::Missing => policy.missing,
        DedupCase::Unreachable => policy.unreachable,
    };
    if action == DedupAction::Ask && !interactive {
        DedupAction::Skip
    } else {
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FileState::{Changed, Missing, Present, Unknown, Unreachable};

    fn dm() -> FileRole {
        FileRole::Danmaku {
            format: "ass".into(),
        }
    }

    #[test]
    fn variant_summary() {
        use FileRole::{Main, OriginalAudio};
        let av = VariantKind::Av;
        assert_eq!(variant_status(av, &[]), ItemStatus::Missing);
        assert_eq!(
            variant_status(av, &[(Main, Present), (dm(), Present)]),
            ItemStatus::Complete
        );
        assert_eq!(
            variant_status(av, &[(Main, Changed), (dm(), Unknown)]),
            ItemStatus::Complete
        );
        assert_eq!(
            variant_status(av, &[(Main, Present), (dm(), Missing)]),
            ItemStatus::Partial
        );
        assert_eq!(
            variant_status(av, &[(Main, Present), (OriginalAudio, Missing)]),
            ItemStatus::Partial
        );
        assert_eq!(
            variant_status(av, &[(Main, Missing), (dm(), Present)]),
            ItemStatus::Missing
        );
        assert_eq!(
            variant_status(av, &[(Main, Unreachable), (dm(), Unreachable)]),
            ItemStatus::Unreachable
        );
        assert_eq!(
            variant_status(av, &[(Main, Unreachable), (dm(), Missing)]),
            ItemStatus::Unreachable
        );
        assert_eq!(
            variant_status(av, &[(Main, Missing), (Main, Unreachable)]),
            ItemStatus::Missing
        );
        // 只有附加内容的变体按附加文件计算（#507）
        let att = VariantKind::AttachmentsOnly;
        assert_eq!(
            variant_status(att, &[(dm(), Present), (FileRole::Nfo, Present)]),
            ItemStatus::Complete
        );
        assert_eq!(
            variant_status(att, &[(dm(), Present), (FileRole::Nfo, Missing)]),
            ItemStatus::Partial
        );
        assert_eq!(variant_status(att, &[(dm(), Missing)]), ItemStatus::Missing);
        // 缺主文件记录的变体
        assert_eq!(variant_status(av, &[(dm(), Present)]), ItemStatus::Partial);
        assert_eq!(
            variant_status(av, &[(dm(), Missing), (FileRole::Nfo, Present)]),
            ItemStatus::Missing
        );
    }

    #[test]
    fn item_summary() {
        use ItemStatus as S;
        assert_eq!(item_status(&[S::Missing, S::Complete]), S::Complete);
        assert_eq!(item_status(&[S::Missing, S::Partial]), S::Partial);
        assert_eq!(
            item_status(&[S::Unreachable, S::Unreachable]),
            S::Unreachable
        );
        assert_eq!(item_status(&[S::Unreachable, S::Missing]), S::Missing);
        assert_eq!(item_status(&[]), S::Missing);
    }

    fn p(q: &str) -> VariantProfile {
        VariantProfile {
            video_quality: Some(q.into()),
            ..VariantProfile::of_kind(VariantKind::Av)
        }
    }

    #[test]
    fn assess_and_decide() {
        use ItemStatus as S;
        assert_eq!(assess(&[], &p("1080p")), DedupCase::NotInLibrary);
        let v = vec![(p("1080p"), S::Complete)];
        assert_eq!(assess(&v, &p("1080p")), DedupCase::SameVariantPresent);
        assert_eq!(assess(&v, &p("4k")), DedupCase::OtherVariant);
        // 偏好不限画质时，任何 av 变体都算相同
        assert_eq!(
            assess(&v, &VariantProfile::of_kind(VariantKind::Av)),
            DedupCase::SameVariantPresent
        );
        assert_eq!(
            assess(&[(p("1080p"), S::Missing)], &p("1080p")),
            DedupCase::Missing
        );
        assert_eq!(
            assess(&[(p("1080p"), S::Unreachable)], &p("1080p")),
            DedupCase::Unreachable
        );
        assert_eq!(
            assess(
                &[(p("1080p"), S::Missing), (p("1080p"), S::Partial)],
                &p("1080p")
            ),
            DedupCase::SameVariantPresent
        );

        let pol = DedupPolicy::default();
        assert_eq!(
            decide(DedupCase::NotInLibrary, &pol, true),
            DedupAction::Proceed
        );
        assert_eq!(
            decide(DedupCase::SameVariantPresent, &pol, true),
            DedupAction::Ask
        );
        assert_eq!(
            decide(DedupCase::SameVariantPresent, &pol, false),
            DedupAction::Skip
        );
        assert_eq!(
            decide(DedupCase::OtherVariant, &pol, true),
            DedupAction::Ask
        );
        assert_eq!(
            decide(DedupCase::Missing, &pol, false),
            DedupAction::Proceed
        );
        assert_eq!(decide(DedupCase::Unreachable, &pol, true), DedupAction::Ask);
        let custom = DedupPolicy {
            other_variant: DedupAction::NewVariant,
            ..pol
        };
        assert_eq!(
            decide(DedupCase::OtherVariant, &custom, false),
            DedupAction::NewVariant
        );
    }
}
