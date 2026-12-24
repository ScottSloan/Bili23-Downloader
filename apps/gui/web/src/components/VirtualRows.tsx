/**
 * 带"分组标题吸顶"的虚拟列表（TanStack Virtual）。
 * 做法：rangeExtractor 总是把当前所在分组的标题行放进渲染范围，并用 position: sticky 固定在顶部。
 */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";
import { PAGE_PAD, SCROLL_PAD_RIGHT } from "./PageTitle";

interface Props<R> {
  rows: R[];
  rowKey: (r: R) => string;
  estimate: (r: R) => number;
  isSticky: (r: R) => boolean;
  /** 新的一段从这一行开始（批量解析里的来源行）：滚到它时，上一段的标题不再吸在顶部盖住它 */
  isBoundary?: (r: R) => boolean;
  /** stuck：这一行吸在顶部并且压住了下面的内容（只有这时才需要画分隔线、阴影） */
  render: (r: R, opts: { stuck: boolean }) => React.ReactNode;
  className?: string;
  onScrollEl?: (el: HTMLDivElement | null) => void;
  /** 屏幕外上下各多渲染几行；行越高、内容越重就应当越少 */
  overscan?: number;
  /** 改变时重新测量（例如列数变化） */
  measureKey?: string | number;
  /** 滚动到某一行（同一个 scrollKey 下每个 nonce 只执行一次；只在该行不完整可见时滚动；index 为 -1 时等它出现） */
  scrollTo?: { index: number; nonce: number } | null;
  /**
   * 滚动位置按这个键分别记住（例如"解析标签 id + 视图"）：键变化时恢复该键上次的位置，没有记录则回到顶部。
   * 不传时不记忆。
   */
  scrollKey?: string;
  /** 筛选、排序等条件：换了条件就是另一份列表，从头看起；换回原来的条件时回到原来的位置 */
  condition?: string;
}

/** 各列表的滚动位置（只在本次运行中保留） */
const savedScroll = new Map<string, number>();
/** 各列表最近一次执行过的 scrollTo：列表重新挂载时恢复滚动位置，不再跳去定位条目 */
const doneNonce = new Map<string, number>();

const ROW_PAD = `0 ${SCROLL_PAD_RIGHT}px 0 ${PAGE_PAD.x}px`;

export function VirtualRows<R>({ rows, rowKey, estimate, isSticky, isBoundary, render, className, onScrollEl, overscan = 6, measureKey, scrollTo, scrollKey, condition = "" }: Props<R>) {
  const ref = useRef<HTMLDivElement>(null);
  const posKey = scrollKey === undefined ? undefined : `${scrollKey}|${condition}`;
  const stickyIndexes = useMemo(() => rows.flatMap((r, i) => (isSticky(r) ? [i] : [])), [rows, isSticky]);
  const activeSticky = useRef(0);

  const rangeExtractor = useCallback(
    (range: Range) => {
      const top = [...stickyIndexes].reverse().find((i) => range.startIndex >= i) ?? -1;
      const passed = isBoundary && rows.slice(top + 1, range.startIndex + 1).some(isBoundary);
      activeSticky.current = passed ? -1 : top;
      const next = new Set([...(activeSticky.current >= 0 ? [activeSticky.current] : []), ...defaultRangeExtractor(range)]);
      return [...next].sort((a, b) => a - b);
    },
    [stickyIndexes, rows, isBoundary],
  );

  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => ref.current,
    estimateSize: (i) => estimate(rows[i]),
    getItemKey: (i) => rowKey(rows[i]),
    overscan,
    rangeExtractor,
    // 顶部不另外留白：第一行总是分组标题，或者自己带上边距的来源行
    paddingEnd: 24,
    // 滚动到某一行时让开吸顶的标题，不被它盖住
    scrollPaddingStart: stickyIndexes.length ? estimate(rows[stickyIndexes[0]]) : 0,
    scrollPaddingEnd: 16,
  });

  useEffect(() => {
    v.measure();
  }, [measureKey, v]);

  useEffect(() => onScrollEl?.(ref.current), [onScrollEl]);

  // 切换到另一个键（例如另一个解析标签）或另一组条件时，恢复它自己的滚动位置
  useLayoutEffect(() => {
    if (posKey === undefined) return;
    const el = ref.current;
    if (el) el.scrollTop = savedScroll.get(posKey) ?? 0;
  }, [posKey]);

  const target = scrollTo && scrollTo.index >= 0 ? scrollTo : null;
  useEffect(() => {
    if (!target) return;
    if (scrollKey !== undefined) {
      if (doneNonce.get(scrollKey) === target.nonce) return;
      doneNonce.set(scrollKey, target.nonce);
    }
    v.scrollToIndex(target.index, { align: "auto" });
    // 只看 nonce：行号会随筛选、收起变化，那时不应该再滚动
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target?.nonce]);

  return (
    <div
      ref={ref}
      className={className}
      // scrollbarGutter：条目少、没有滚动条时也留出它的宽度，列表视图的表头与各行始终对齐
      style={{ overflow: "auto", height: "100%", contain: "strict", scrollbarGutter: "stable" }}
      onScroll={posKey === undefined ? undefined : (e) => savedScroll.set(posKey, e.currentTarget.scrollTop)}
    >
      <div style={{ height: v.getTotalSize(), position: "relative", width: "100%" }}>
        {v.getVirtualItems().map((vi) => {
          const r = rows[vi.index];
          const pinned = isSticky(r) && activeSticky.current === vi.index;
          return (
            <div
              key={vi.key}
              data-index={vi.index}
              style={
                pinned
                  ? // 上移 1px：显示器缩放比例不是整数时，容器上沿与吸顶行之间会有不到一个像素的缝，漏出下面的内容；
                    // 底色铺满整行，两侧留白里也不露出卡片的阴影
                    { position: "sticky", top: -1, zIndex: 2, height: vi.size, padding: ROW_PAD, background: "var(--b23-canvas)" }
                  : { position: "absolute", top: 0, left: 0, width: "100%", height: vi.size, contain: "layout style", transform: `translateY(${vi.start}px)`, padding: ROW_PAD }
              }
            >
              {render(r, { stuck: pinned && (v.scrollOffset ?? 0) > vi.start })}
            </div>
          );
        })}
      </div>
    </div>
  );
}
