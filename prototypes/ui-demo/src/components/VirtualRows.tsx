/**
 * 带"分组标题吸顶"的虚拟列表（TanStack Virtual）。
 * 做法：rangeExtractor 总是把当前所在分组的标题行放进渲染范围，并用 position: sticky 固定在顶部。
 */
import { useCallback, useEffect, useMemo, useRef } from "react";
import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";

interface Props<R> {
  rows: R[];
  rowKey: (r: R) => string;
  estimate: (r: R) => number;
  isSticky: (r: R) => boolean;
  render: (r: R, opts: { stuck: boolean }) => React.ReactNode;
  padding?: number;
  className?: string;
  onScrollEl?: (el: HTMLDivElement | null) => void;
  /** 改变时重新测量（例如列数变化） */
  measureKey?: string | number;
  /** 滚动到某一行（nonce 变化时执行；只在该行不完整可见时滚动） */
  scrollTo?: { index: number; nonce: number } | null;
}

export function VirtualRows<R>({ rows, rowKey, estimate, isSticky, render, padding = 16, className, onScrollEl, measureKey, scrollTo }: Props<R>) {
  const ref = useRef<HTMLDivElement>(null);
  const stickyIndexes = useMemo(() => rows.flatMap((r, i) => (isSticky(r) ? [i] : [])), [rows, isSticky]);
  const activeSticky = useRef(0);

  const rangeExtractor = useCallback(
    (range: Range) => {
      activeSticky.current = [...stickyIndexes].reverse().find((i) => range.startIndex >= i) ?? -1;
      const next = new Set([...(activeSticky.current >= 0 ? [activeSticky.current] : []), ...defaultRangeExtractor(range)]);
      return [...next].sort((a, b) => a - b);
    },
    [stickyIndexes],
  );

  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => ref.current,
    estimateSize: (i) => estimate(rows[i]),
    getItemKey: (i) => rowKey(rows[i]),
    overscan: 6,
    rangeExtractor,
    paddingStart: padding,
    paddingEnd: padding + 8,
  });

  useEffect(() => {
    v.measure();
  }, [measureKey, v]);

  useEffect(() => onScrollEl?.(ref.current), [onScrollEl]);

  useEffect(() => {
    if (scrollTo && scrollTo.index >= 0) v.scrollToIndex(scrollTo.index, { align: "auto" });
    // 只在 nonce 变化时滚动
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scrollTo?.nonce, scrollTo?.index]);

  return (
    <div ref={ref} className={className} style={{ overflow: "auto", height: "100%", contain: "strict" }}>
      <div style={{ height: v.getTotalSize(), position: "relative", width: "100%" }}>
        {v.getVirtualItems().map((vi) => {
          const r = rows[vi.index];
          const sticky = isSticky(r);
          const stuck = sticky && activeSticky.current === vi.index;
          return (
            <div
              key={vi.key}
              data-index={vi.index}
              style={
                stuck
                  ? { position: "sticky", top: 0, zIndex: 2, height: vi.size, padding: `0 ${padding}px` }
                  : { position: "absolute", top: 0, left: 0, width: "100%", height: vi.size, transform: `translateY(${vi.start}px)`, padding: `0 ${padding}px` }
              }
            >
              {render(r, { stuck })}
            </div>
          );
        })}
      </div>
    </div>
  );
}
