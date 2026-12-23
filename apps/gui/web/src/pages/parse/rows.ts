/**
 * 把会话展开成可虚拟化的行（草案 01 §7 的"平铺投影 / 树投影"，demo 里在前端计算；
 * P5 中由 core 的 `parse.session_snapshot(range)` 提供投影，前端只按区间取数）。
 */
import { selectable, type ParseGroup, type ParseItem, type ParseSession, type ParseSource } from "../../model/parse";

/** leaves：这一行下面符合筛选词的叶子条目（数量与"全选"都按它算，不会选中看不到的条目） */
export type Row =
  | { kind: "source"; key: string; src: ParseSource; leaves: ParseItem[] }
  | { kind: "group"; key: string; group: ParseGroup; src: ParseSource; leaves: ParseItem[] }
  | { kind: "parent"; key: string; item: ParseItem; depth: number; leaves: ParseItem[] }
  | { kind: "cards"; key: string; items: ParseItem[] }
  | { kind: "item"; key: string; item: ParseItem; depth: number };

function match(it: ParseItem, q: string) {
  const k = q.trim();
  return !k || it.title.toLowerCase().includes(k) || String(it.order) === k;
}

/** 条目在筛选词 q 下显示哪些叶子：多P稿件是符合的分P（稿件本身符合时是全部分P），普通条目是它自己 */
function visibleLeaves(it: ParseItem, q: string): ParseItem[] {
  if (match(it, q)) return it.parts ?? [it];
  return it.parts?.filter((p) => match(p, q)) ?? [];
}

const groupLeaves = (g: ParseGroup, q: string) => g.items.flatMap((it) => visibleLeaves(it, q));
const sourceLeaves = (src: ParseSource, q: string) => src.groups.flatMap((g) => groupLeaves(g, q));

/** 筛选词 q（已转小写）下有没有符合的条目；不看来源、分组是否收起 */
export function hasMatch(s: ParseSession, q: string): boolean {
  return s.sources.some((src) => src.groups.some((g) => g.items.some((it) => visibleLeaves(it, q).length > 0)));
}

// 两个视图都一样：筛选时不理会收起状态，否则符合的条目会被藏住

export function cardRows(s: ParseSession, cols: number, q: string, collapsed: Set<string> = new Set()): Row[] {
  const rows: Row[] = [];
  const batch = s.sources.length > 1;
  for (const src of s.sources) {
    if (batch) {
      rows.push({ kind: "source", key: `s-${src.id}`, src, leaves: sourceLeaves(src, q) });
      // 批量解析时可以把某个来源的结果整块收起
      if (!q && collapsed.has(src.id)) continue;
    }
    for (const g of src.groups) {
      const leaves = groupLeaves(g, q);
      if (!leaves.length) continue;
      rows.push({ kind: "group", key: `g-${g.id}`, group: g, src, leaves });
      let buf: ParseItem[] = [];
      const flush = () => {
        for (let i = 0; i < buf.length; i += cols)
          rows.push({ kind: "cards", key: `c-${buf[i].id}`, items: buf.slice(i, i + cols) });
        buf = [];
      };
      for (const it of g.items) {
        const own = visibleLeaves(it, q);
        if (!own.length) continue;
        if (it.parts) {
          flush();
          rows.push({ kind: "parent", key: `p-${it.id}`, item: it, depth: 0, leaves: own });
          buf = own;
          flush();
        } else buf.push(it);
      }
      flush();
    }
  }
  return rows;
}

export function treeRows(s: ParseSession, collapsed: Set<string>, q: string): Row[] {
  const rows: Row[] = [];
  const batch = s.sources.length > 1;
  const closed = (id: string) => !q && collapsed.has(id);
  for (const src of s.sources) {
    if (batch) {
      rows.push({ kind: "source", key: `s-${src.id}`, src, leaves: sourceLeaves(src, q) });
      if (closed(src.id)) continue;
    }
    for (const g of src.groups) {
      const leaves = groupLeaves(g, q);
      if (!leaves.length) continue;
      rows.push({ kind: "group", key: `g-${g.id}`, group: g, src, leaves });
      if (closed(g.id)) continue;
      for (const it of g.items) {
        const own = visibleLeaves(it, q);
        if (!own.length) continue;
        if (it.parts) {
          rows.push({ kind: "parent", key: `p-${it.id}`, item: it, depth: 1, leaves: own });
          if (!closed(it.id)) for (const p of own) rows.push({ kind: "item", key: `i-${p.id}`, item: p, depth: 2 });
        } else rows.push({ kind: "item", key: `i-${it.id}`, item: it, depth: 1 });
      }
    }
  }
  return rows;
}

/** 其中可以选择的条目（去掉已失效的；有门槛的仍可选，由服务器判定） */
export function selectableIds(items: ParseItem[]): string[] {
  return items.filter(selectable).map((i) => i.id);
}

/** 三态：全选 / 部分 / 未选 */
export function triState(ids: string[], sel: ReadonlySet<string>): boolean | "mixed" {
  if (!ids.length) return false;
  let n = 0;
  for (const i of ids) if (sel.has(i)) n++;
  return n === 0 ? false : n === ids.length ? true : "mixed";
}

/** 按原有顺序列出可选择的叶子条目（Shift 连续选择用；筛选规则与两个视图一致） */
export function orderedSelectable(s: ParseSession, q: string): string[] {
  return selectableIds(s.sources.flatMap((src) => sourceLeaves(src, q)));
}

/** 条目在会话里的位置：来源、分组，以及它所属的多P稿件（条目是分P时） */
export function locate(s: ParseSession, id: string): { src: ParseSource; group: ParseGroup; parent?: ParseItem } | undefined {
  for (const src of s.sources)
    for (const group of src.groups)
      for (const it of group.items) {
        if (it.id === id) return { src, group };
        if (it.parts?.some((p) => p.id === id)) return { src, group, parent: it };
      }
  return undefined;
}

/** 卡片视图 / 树视图中包含某个条目的行号 */
export function rowIndexOf(rows: Row[], id: string): number {
  return rows.findIndex((r) => (r.kind === "cards" ? r.items.some((i) => i.id === id) : r.kind === "item" ? r.item.id === id : false));
}
