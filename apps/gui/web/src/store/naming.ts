/**
 * 命名规则库（前端本地状态）。
 *
 * 【未接入】core 还没有命名规则的用例（变量表、预览、校验、规则库与按类型绑定，P5-04 / P5-22，
 * 见 docs/phases/P5-backend-gaps.md）。在那之前规则只存在于本次运行的内存里，建任务时不传给 core，
 * core 使用内置的默认命名规则（`builtin.<上下文>`）。
 */
import { create } from "zustand";
import { initialRules, type NamingRule } from "../pages/naming/rules";

interface NamingState {
  rules: NamingRule[];
  activeId: string;
  /** 下载时手动选过的命名规则，按内容类型分别记住 */
  ruleByKind: Record<string, string>;
  setRuleForKinds: (kinds: string[], ruleId: string) => void;
  setActive: (id: string) => void;
  update: (rule: NamingRule) => void;
  /** 加到末尾并设为当前规则 */
  add: (rule: NamingRule) => void;
  /** 删的是当前规则时，切到它前面的一条 */
  remove: (id: string) => void;
}

/** 有规则的类型总有一条默认规则（"全部类型"不算）：原来的默认改作他用或删掉后，由同类型的第一条接替 */
function fillDefaults(rules: NamingRule[]): NamingRule[] {
  const typed = rules.filter((r) => r.appliesTo !== "全部类型");
  const heirs = typed.filter((r) => !typed.some((x) => x.isDefault && x.appliesTo === r.appliesTo) && typed.find((x) => x.appliesTo === r.appliesTo) === r);
  return heirs.length ? rules.map((r) => (heirs.includes(r) ? { ...r, isDefault: true } : r)) : rules;
}

export const useNaming = create<NamingState>((set) => {
  const rules = initialRules();
  return {
    rules,
    activeId: rules[0].id,
    ruleByKind: {},
    setRuleForKinds: (kinds, ruleId) => set((s) => ({ ruleByKind: { ...s.ruleByKind, ...Object.fromEntries(kinds.map((k) => [k, ruleId])) } })),
    setActive: (activeId) => set({ activeId }),
    update: (rule) => set((s) => ({ rules: fillDefaults(s.rules.map((r) => (r.id === rule.id ? rule : r))) })),
    add: (rule) => set((s) => ({ rules: [...s.rules, rule], activeId: rule.id })),
    remove: (id) =>
      set((s) => {
        const i = s.rules.findIndex((r) => r.id === id);
        const rules = fillDefaults(s.rules.filter((r) => r.id !== id));
        return { rules, activeId: s.activeId === id ? (rules[Math.max(0, i - 1)]?.id ?? "") : s.activeId };
      }),
  };
});
