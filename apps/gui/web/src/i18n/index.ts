/**
 * 界面多语言：简体中文是源语言，直接写在代码里；译文按中文原文查表（en-US.json、zh-TW.json），缺译文时显示原文。
 *
 *   tr`共 ${n} 项`   键是"共 {0} 项"，译文里可以调换占位符的位置
 *
 * 语言由 core 决定（配置 ui.language，默认跟随系统），在加载其余模块之前定下（见 main.tsx），所以模块顶层的常量也能用 tr；
 * 换语言要重新载入界面。译文是否齐全由 `pnpm check:i18n` 检查。
 */
type Dict = Record<string, string>;

export type Lang = "zh-CN" | "zh-TW" | "en-US";

const LOADERS: Record<Exclude<Lang, "zh-CN">, () => Promise<{ default: Dict }>> = {
  "zh-TW": () => import("./zh-TW.json"),
  "en-US": () => import("./en-US.json"),
};

let lang: Lang = "zh-CN";
let dict: Dict = {};

/** 载入译文。读不到时用中文，不影响使用 */
export async function initLang(tag: string): Promise<void> {
  if (tag !== "zh-TW" && tag !== "en-US") return;
  try {
    dict = (await LOADERS[tag]()).default;
    lang = tag;
    document.documentElement.lang = tag;
  } catch (e) {
    console.error("译文没有载入", e);
  }
}

/** 当前的界面语言（排序、日期格式用） */
export const currentLang = (): Lang => lang;

export function tr(strings: TemplateStringsArray, ...values: (string | number)[]): string {
  const key = strings.reduce((acc, s, i) => `${acc}{${i - 1}}${s}`);
  const text = dict[key] ?? key;
  return values.length ? text.replace(/\{(\d+)\}/g, (_, i: string) => String(values[Number(i)] ?? "")) : text;
}
