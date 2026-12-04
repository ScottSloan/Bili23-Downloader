/**
 * 选择表达式的前端模拟（语法见草案 01 §6）。
 * 只为演示交互；P5 中由 core 的 `selection.resolve` 展开，前端不实现语义（ADR-008）。
 */
import type { ParseItem, ParseSession } from "../../mock/parse";

interface Leaf {
  item: ParseItem;
  section: string;
}

function allLeaves(s: ParseSession): Leaf[] {
  const out: Leaf[] = [];
  for (const src of s.sources)
    for (const g of src.groups)
      for (const it of g.items) for (const l of it.parts ?? [it]) out.push({ item: l, section: g.title });
  return out;
}

function inRanges(n: number, spec: string): boolean {
  return spec.split(",").some((part) => {
    const p = part.trim();
    if (!p) return false;
    const m = /^(\d+)?-(\d+)?$/.exec(p);
    if (m) {
      const a = m[1] ? +m[1] : 1;
      const b = m[2] ? +m[2] : Infinity;
      return n >= a && n <= b;
    }
    return +p === n;
  });
}

function clause(c: string, l: Leaf): boolean {
  if (c === "all" || c === "loaded") return true;
  if (c === "available") return l.item.access === "ok";
  if (c === "not-in-library") return l.item.lib !== "complete";
  if (c === "target") return !!l.item.isTarget;
  if (c === "main") return l.section === "正片";
  if (c.startsWith("section:")) return l.section.includes(c.slice(8).replace(/"/g, ""));
  if (/^[\d,\-\s]+$/.test(c)) return inRanges(l.item.order, c);
  return false;
}

/** 对话框里列出的常用写法；不可用的条目本来就不会选中，所以不列 available */
export const EXPR_HINTS = [
  { expr: "1,3-5,8-", desc: "按序号" },
  { expr: "!3", desc: "排除第 3 项" },
  { expr: "main", desc: "只要正片" },
  { expr: "section:PV", desc: "只要 PV 分组" },
  { expr: "not-in-library", desc: "只要未下载的" },
];

export function resolveExpr(s: ParseSession, expr: string): { ids: Set<string>; error?: string } {
  const clauses = expr.trim().split(/\s+/).filter(Boolean);
  if (!clauses.length) return { ids: new Set() };
  const known = /^(!)?(all|loaded|available|not-in-library|target|main|section:.+|[\d,\-]+)$/;
  const bad = clauses.find((c) => !known.test(c));
  if (bad) return { ids: new Set(), error: `无法识别“${bad}”，可以参考下面的写法` };
  const ids = new Set<string>();
  for (const l of allLeaves(s)) {
    const ok = clauses.every((c) => (c.startsWith("!") ? !clause(c.slice(1), l) : clause(c, l)));
    // 只有一个排除子句时，以"全部"为基准
    if (ok && l.item.access === "ok") ids.add(l.item.id);
  }
  return { ids };
}
