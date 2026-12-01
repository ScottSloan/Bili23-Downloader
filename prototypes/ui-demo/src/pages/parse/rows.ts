/**
 * 把会话展开成可虚拟化的行（草案 01 §7 的"平铺投影 / 树投影"，demo 里在前端计算；
 * P5 中由 core 的 `parse.session_snapshot(range)` 提供投影，前端只按区间取数）。
 */
import type { ParseGroup, ParseItem, ParseSession, ParseSource } from "../../mock/parse";

export type Row =
  | { kind: "source"; key: string; src: ParseSource }
  | { kind: "group"; key: string; group: ParseGroup; src: ParseSource }
  | { kind: "parent"; key: string; item: ParseItem; depth: number }
  | { kind: "cards"; key: string; items: ParseItem[] }
  | { kind: "item"; key: string; item: ParseItem; depth: number };

function match(it: ParseItem, q: string) {
  return !q || it.title.toLowerCase().includes(q) || String(it.order) === q;
}

export function cardRows(s: ParseSession, cols: number, q: string, collapsed: Set<string> = new Set()): Row[] {
  const rows: Row[] = [];
  const batch = s.sources.length > 1;
  for (const src of s.sources) {
    if (batch) {
      rows.push({ kind: "source", key: `s-${src.id}`, src });
      // 批量解析时可以把某个链接的结果整块收起
      if (collapsed.has(src.id)) continue;
    }
    for (const g of src.groups) {
      const items = g.items.filter((i) => match(i, q) || i.parts?.some((p) => match(p, q)));
      if (!items.length) continue;
      rows.push({ kind: "group", key: `g-${g.id}`, group: g, src });
      let buf: ParseItem[] = [];
      const flush = () => {
        for (let i = 0; i < buf.length; i += cols)
          rows.push({ kind: "cards", key: `c-${buf[i].id}`, items: buf.slice(i, i + cols) });
        buf = [];
      };
      for (const it of items) {
        if (it.parts) {
          flush();
          rows.push({ kind: "parent", key: `p-${it.id}`, item: it, depth: 0 });
          buf = it.parts.filter((p) => match(p, q) || match(it, q));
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
  for (const src of s.sources) {
    if (batch) {
      rows.push({ kind: "source", key: `s-${src.id}`, src });
      if (collapsed.has(src.id)) continue;
    }
    for (const g of src.groups) {
      const items = g.items.filter((i) => match(i, q) || i.parts?.some((p) => match(p, q)));
      if (!items.length) continue;
      rows.push({ kind: "group", key: `g-${g.id}`, group: g, src });
      if (collapsed.has(g.id)) continue;
      for (const it of items) {
        if (it.parts) {
          rows.push({ kind: "parent", key: `p-${it.id}`, item: it, depth: 1 });
          if (!collapsed.has(it.id))
            for (const p of it.parts) rows.push({ kind: "item", key: `i-${p.id}`, item: p, depth: 2 });
        } else rows.push({ kind: "item", key: `i-${it.id}`, item: it, depth: 1 });
      }
    }
  }
  return rows;
}

export function leafIdsOfItem(it: ParseItem): string[] {
  return it.parts ? it.parts.map((p) => p.id) : [it.id];
}

export function leafIdsOfGroup(g: ParseGroup): string[] {
  return g.items.flatMap(leafIdsOfItem);
}

export function leafIdsOfSource(src: ParseSource): string[] {
  return src.groups.flatMap(leafIdsOfGroup);
}

export function selectableIds(ids: string[], s: ParseSession): string[] {
  const ok = new Set<string>();
  for (const src of s.sources)
    for (const g of src.groups)
      for (const it of g.items) for (const l of it.parts ?? [it]) if (l.access === "ok") ok.add(l.id);
  return ids.filter((i) => ok.has(i));
}

/** 三态：全选 / 部分 / 未选 */
export function triState(ids: string[], sel: Set<string>): boolean | "mixed" {
  if (!ids.length) return false;
  let n = 0;
  for (const i of ids) if (sel.has(i)) n++;
  return n === 0 ? false : n === ids.length ? true : "mixed";
}

/** 按显示顺序列出可选择的叶子条目（Shift 连续选择用；筛选规则与卡片视图一致） */
export function orderedSelectable(s: ParseSession, q: string): string[] {
  const out: string[] = [];
  for (const src of s.sources)
    for (const g of src.groups)
      for (const it of g.items) {
        if (!(match(it, q) || it.parts?.some((p) => match(p, q)))) continue;
        const list = it.parts ? it.parts.filter((p) => match(p, q) || match(it, q)) : [it];
        for (const l of list) if (l.access === "ok") out.push(l.id);
      }
  return out;
}

/** 卡片视图 / 树视图中包含某个条目的行号 */
export function rowIndexOf(rows: Row[], id: string): number {
  return rows.findIndex((r) => (r.kind === "cards" ? r.items.some((i) => i.id === id) : r.kind === "item" ? r.item.id === id : false));
}
