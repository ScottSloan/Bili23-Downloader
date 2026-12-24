/**
 * 下载前查重（草案 03 §6.2）：各命中情形与动作的界面名称。有哪些情形、各自允许哪些动作由 core 给出
 * （`library_dedup_cases`），这里只配文案。
 */
import { useEffect } from "react";
import { create } from "zustand";
import { library } from "../core/api";
import type { DedupAction, DedupCase, DedupChoice } from "../core/types.gen";
import { tr } from "../i18n";

export const DEDUP_ACTION_LABEL: Record<DedupAction, string> = {
  ask: tr`每次询问`,
  skip: tr`跳过`,
  download_anyway: tr`仍然下载`,
  overwrite: tr`覆盖`,
  new_variant: tr`另存为新版本`,
  replace: tr`替换旧版本`,
  proceed: tr`照常下载`,
  find_first: tr`先查找文件`,
};

const TEXT: Partial<Record<DedupCase, { label: string; desc: string }>> = {
  same_variant_present: { label: tr`相同版本已在库中`, desc: tr`媒体库里已经有同样画质与编码的文件` },
  other_variant: { label: tr`库中有其他画质或编码的版本`, desc: tr`媒体库里有这个条目的另一个版本` },
  missing: { label: tr`库中有记录但文件缺失`, desc: tr`文件已不在原来的位置，可能被移动或删除` },
  unreachable: { label: tr`文件所在的磁盘未接入`, desc: tr`无法确认文件是否还在` },
};

export interface DedupCaseDef extends DedupChoice {
  label: string;
  desc: string;
}

const useCases = create<{ cases: DedupCaseDef[] }>(() => ({ cases: [] }));
let loading: Promise<void> | null = null;

/** 可以配置的查重情形；表是固定的，只取一次 */
export function useDedupCases(): DedupCaseDef[] {
  useEffect(() => {
    loading ??= library
      .dedupCases()
      .then((list) => useCases.setState({ cases: list.map((c) => ({ ...c, label: TEXT[c.case]?.label ?? c.case, desc: TEXT[c.case]?.desc ?? "" })) }))
      .catch((e: unknown) => {
        loading = null;
        console.warn("读取查重选项失败", e);
      });
  }, []);
  return useCases((s) => s.cases);
}

export const dedupLabelOf = (code: string | undefined) => TEXT[code as DedupCase]?.label;
