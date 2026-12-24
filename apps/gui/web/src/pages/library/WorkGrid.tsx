/**
 * 作品的两种视图：海报墙与列表，都只渲染看得见的行。作品一页一页取，还没有取到的位置先显示占位。
 *
 * 看得见的作品停留片刻后请 core 检查一下文件（"按需检查"，10 分钟内检查过的不重复检查，草案 03 §4）。
 */
import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Checkbox, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { useVirtualizer } from "@tanstack/react-virtual";
import { library as libApi } from "../../core/api";
import type { LibraryWork } from "../../core/types.gen";
import { PAGE_PAD, SCROLL_PAD_RIGHT } from "../../components/PageTitle";
import { PosterCover } from "../../components/PosterCover";
import { isSelected, selectedCount, useLibrary } from "../../store/library";
import { fmtTime, fmtWhen } from "../../util/format";
import { countLabel, WorkBadge, workLabel } from "./labels";
import { tr } from "../../i18n";

const POSTER_MIN = 150;
const GAP = 16;
/** 海报下面的标题、说明，加上与下一排的间距 */
const TEXT = 66;
const LIST_ROW = 60;
const LIST_COLUMNS = "32px minmax(0,1fr) 84px minmax(0,150px) 92px 132px";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%", minHeight: 0 },
  scroll: { flex: 1, overflow: "auto", contain: "strict", scrollbarGutter: "stable" },
  row: { position: "absolute", top: 0, left: 0, width: "100%", contain: "layout style" },
  posters: { display: "grid", gap: `${GAP}px` },
  card: {
    position: "relative",
    minWidth: 0,
    ":hover .b23-pick": { opacity: 1 },
    ":focus-within .b23-pick": { opacity: 1 },
  },
  open: {
    display: "block",
    width: "100%",
    padding: 0,
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    textAlign: "left",
    cursor: "pointer",
    borderRadius: "var(--b23-r-l)",
    ":hover .b23-poster": { transform: "translateY(-3px)" },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "3px" },
  },
  img: {
    position: "relative",
    aspectRatio: "3 / 4",
    borderRadius: "var(--b23-r-l)",
    overflow: "hidden",
    boxShadow: "var(--b23-shadow)",
    transitionProperty: "transform",
    transitionDuration: "150ms",
  },
  imgOn: { outline: "2px solid var(--b23-brand-fg)", outlineOffset: "1px" },
  title: { marginTop: "6px", fontSize: tokens.fontSizeBase300, lineHeight: "20px", fontWeight: tokens.fontWeightSemibold, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  muted: { fontSize: tokens.fontSizeBase200, lineHeight: "16px", color: tokens.colorNeutralForeground3, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  state: { position: "absolute", top: "8px", right: "8px", display: "grid" },
  // 复选框压在海报上：垫一块底色，深浅封面上都看得清；平时隐藏，悬停、聚焦或正在选择时出现
  pick: {
    position: "absolute",
    top: "6px",
    left: "6px",
    borderRadius: "var(--b23-r-m)",
    background: "var(--b23-card)",
    boxShadow: tokens.shadow4,
    opacity: 0,
    transitionProperty: "opacity",
    transitionDuration: "100ms",
    "& .fui-Checkbox__indicator": { margin: "5px" },
  },
  pickOn: { opacity: 1 },
  head: {
    display: "grid",
    gridTemplateColumns: LIST_COLUMNS,
    gap: "10px",
    padding: `0 ${PAGE_PAD.x + 10}px 6px`,
    fontSize: tokens.fontSizeBase200,
    color: tokens.colorNeutralForeground3,
  },
  line: {
    display: "grid",
    gridTemplateColumns: LIST_COLUMNS,
    gap: "10px",
    alignItems: "center",
    height: `${LIST_ROW - 4}px`,
    padding: "0 10px",
    borderRadius: "var(--b23-r-m)",
    background: "var(--b23-card)",
    cursor: "pointer",
    ":hover": { background: "var(--b23-card-hover)" },
  },
  lineOn: { background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  lineHead: { display: "flex", alignItems: "center", gap: "10px", minWidth: 0 },
  thumb: { width: "33px", height: "44px", borderRadius: "var(--b23-r-s)", overflow: "hidden", flexShrink: 0 },
  lineTitle: {
    minWidth: 0,
    padding: 0,
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase300,
    fontWeight: tokens.fontWeightSemibold,
    textAlign: "left",
    cursor: "pointer",
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    borderRadius: "var(--b23-r-s)",
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "2px" },
  },
});

interface ItemProps {
  w: LibraryWork | undefined;
  selected: boolean;
  /** 已经选了别的：复选框一直显示 */
  selecting: boolean;
  onOpen: (w: LibraryWork) => void;
  focusTarget: object;
}

const toggle = (w: LibraryWork, on: boolean) => useLibrary.getState().toggle([w.work_id], on);

const PosterCard = memo(function PosterCard({ w, selected, selecting, onOpen, focusTarget }: ItemProps) {
  const s = useStyles();
  if (!w)
    return (
      <div className={s.card}>
        <div className={s.img}>
          <PosterCover />
        </div>
      </div>
    );
  return (
    <div className={s.card}>
      <button
        type="button"
        className={s.open}
        // Ctrl + 点击切换勾选，和下载页一样
        onClick={(e) => (e.ctrlKey || e.metaKey ? toggle(w, !selected) : onOpen(w))}
        {...focusTarget}
      >
        <div className={mergeClasses("b23-poster", s.img, selected && s.imgOn)}>
          <PosterCover url={w.cover} dim={w.status === "unreachable"} />
          <span className={s.state}>
            <WorkBadge w={w} />
          </span>
        </div>
        <div className={s.title} title={w.title}>
          {w.title}
        </div>
        <div className={s.muted}>{[countLabel(w) ?? workLabel(w), w.uploader || fmtWhen(w.last_added_at_ms)].join(" · ")}</div>
      </button>
      <span className={mergeClasses("b23-pick", s.pick, (selected || selecting) && s.pickOn)}>
        <Checkbox checked={selected} onChange={(_, d) => toggle(w, !!d.checked)} aria-label={tr`选择：${w.title}`} />
      </span>
    </div>
  );
});

const ListLine = memo(function ListLine({ w, selected, onOpen, focusTarget }: ItemProps) {
  const s = useStyles();
  if (!w) return <div className={s.line} />;
  return (
    <div
      className={mergeClasses(s.line, selected && s.lineOn)}
      onClick={(e) => {
        const el = e.target as HTMLElement;
        if (el.closest("input, label")) return;
        if (e.ctrlKey || e.metaKey) toggle(w, !selected);
        else onOpen(w);
      }}
    >
      <Checkbox checked={selected} onChange={(_, d) => toggle(w, !!d.checked)} aria-label={tr`选择：${w.title}`} />
      <span className={s.lineHead}>
        <span className={s.thumb}>
          <PosterCover url={w.cover} dim={w.status === "unreachable"} />
        </span>
        <button type="button" className={s.lineTitle} title={w.title} {...focusTarget}>
          {w.title}
        </button>
        <WorkBadge w={w} />
      </span>
      <span className={s.muted}>{workLabel(w)}</span>
      <span className={s.muted} title={w.uploader}>
        {w.uploader}
      </span>
      <span className={s.muted}>{countLabel(w)}</span>
      <span className={s.muted}>{fmtTime(w.last_added_at_ms)}</span>
    </div>
  );
});

/** 滚动位置：换到别的页面再回来时恢复 */
let saved = { key: "", top: 0 };

export function WorkGrid({ view, onOpen, focusTarget }: { view: "wall" | "list"; onOpen: (w: LibraryWork) => void; focusTarget: object }) {
  const s = useStyles();
  const works = useLibrary((x) => x.works);
  const selection = useLibrary((x) => x.selection);
  const query = useLibrary((x) => x.query);
  const scroller = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth - PAGE_PAD.x - SCROLL_PAD_RIGHT);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const wall = view === "wall";
  const cols = wall ? Math.max(1, Math.floor((width + GAP) / (POSTER_MIN + GAP))) : 1;
  const rowHeight = wall ? Math.round((((width - GAP * (cols - 1)) / cols) * 4) / 3) + TEXT : LIST_ROW;
  const rows = width > 0 ? Math.ceil(works.length / cols) : 0;
  const v = useVirtualizer({
    count: rows,
    getScrollElement: () => scroller.current,
    estimateSize: () => rowHeight,
    overscan: wall ? 2 : 6,
    // 悬停的海报上移 3px，加上选中的描边，留够不被裁掉的位置
    paddingStart: 6,
    paddingEnd: 20,
  });
  useLayoutEffect(() => v.measure(), [rowHeight, v]);

  // 换了条件或视图就是另一份列表，从头看起；从别的页面回来时回到原来的位置
  const key = JSON.stringify([view, query]);
  const ready = rows > 0;
  useLayoutEffect(() => {
    if (ready && scroller.current) scroller.current.scrollTop = saved.key === key ? saved.top : 0;
  }, [key, ready]);

  const shown = v.getVirtualItems();
  const from = (shown[0]?.index ?? 0) * cols;
  const to = Math.min(works.length, ((shown.at(-1)?.index ?? -1) + 1) * cols) - 1;
  // 换了条件、数据重读之后位置可能没有变，缺的页照样要取；已经在取的不会重复
  useEffect(() => {
    if (to >= from) useLibrary.getState().show(from, to);
  }, [from, to, works]);

  // 停下来半秒后检查看得见的作品；core 会跳过刚检查过的文件。
  // 看的是有哪些作品而不是位置：换了条件、页刚取到、前面的移除后补上来的，都要检查
  const seen = works
    .slice(from, to + 1)
    .flatMap((w) => (w ? [w.work_id] : []))
    .join("\n");
  useEffect(() => {
    if (!seen) return;
    const id = setTimeout(() => {
      if (useLibrary.getState().op) return;
      const ids = seen.split("\n");
      void libApi
        .select({ select: "works", work_ids: ids })
        .then((item_ids) => libApi.check({ scope: "items", item_ids }))
        .catch((e: unknown) => console.warn("检查看得见的条目失败", e));
    }, 500);
    return () => clearTimeout(id);
  }, [seen]);

  const selecting = selectedCount(selection, works.length) > 0;
  const Item = wall ? PosterCard : ListLine;
  const item = useCallback(
    (i: number) => {
      const w = works[i];
      return <Item key={w?.work_id ?? i} w={w} selected={!!w && isSelected(selection, w.work_id)} selecting={selecting} onOpen={onOpen} focusTarget={focusTarget} />;
    },
    [Item, works, selection, selecting, onOpen, focusTarget],
  );

  return (
    <div className={s.root}>
      {!wall && (
        <div className={s.head} aria-hidden>
          <span />
          <span>{tr`标题`}</span>
          <span>{tr`类型`}</span>
          <span>{tr`UP 主`}</span>
          <span>{tr`数量`}</span>
          <span>{tr`加入时间`}</span>
        </div>
      )}
      <div ref={scroller} className={s.scroll} data-library-scroll onScroll={(e) => (saved = { key, top: e.currentTarget.scrollTop })}>
        <div style={{ height: v.getTotalSize(), position: "relative" }}>
          {shown.map((r) => (
            <div key={r.key} className={s.row} style={{ height: r.size, transform: `translateY(${r.start}px)`, padding: `0 ${SCROLL_PAD_RIGHT}px 0 ${PAGE_PAD.x}px` }}>
              {wall ? (
                <div className={s.posters} style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
                  {Array.from({ length: Math.min(cols, works.length - r.index * cols) }, (_, i) => item(r.index * cols + i))}
                </div>
              ) : (
                item(r.index)
              )}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
