/**
 * 带"分组标题吸顶"的虚拟列表（TanStack Virtual）。
 * 做法：rangeExtractor 总是把当前所在分组的标题行放进渲染范围，并用 position: sticky 固定在顶部。
 */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from "react";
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
  /**
   * 滚动位置按这个键分别记住（例如"解析标签 id + 视图"）：键变化时恢复该键上次的位置，没有记录则回到顶部。
   * 不传时不记忆。
   */
  scrollKey?: string;
}

/** 各列表的滚动位置（只在本次运行中保留） */
const savedScroll = new Map<string, number>();

export function VirtualRows<R>({ rows, rowKey, estimate, isSticky, render, padding = 16, className, onScrollEl, measureKey, scrollTo, scrollKey }: Props<R>) {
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

  // 切换到另一个键（例如另一个解析标签）时恢复它自己的滚动位置
  useLayoutEffect(() => {
    if (scrollKey === undefined) return;
    const el = ref.current;
    if (el) el.scrollTop = savedScroll.get(scrollKey) ?? 0;
  }, [scrollKey]);

  useEffect(() => {
    if (scrollTo && scrollTo.index >= 0) v.scrollToIndex(scrollTo.index, { align: "auto" });
    // 只在 nonce 变化时滚动（切回某个标签时不要再次跳到定位条目，而是保留它自己的滚动位置）
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scrollTo?.nonce]);

  return (
    <div
      ref={ref}
      className={className}
      style={{ overflow: "auto", height: "100%", contain: "strict" }}
      onScroll={scrollKey === undefined ? undefined : (e) => savedScroll.set(scrollKey, e.currentTarget.scrollTop)}
    >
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
