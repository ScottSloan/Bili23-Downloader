/**
 * 下载前查重（草案 03 §6.2）：各命中情形与可选动作的界面名称。
 * 各情形可选的动作照 core 的 `DedupCase::allowed_actions`（crates/domain/src/library.rs）抄写：core 没有提供查询它的用例
 * （见 docs/phases/P5-backend-gaps.md），写配置、回答查重问题时由 core 校验。
 */
import type { DedupAction } from "../core/types.gen";

export const DEDUP_ACTION_LABEL: Record<DedupAction, string> = {
  ask: "每次询问",
  skip: "跳过",
  download_anyway: "仍然下载",
  overwrite: "覆盖",
  new_variant: "另存为新版本",
  replace: "替换旧版本",
  proceed: "照常下载",
  find_first: "先查找文件",
};

export interface DedupCaseDef {
  /** 配置 `library.dedup.<key>` */
  key: "same_variant" | "other_variant" | "missing" | "unreachable";
  /** 查重问题里的情形代码（`outcome.question.case`） */
  code: "same_variant_present" | "other_variant" | "missing" | "unreachable";
  label: string;
  desc: string;
  actions: DedupAction[];
}

export const DEDUP_CASES: DedupCaseDef[] = [
  { key: "same_variant", code: "same_variant_present", label: "相同版本已在库中", desc: "媒体库里已经有同样画质与编码的文件", actions: ["ask", "skip", "download_anyway", "overwrite"] },
  { key: "other_variant", code: "other_variant", label: "库中有其他画质或编码的版本", desc: "媒体库里有这个条目的另一个版本", actions: ["ask", "skip", "new_variant", "replace"] },
  { key: "missing", code: "missing", label: "库中有记录但文件缺失", desc: "文件已不在原来的位置，可能被移动或删除", actions: ["proceed", "skip", "find_first"] },
  { key: "unreachable", code: "unreachable", label: "文件所在的磁盘未接入", desc: "无法确认文件是否还在", actions: ["ask", "skip", "download_anyway"] },
];

export const dedupCaseOf = (code: string | undefined) => DEDUP_CASES.find((c) => c.code === code);
