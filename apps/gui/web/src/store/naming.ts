/**
 * 命名规则库。规则、绑定、变量目录都来自 core（`naming.*`）；这里另外保存还没有提交的编辑稿，
 * 切换规则或离开页面时不丢，关闭程序才丢。
 */
import { create } from "zustand";
import { naming } from "../core/api";
import type { NamingContext, RuleBook, VariableView } from "../core/types.gen";
import { MEDIA_SERVER_RULE, builtinContext, ruleName, segId, toTemplate, type EditorRule } from "../pages/naming/rules";

interface NamingState {
  book: RuleBook | null;
  variables: VariableView[];
  activeId: string;
  /** 编辑稿，按规则 ID；新建的规则在保存前用临时 ID */
  drafts: Record<string, EditorRule>;
  /** 失败时抛出 core 的错误 */
  load: () => Promise<void>;
  setActive: (id: string) => void;
  edit: (rule: EditorRule) => void;
  /** 放弃编辑；新建的规则随之消失 */
  discard: (id: string) => void;
  /** 新建一条规则（未保存）并设为当前 */
  create: (name: string, rule: Pick<EditorRule, "rows" | "options">) => void;
  save: (id: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  /** 设置一个类型下载时用的规则；null 改回内置规则 */
  bind: (context: NamingContext, ruleId: string | null) => Promise<void>;
}

const without = <T>(m: Record<string, T>, id: string): Record<string, T> => Object.fromEntries(Object.entries(m).filter(([k]) => k !== id));
const firstId = (book: RuleBook | null) => book?.rules[0]?.rule.id ?? "";

export const useNaming = create<NamingState>((set, get) => ({
  book: null,
  variables: [],
  activeId: "",
  drafts: {},
  load: async () => {
    const [book, variables] = await Promise.all([naming.rules(), naming.variables()]);
    set((s) => ({ book, variables, activeId: s.activeId || firstId(book) }));
  },
  setActive: (activeId) => set({ activeId }),
  edit: (rule) => set((s) => ({ drafts: { ...s.drafts, [rule.id]: rule } })),
  discard: (id) =>
    set((s) => ({ drafts: without(s.drafts, id), activeId: s.drafts[id]?.isNew && s.activeId === id ? firstId(s.book) : s.activeId })),
  create: (name, { rows, options }) => {
    const id = `new-${segId()}`;
    set((s) => ({ drafts: { ...s.drafts, [id]: { id, name, rows, options, builtin: false, isNew: true } }, activeId: id }));
  },
  save: async (id) => {
    const d = get().drafts[id];
    if (!d) return;
    const saved = await naming.saveRule({ id: d.isNew ? null : d.id, name: d.name, template: toTemplate(d.rows), options: d.options });
    const book = await naming.rules();
    set((s) => {
      // 保存期间又改过时留着新的编辑稿
      const newer = s.drafts[id];
      const drafts = without(s.drafts, id);
      if (newer && newer !== d) drafts[saved.rule.id] = { ...newer, id: saved.rule.id, isNew: false };
      return { book, drafts, activeId: s.activeId === id ? saved.rule.id : s.activeId };
    });
  },
  remove: async (id) => {
    const book = await naming.deleteRule(id);
    set((s) => ({ book, drafts: without(s.drafts, id), activeId: s.activeId === id ? firstId(book) : s.activeId }));
  },
  bind: async (context, ruleId) => set({ book: await naming.bind(context, ruleId) }),
}));

/** 下载时用这条规则的类型 */
export const boundContexts = (book: RuleBook, id: string): NamingContext[] =>
  (Object.entries(book.bindings) as [NamingContext, string][]).filter(([, r]) => r === id).map(([c]) => c);

/** 预览、判断变量能不能用时默认按哪个类型（"媒体服务器"规则主要给番剧用） */
export const defaultContext = (book: RuleBook, id: string): NamingContext =>
  builtinContext(id) ?? boundContexts(book, id)[0] ?? (id === MEDIA_SERVER_RULE ? "bangumi" : "normal");

export const savedRuleName = (book: RuleBook, id: string): string => ruleName(id, book.rules.find((r) => r.rule.id === id)?.rule.name ?? id);
