/**
 * 选择表达式（语法见草案 01 §6）：由 core 的 `selection.resolve` 按已加载的节点展开，前端不实现语义（ADR-008）。
 */
import { useEffect, useState } from "react";
import { selection } from "../../core/api";
import { errorText } from "../../core/errors";
import { tr } from "../../i18n";

/** 对话框里列出的常用写法 */
export const EXPR_HINTS = [
  { expr: "1,3-5,8-", desc: tr`按序号` },
  { expr: "!3", desc: tr`排除第 3 项` },
  { expr: "main", desc: tr`只要正片` },
  { expr: 'section:"PV"', desc: tr`只要 PV 分组` },
  { expr: "available", desc: tr`只要能下载的` },
  { expr: "not-in-library", desc: tr`只要未下载的` },
];

export interface ExprResult {
  ids: Set<string>;
  error?: string;
  /** 涉及还没加载的页（`all` 子句）：只按已加载的部分选中 */
  needsLoading?: boolean;
  /** 查不了媒体库，`not-in-library` 没有过滤 */
  libraryUnavailable?: boolean;
}

export async function resolveExpr(sessionId: string, expr: string): Promise<ExprResult> {
  if (!expr.trim()) return { ids: new Set() };
  try {
    const r = await selection.resolve(sessionId, expr);
    return { ids: new Set(r.node_ids), needsLoading: r.needs_loading.length > 0, libraryUnavailable: r.library_unavailable };
  } catch (e) {
    return { ids: new Set(), error: errorText(e) };
  }
}

/** 输入过程中的预览：停顿 200ms 后让 core 展开一次 */
export function useResolvedExpr(sessionId: string, expr: string): ExprResult | null {
  const [r, setR] = useState<ExprResult | null>(null);
  useEffect(() => {
    let alive = true;
    const t = setTimeout(() => void resolveExpr(sessionId, expr).then((x) => alive && setR(x)), 200);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [sessionId, expr]);
  return expr.trim() ? r : { ids: new Set() };
}
