/**
 * 解析页：多标签（每个标签一个解析会话，新解析不覆盖旧结果，草案 01）。
 * 结构：标签条 → 会话头（左侧来源摘要；右侧选择、筛选、视图切换，都只有图标）
 *       → 结果（卡片 / 树）+ 下载选项面板 → 底部 Dock（已选汇总、Ctrl+Enter 下载）。
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import {
  Badge,
  Button,
  Link,
  Menu,
  MenuItem,
  MenuDivider,
  MenuList,
  MenuPopover,
  MenuTrigger,
  Skeleton,
  Spinner,
  SkeletonItem,
  Text,
  Toast,
  ToastTitle,
  ToastTrigger,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
  useToastController,
} from "@fluentui/react-components";
import {
  Add16Regular,
  ArrowDownload16Filled,
  CheckmarkCircle16Filled,
  ErrorCircle16Filled,
  LinkMultiple16Regular,
  MoreHorizontal16Regular,
  Checkmark16Regular,
  MoviesAndTv16Regular,
  Person16Regular,
  Stack16Regular,
  Star16Regular,
  Video16Regular,
  VideoClipMultiple16Regular,
  ArrowDownload20Filled,
  ArrowRight20Filled,
  Dismiss12Regular,
  Filter20Regular,
  Grid20Regular,
  Options20Regular,
  Code20Regular,
  SelectAllOn20Regular,
  TextBulletListTree20Regular,
} from "@fluentui/react-icons";
import { AnimatePresence, LayoutGroup, motion } from "motion/react";
import {
  DndContext,
  DragOverlay,
  PointerSensor,
  closestCenter,
  getClientRect,
  useSensor,
  useSensors,
  type DragEndEvent,
  type DragMoveEvent,
  type DragOverEvent,
} from "@dnd-kit/core";
import { SortableContext, useSortable } from "@dnd-kit/sortable";
import { useDownloads, useParse, useUi, type ViewMode } from "../../store";
import { useEffective } from "../../theme/context";
import { getDirection } from "../../theme/directions";
import { leaves, type ParseItem, type ParseSession } from "../../mock/parse";
import { Cover } from "../../components/Cover";
import { enter, exit, layoutSpring } from "../../theme/motion";
import { CardView, TreeView, type PickMods } from "./Views";
import { orderedSelectable } from "./rows";
import type { MarqueePhase } from "../../components/marquee";
import { DownloadOptionsDialog, useDownloadOptions, useOptionChips } from "./DownloadOptionsDialog";
import { DuplicateDialog, buildCases, type DupCase } from "./DuplicateDialog";
import { EXPR_HINTS, resolveExpr } from "./selectExpr";
import { TOASTER_ID } from "../../components/toaster";
import { ExpandBox } from "../../components/ExpandBox";
import { StartSections } from "./StartSections";
import { ExprDialog } from "./ExprDialog";
import { AppMark } from "../../components/AppMark";
import { zhDndA11y } from "../../components/dndA11y";
import { flyToDownloads } from "../../components/fly";

/** 标签的基准宽度：随窗口变化，最大 200px */
const TAB_W = "clamp(120px, 15%, 200px)";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%", minHeight: 0 },
  tabs: {
    display: "flex",
    alignItems: "flex-end",
    gap: "2px",
    padding: "8px 12px 0",
    borderBottom: "1px solid var(--b23-stroke)",
    // 不出现滚动条：标签多了就一起变窄
    overflow: "hidden",
    flexShrink: 0,
  },
  tab: {
    position: "relative",
    display: "flex",
    alignItems: "center",
    gap: "8px",
    height: "36px",
    padding: "0 6px 0 10px",
    // 所有标签等宽，宽度随窗口变化（标签栏宽度的 15%，介于 120～200px）；放不下时一起按比例缩小，
    // 极多时只剩状态图标（标题、关闭按钮被裁掉），从右侧菜单切换
    flex: `0 1 ${TAB_W}`,
    minWidth: "32px",
    overflow: "hidden",
    border: "none",
    background: "transparent",
    color: tokens.colorNeutralForeground2,
    cursor: "pointer",
    borderRadius: "var(--b23-r-m) var(--b23-r-m) 0 0",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase300,
    textAlign: "left",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  tabOn: {
    color: tokens.colorNeutralForeground1,
    background: "var(--b23-card)",
    ":hover": { background: "var(--b23-card)" },
    // 当前标签平时和其他标签一样宽；标签多到一起变窄时，它不跟着缩，保持完整宽度，标题看得全
    flex: `0 0 ${TAB_W}`,
    fontWeight: tokens.fontWeightSemibold,
  },
  // 拖动标签时跟随指针的副本
  tabGhost: { width: "160px", boxShadow: "0 8px 20px rgba(0,0,0,.3)", borderRadius: "var(--b23-r-m)", cursor: "grabbing" },
  tabLine: { position: "absolute", left: "10px", right: "10px", bottom: 0, height: "3px", borderRadius: "3px 3px 0 0", background: "var(--b23-brand)" },
  tabTitle: { flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  tabIcon: { width: "16px", height: "16px", display: "grid", placeItems: "center", flexShrink: 0 },
  tabClose: { width: "20px", height: "20px", flexShrink: 0, display: "grid", placeItems: "center", borderRadius: "4px", ":hover": { background: tokens.colorSubtleBackgroundPressed } },
  head: { display: "flex", alignItems: "center", gap: "14px", padding: "14px 16px 10px", flexShrink: 0 },
  headCover: { width: "112px", height: "63px", borderRadius: "var(--b23-r-m)", overflow: "hidden", flexShrink: 0, boxShadow: "var(--b23-shadow)" },
  headTitle: { fontSize: tokens.fontSizeBase500, fontWeight: tokens.fontWeightSemibold, lineHeight: "26px" },
  // 会话头右侧：选择、筛选、视图切换（都只有图标）
  actions: { marginLeft: "auto", display: "flex", alignItems: "center", gap: "4px", flexShrink: 0, alignSelf: "flex-end" },
  meta: { display: "flex", alignItems: "center", gap: "8px", color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200, flexWrap: "wrap" },
  // 视图切换：只有图标的分段按钮组
  seg: {
    display: "inline-flex",
    padding: "2px",
    gap: "2px",
    borderRadius: "var(--b23-r-m)",
    border: "1px solid var(--b23-stroke)",
    background: "var(--b23-inset)",
  },
  segBtn: {
    width: "30px",
    height: "24px",
    display: "grid",
    placeItems: "center",
    border: "none",
    borderRadius: "calc(var(--b23-r-m) - 2px)",
    background: "transparent",
    color: tokens.colorNeutralForeground3,
    cursor: "pointer",
    ":hover": { color: tokens.colorNeutralForeground1, background: tokens.colorSubtleBackgroundHover },
  },
  segOn: {
    background: "var(--b23-card)",
    color: "var(--b23-brand)",
    boxShadow: tokens.shadow2,
    ":hover": { background: "var(--b23-card)", color: "var(--b23-brand)" },
  },
  toolbar: { display: "flex", alignItems: "center", gap: "8px", padding: "0 16px 8px", flexShrink: 0, flexWrap: "wrap" },
  body: { flex: 1, minHeight: 0, display: "flex" },
  results: { flex: 1, minWidth: 0, position: "relative" },
  viewLayer: { position: "absolute", inset: 0 },
  dock: {
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: "10px 16px",
    borderTop: "1px solid var(--b23-stroke)",
    background: "var(--b23-card)",
    flexShrink: 0,
  },
  chips: {
    display: "flex",
    gap: "6px",
    flex: 1,
    minWidth: 0,
    overflow: "hidden",
    alignItems: "center",
    border: "none",
    background: "transparent",
    padding: "4px 6px",
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    color: "inherit",
    fontFamily: "inherit",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  // 新标签页（起始页）：上方是链接框，下方是"我的收藏"与"最近解析"；内容多时整页滚动
  empty: { flex: 1, minHeight: 0, overflowY: "auto", display: "grid", justifyItems: "center", alignContent: "start", gap: "36px", padding: "clamp(24px, 7vh, 72px) 24px 48px" },
  emptyBox: { width: "min(680px, 100%)", display: "grid", gap: "24px", justifyItems: "center" },
  // 新标签页的链接框：圆角大框，右下角一个圆形"解析"按钮；内容多行时整体长高
  linkBox: {
    width: "100%",
    display: "flex",
    alignItems: "flex-end",
    gap: "10px",
    padding: "10px 10px 10px 18px",
    borderRadius: "16px",
    border: "1px solid var(--b23-stroke)",
    background: "var(--b23-card)",
    boxShadow: "var(--b23-shadow)",
    transitionProperty: "border-color, box-shadow",
    transitionDuration: tokens.durationFast,
    ":focus-within": { border: "1px solid var(--b23-brand)", boxShadow: "0 0 0 3px color-mix(in srgb, var(--b23-brand) 18%, transparent)" },
  },
  linkArea: {
    flex: 1,
    minWidth: 0,
    border: "none",
    outline: "none",
    background: "transparent",
    resize: "none",
    color: tokens.colorNeutralForeground1,
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase300,
    lineHeight: "22px",
    padding: "5px 0",
    whiteSpace: "pre",
    overflowX: "hidden",
    "::placeholder": { color: tokens.colorNeutralForeground4 },
  },
  linkGo: {
    width: "32px",
    height: "32px",
    flexShrink: 0,
    display: "grid",
    placeItems: "center",
    border: "none",
    borderRadius: "999px",
    background: "var(--b23-brand)",
    color: "#fff",
    cursor: "pointer",
    ":hover": { filter: "brightness(1.08)" },
    ":disabled": { background: tokens.colorNeutralBackground5, color: tokens.colorNeutralForegroundDisabled, cursor: "default", filter: "none" },
  },
  kbd: { fontSize: "11px", opacity: 0.75, marginLeft: "6px", fontWeight: 400 },
});

/**
 * 新标签页：应用标志 + 一个会长高的链接输入框（参考 cite-me 的输入框）。
 * Enter 解析，Shift+Enter 换行；默认一行，多行时逐行列出所有链接，作为一个批量标签解析。
 */
function EmptyState() {
  const s = useStyles();
  const openUrl = useParse((x) => x.openUrl);
  const [v, setV] = useState("");
  const ta = useRef<HTMLTextAreaElement>(null);
  const lines = v.split("\n").map((x) => x.trim()).filter(Boolean);

  // 按内容自动调整高度（超过上限后在框内滚动）
  useEffect(() => {
    const el = ta.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 264)}px`;
  }, [v]);
  useEffect(() => ta.current?.focus(), []);

  const submit = () => {
    if (!lines.length) return;
    openUrl(lines.join("\n"));
    setV("");
  };

  return (
    <div className={s.empty}>
      <motion.div className={s.emptyBox} initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0, transition: enter }}>
        <AppMark size={52} />
        <div className={s.linkBox}>
          <textarea
            ref={ta}
            className={s.linkArea}
            rows={1}
            value={v}
            onChange={(e) => setV(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                submit();
              }
            }}
            placeholder="粘贴视频、番剧、合集、收藏夹或 UP 主空间的链接，也可以输入 BV 号"
            aria-label="要解析的链接，Shift+Enter 换行"
            spellCheck={false}
          />
          <Tooltip content={lines.length > 1 ? `解析 ${lines.length} 个链接（Enter）` : "解析（Enter）"} relationship="label">
            <button className={s.linkGo} disabled={!lines.length} onClick={submit}>
              <ArrowRight20Filled />
            </button>
          </Tooltip>
        </div>
      </motion.div>
      <motion.div style={{ width: "100%", display: "grid", justifyItems: "center" }} initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0, transition: { ...enter, delay: 0.06 } }}>
        <StartSections />
      </motion.div>
    </div>
  );
}

/**
 * 标签前面的状态图标（优先级从上到下）：
 * 解析中（转圈）→ 有链接解析失败（红色）→ 有条目正在下载 / 排队（下载箭头；只有排队时跳动）
 * → 可下载的条目都已下载（绿色对勾）→ 其余按来源类型显示（番剧、合集、收藏夹、批量……）。
 */
function TabStatus({ session, loading }: { session: ParseSession; loading: boolean }) {
  const s = useStyles();
  const st = useMemo(() => {
    let downloading = 0;
    let queued = 0;
    let ok = 0;
    let done = 0;
    for (const it of leaves(session)) {
      if (it.lib === "downloading") downloading++;
      else if (it.lib === "queued") queued++;
      if (it.access === "ok") {
        ok++;
        if (it.lib === "complete") done++;
      }
    }
    return { downloading, queued, allDone: ok > 0 && done === ok, failed: session.sources.filter((x) => x.state === "failed").length };
  }, [session]);

  let icon: React.ReactElement;
  let tip: string;
  if (loading) {
    icon = <Spinner size="extra-tiny" />;
    tip = "正在解析";
  } else if (st.failed) {
    icon = <ErrorCircle16Filled color={tokens.colorStatusDangerForeground1} />;
    tip = `${st.failed} 个链接解析失败`;
  } else if (st.downloading || st.queued) {
    icon = <ArrowDownload16Filled color="var(--b23-brand)" className={st.downloading ? undefined : "b23-dl-pulse"} />;
    tip = [st.downloading && `${st.downloading} 项正在下载`, st.queued && `${st.queued} 项排队中`].filter(Boolean).join("，");
  } else if (st.allDone) {
    icon = <CheckmarkCircle16Filled color={tokens.colorPaletteGreenForeground1} />;
    tip = "全部已下载";
  } else {
    const kind = session.sources.length > 1 ? "批量" : (session.sources[0]?.kindLabel ?? "");
    icon = KIND_ICON[kind] ?? <Video16Regular />;
    tip = kind || "已解析";
  }
  return (
    <Tooltip content={tip} relationship="description">
      <span className={s.tabIcon} aria-label={tip}>
        {icon}
      </span>
    </Tooltip>
  );
}

const KIND_ICON: Record<string, React.ReactElement> = {
  番剧: <MoviesAndTv16Regular />,
  合集: <Stack16Regular />,
  收藏夹: <Star16Regular />,
  多P视频: <VideoClipMultiple16Regular />,
  "UP 主投稿": <Person16Regular />,
  批量: <LinkMultiple16Regular />,
};

function LoadingSkeleton() {
  const s = useStyles();
  // 骨架与最终布局一致（借鉴竞品 C）
  return (
    <Skeleton aria-label="正在解析" style={{ padding: 16, display: "grid", gap: 14 }}>
      <div style={{ display: "flex", gap: 14, alignItems: "center" }}>
        <SkeletonItem style={{ width: 112, height: 63, borderRadius: 8 }} />
        <div style={{ flex: 1, display: "grid", gap: 8 }}>
          <SkeletonItem size={24} style={{ width: "40%" }} />
          <SkeletonItem size={12} style={{ width: "25%" }} />
        </div>
      </div>
      <div className={s.toolbar} style={{ padding: 0 }}>
        <SkeletonItem size={32} style={{ width: 160 }} />
        <SkeletonItem size={32} style={{ width: 260 }} />
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(216px, 1fr))", gap: 14 }}>
        {Array.from({ length: 8 }, (_, i) => (
          <div key={i} style={{ display: "grid", gap: 8 }}>
            <SkeletonItem style={{ aspectRatio: "16 / 9", height: "auto", borderRadius: 10 }} />
            <SkeletonItem size={16} style={{ width: "80%" }} />
          </div>
        ))}
      </div>
    </Skeleton>
  );
}

function SessionHead({ session, actions }: { session: ParseSession; actions: React.ReactNode }) {
  const s = useStyles();
  const right = <div className={s.actions}>{actions}</div>;
  if (session.sources.length > 1) {
    const failed = session.sources.filter((x) => x.state === "failed").length;
    return (
      <div className={s.head}>
        <div>
          <div className={s.headTitle}>{session.title}</div>
          <div className={s.meta}>
            <span>{session.sources.length} 个来源</span>
            {failed > 0 && (
              <Badge appearance="tint" color="danger" size="small">
                {failed} 个失败
              </Badge>
            )}
          </div>
        </div>
        {right}
      </div>
    );
  }
  const src = session.sources[0];
  return (
    <div className={s.head}>
      <div className={s.headCover}>
        <Cover seed={src.coverSeed} />
      </div>
      <div style={{ minWidth: 0 }}>
        <div className={s.headTitle}>{src.title}</div>
        <div className={s.meta}>
          <Badge appearance="filled" color="brand" size="small" shape="rounded">
            {src.kindLabel}
          </Badge>
          <span>{src.upName}</span>
        </div>
      </div>
      {right}
    </div>
  );
}

/** 不用 dnd-kit 的变换预演，顺序在拖动中直接改，位置变化交给 motion 的布局动画 */
const noPreview = () => null;

function SortableTab({ session, on, loading, onSelect, onClose, onMove }: { session: ParseSession; on: boolean; loading: boolean; onSelect: () => void; onClose: () => void; onMove: (dir: -1 | 1) => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, isDragging } = useSortable({ id: session.id });
  return (
    <motion.button
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      layout
      role="tab"
      data-tab-id={session.id}
      aria-selected={on}
      aria-roledescription="可拖动的标签"
      className={mergeClasses(s.tab, on && s.tabOn)}
      onClick={onSelect}
      onAuxClick={(e) => e.button === 1 && onClose()}
      onKeyDown={(e) => {
        // 键盘调整顺序：Ctrl+Shift+左右方向键（与浏览器移动标签的习惯一致；空格仍是切换到这个标签）
        if (e.ctrlKey && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          onMove(e.key === "ArrowLeft" ? -1 : 1);
        }
      }}
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: isDragging ? 0.4 : 1, y: 0, transition: enter }}
      exit={{ opacity: 0, scale: 0.9, transition: exit }}
      transition={layoutSpring}
      title={session.title}
    >
      <TabStatus session={session} loading={loading} />
      <span className={s.tabTitle}>{session.title}</span>
      <span
        className={s.tabClose}
        role="button"
        aria-label="关闭标签"
        onPointerDown={(e) => e.stopPropagation() /* 点关闭不触发拖动 */}
        onClick={(e) => {
          e.stopPropagation();
          onClose();
        }}
      >
        <Dismiss12Regular />
      </span>
      {on && <motion.span layoutId="tab-line" className={s.tabLine} transition={layoutSpring} />}
    </motion.button>
  );
}

export function ParsePage() {
  const s = useStyles();
  const sessions = useParse((x) => x.sessions);
  const activeId = useParse((x) => x.activeId);
  const setActive = useParse((x) => x.setActive);
  const close = useParse((x) => x.close);
  const closeTabs = useParse((x) => x.closeTabs);
  const moveTab = useParse((x) => x.moveTab);
  const [tabAnnounce, setTabAnnounce] = useState("");
  const tabSensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
  const [dragTab, setDragTab] = useState<string | null>(null);
  const dragTabSession = dragTab ? sessions.find((x) => x.id === dragTab) : undefined;
  // 拖动标签：指针越过相邻标签的中线就换位；换位后等布局稳定（约 60ms）再允许下一次
  const tabMoved = useRef(false);
  const onTabMove = (e: DragMoveEvent | DragOverEvent | DragEndEvent) => {
    if (!e.over || tabMoved.current) return;
    const a = String(e.active.id);
    const o = String(e.over.id);
    if (a === o) return;
    const ids = useParse.getState().sessions.map((x) => x.id);
    const i = ids.indexOf(a);
    const j = ids.indexOf(o);
    if (i < 0 || j < 0) return;
    const ev = e.activatorEvent as PointerEvent;
    const px = ev.clientX + e.delta.x;
    const after = px > e.over.rect.left + e.over.rect.width / 2;
    if ((j > i && !after) || (j < i && after)) return;
    tabMoved.current = true;
    moveTab(a, o);
    setTimeout(() => (tabMoved.current = false), 60);
  };
  const viewMap = useParse((x) => x.view);
  const setView = useParse((x) => x.setView);
  const selMap = useParse((x) => x.selection);
  const setSelection = useParse((x) => x.setSelection);
  const toggle = useParse((x) => x.toggle);
  const loadingIds = useParse((x) => x.loadingIds);
  const addTasks = useDownloads((x) => x.add);
  const queueItems = useParse((x) => x.queueItems);
  const pulse = useUi((x) => x.pulseDownload);
  const setPage = useUi((x) => x.setPage);
  const cardPref = useUi((x) => x.cardStyle);
  const dir = getDirection(useUi((x) => x.direction));
  // 卡片样式"跟随主题风格"时用主题的默认样式
  const overlay = (cardPref === "auto" ? dir.card : cardPref) === "overlay";
  const reduce = useEffective().reduceMotion;
  const [optsOpen, setOptsOpen] = useState(false);
  const skipOptions = useDownloadOptions((x) => x.skipNextTime);
  const [morph, setMorph] = useState(false);
  const [query, setQuery] = useState("");
  const [exprOpen, setExprOpen] = useState(false);
  const [filterOpen, setFilterOpen] = useState(false);
  const [dup, setDup] = useState<{ cases: DupCase[]; items: ParseItem[] } | null>(null);
  const dlBtn = useRef<HTMLButtonElement>(null);
  const { dispatchToast } = useToastController(TOASTER_ID);

  const session = sessions.find((x) => x.id === activeId);
  const view: ViewMode = session ? (viewMap[session.id] ?? "cards") : "cards";
  const selection = session ? (selMap[session.id] ?? new Set<string>()) : new Set<string>();
  const loading = session ? loadingIds.has(session.id) : false;
  const all = useMemo(() => (session ? [...leaves(session)] : []), [session]);
  const selectedItems = useMemo(() => all.filter((i) => selection.has(i.id)), [all, selection]);
  const onToggle = useCallback((ids: string[], on: boolean) => session && toggle(session.id, ids, on), [session, toggle]);

  // ---- 多选：普通点击只选这一项；Ctrl 切换；Shift 从锚点连续选择（Ctrl+Shift 追加）；点复选框只切换这一项 ----
  const anchor = useRef<Record<string, string>>({});
  const order = useMemo(() => (session ? orderedSelectable(session, query.toLowerCase()) : []), [session, query]);
  // 回调里读最新的选择与顺序，回调本身保持稳定（卡片是 memo 的）
  const latest = useRef({ selection, order, session });
  latest.current = { selection, order, session };
  const onPick = useCallback(
    (id: string, m: PickMods) => {
      const { selection: cur, order: ord, session: sess } = latest.current;
      if (!sess) return;
      const a = anchor.current[sess.id];
      if (m.shift && a) {
        const i = ord.indexOf(a);
        const j = ord.indexOf(id);
        if (i >= 0 && j >= 0) {
          const range = ord.slice(Math.min(i, j), Math.max(i, j) + 1);
          setSelection(sess.id, new Set(m.ctrl ? [...cur, ...range] : range));
          return;
        }
      }
      anchor.current[sess.id] = id;
      if (m.ctrl || m.toggle) {
        const next = new Set(cur);
        if (next.has(id)) next.delete(id);
        else next.add(id);
        setSelection(sess.id, next);
      } else setSelection(sess.id, new Set([id]));
    },
    [setSelection],
  );
  // 框选：开始时记下原有选择（追加模式保留它，否则清空），拖动中 = 原有 ∪ 框内
  const boxBase = useRef<Set<string>>(new Set());
  const onBox = useCallback(
    (hits: Set<string>, additive: boolean, phase: MarqueePhase) => {
      const { selection: cur, session: sess } = latest.current;
      if (!sess) return;
      if (phase === "start") boxBase.current = additive ? new Set(cur) : new Set();
      if (phase === "end") return;
      setSelection(sess.id, new Set([...boxBase.current, ...hits]));
    },
    [setSelection],
  );

  // ---- 定位：打开带"链接指向"条目的标签时滚到它；从全局搜索跳来时滚到并闪一下 ----
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  const [focus, setFocus] = useState<{ id: string; nonce: number; flash?: boolean } | null>(null);
  const shownTarget = useRef(new Set<string>());
  useEffect(() => {
    if (!session || loading) return;
    if (searchFocus?.kind === "parseItem" && searchFocus.sessionId === session.id) {
      setFocus({ id: searchFocus.itemId, nonce: Date.now(), flash: true });
      setSearchFocus(null);
      return;
    }
    if (shownTarget.current.has(session.id)) return;
    shownTarget.current.add(session.id);
    const t = all.find((i) => i.isTarget);
    setFocus(t ? { id: t.id, nonce: Date.now() } : null);
  }, [session, loading, searchFocus, setSearchFocus, all]);

  const switchView = (v: ViewMode) => {
    if (!session || v === view) return;
    // 先给当前视图的封面打上 layoutId，下一帧再切换，让共享元素过渡有起点
    // （用 flushSync 同步提交这一步，不依赖 requestAnimationFrame，后台窗口里也能切换）
    flushSync(() => setMorph(true));
    setView(session.id, v);
    setTimeout(() => setMorph(false), 650);
  };

  const commit = (items: ParseItem[]) => {
    if (!items.length || !session) return;
    if (dlBtn.current && !reduce) flyToDownloads(dlBtn.current, items.slice(0, 5).map((i) => i.coverSeed));
    addTasks(items.map((i) => ({ title: i.title, sub: session.title, kind: session.sources[0]?.kindLabel ?? "单个视频", coverSeed: i.coverSeed })));
    // 加入队列的条目在解析页上立即显示为"排队中"，之后随下载推进变为"正在下载"、"已下载"
    queueItems(session.id, items.map((i) => i.id));
    setTimeout(pulse, reduce ? 0 : 520);
    dispatchToast(
      <Toast>
        <ToastTitle
          action={
            <ToastTrigger>
              <Link onClick={() => setPage("downloads")}>查看</Link>
            </ToastTrigger>
          }
        >
          已加入下载队列：{items.length} 项
        </ToastTitle>
      </Toast>,
      { intent: "success", timeout: 3500 },
    );
  };

  // 点"下载"：先弹出下载选项（2.x 的习惯；可以设为不再弹出），确认后再查重
  const download = () => {
    if (!selectedItems.length) return;
    if (skipOptions) afterOptions();
    else setOptsOpen(true);
  };
  const afterOptions = () => {
    setOptsOpen(false);
    const cases = buildCases(selectedItems);
    if (cases.length) setDup({ cases, items: selectedItems });
    else commit(selectedItems);
  };

  // Ctrl+Enter 下载
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && selectedItems.length) {
        e.preventDefault();
        download();
      }
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  });

  const chips = useOptionChips(session?.sources[0]?.kindLabel ?? "");
  const size = selectedItems.reduce((n, i) => n + i.duration * 0.42, 0); // MB 粗估

  return (
    <div className={s.root}>
      <div className={s.tabs} role="tablist" aria-label="解析会话">
        <span aria-live="polite" style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}>
          {tabAnnounce}
        </span>
        <LayoutGroup id="tabs">
          {/* 标签可以左右拖动调整顺序（按下后移动 6px 才开始拖，单击仍是切换标签） */}
          <DndContext
            sensors={tabSensors}
            accessibility={zhDndA11y("这个标签", (id) => `"${sessions.find((x) => x.id === id)?.title ?? ""}"标签`, "按住鼠标左右拖动可以调整标签的顺序；用键盘时按 Ctrl+Shift+左右方向键移动当前标签。")}
            collisionDetection={closestCenter}
            measuring={{ droppable: { measure: (el) => getClientRect(el, { ignoreTransform: true }) } }}
            onDragStart={(e) => setDragTab(String(e.active.id))}
            onDragOver={onTabMove}
            onDragMove={onTabMove}
            onDragEnd={(e) => {
              // 松手时再判断一次：指针停下时可能正处在"等待布局稳定"的间隙里，最后一次换位还没做
              tabMoved.current = false;
              onTabMove(e);
              setDragTab(null);
            }}
            onDragCancel={() => setDragTab(null)}
          >
            <SortableContext items={sessions.map((x) => x.id)} strategy={noPreview}>
              <AnimatePresence initial={false}>
                {sessions.map((x) => (
                  <SortableTab
                    key={x.id}
                    session={x}
                    on={x.id === activeId}
                    loading={loadingIds.has(x.id)}
                    onSelect={() => setActive(x.id)}
                    onClose={() => close(x.id)}
                    onMove={(d) => {
                      const i = sessions.findIndex((y) => y.id === x.id);
                      const to = sessions[i + d];
                      if (!to) return;
                      moveTab(x.id, to.id);
                      setTabAnnounce(`"${x.title}"标签移到了第 ${i + d + 1} 个，共 ${sessions.length} 个`);
                      // 移动后焦点留在这个标签上，方便连续移动
                      setTimeout(() => document.querySelector<HTMLElement>(`[data-tab-id="${x.id}"]`)?.focus(), 0);
                    }}
                  />
                ))}
              </AnimatePresence>
            </SortableContext>
            {/* 新标签页：还没有解析内容时显示一个"新标签"，关掉它回到上一个标签 */}
            {activeId === "" && sessions.length > 0 && (
              <motion.div className={mergeClasses(s.tab, s.tabOn)} initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0, transition: enter }} role="tab" aria-selected>
                <Add16Regular style={{ flexShrink: 0 }} />
                <span className={s.tabTitle}>新标签</span>
                <span className={s.tabClose} role="button" aria-label="关闭标签" onClick={() => setActive(sessions[sessions.length - 1].id)}>
                  <Dismiss12Regular />
                </span>
                <motion.span layoutId="tab-line" className={s.tabLine} transition={layoutSpring} />
              </motion.div>
            )}
            <DragOverlay dropAnimation={null}>
              {dragTabSession ? (
                <div className={mergeClasses(s.tab, s.tabOn, s.tabGhost)}>
                  <TabStatus session={dragTabSession} loading={false} />
                  <span className={s.tabTitle}>{dragTabSession.title}</span>
                </div>
              ) : null}
            </DragOverlay>
          </DndContext>
          <Tooltip content="新标签（也可以直接在标题栏粘贴链接）" relationship="label">
            <Button appearance="subtle" size="small" icon={<Add16Regular />} onClick={() => setActive("")} style={{ marginBottom: 4, flexShrink: 0 }} />
          </Tooltip>
        </LayoutGroup>
        <div style={{ flex: "1 1 0", minWidth: 0 }} />
        {/* 标签菜单：标签变窄后标题看不全，这里列出全部标签；以及批量关闭 */}
        <Menu positioning={{ align: "end" }}>
          <MenuTrigger disableButtonEnhancement>
            <Tooltip content="标签菜单" relationship="label">
              <Button appearance="subtle" size="small" icon={<MoreHorizontal16Regular />} style={{ marginBottom: 4, flexShrink: 0 }} />
            </Tooltip>
          </MenuTrigger>
          <MenuPopover>
            <MenuList style={{ maxWidth: 360 }}>
              {/* 标签列表单独滚动（标签很多时不撑出屏幕）；打开时把当前标签滚到可见处。下面的操作项始终可见 */}
              <div
                ref={(el) => el?.querySelector<HTMLElement>("[data-active-tab]")?.scrollIntoView({ block: "nearest" })}
                style={{ maxHeight: "min(360px, calc(100vh - 300px))", overflowY: "auto", display: "grid", gap: 2 }}
              >
                {sessions.map((x) => (
                  <MenuItem
                    key={x.id}
                    data-active-tab={x.id === activeId ? "" : undefined}
                    icon={x.id === activeId ? <Checkmark16Regular /> : <span style={{ width: 16 }} />}
                    onClick={() => setActive(x.id)}
                    style={{ whiteSpace: "nowrap", flexShrink: 0 }}
                  >
                    <span style={{ display: "block", overflow: "hidden", textOverflow: "ellipsis", maxWidth: 280 }}>{x.title}</span>
                  </MenuItem>
                ))}
              </div>
              {sessions.length > 0 && <MenuDivider />}
              <MenuItem icon={<Add16Regular />} onClick={() => setActive("")}>
                新建标签
              </MenuItem>
              <MenuDivider />
              <MenuItem disabled={!activeId} onClick={() => activeId && close(activeId)}>
                关闭当前标签
              </MenuItem>
              <MenuItem disabled={sessions.length < 2 || !activeId} onClick={() => closeTabs(sessions.filter((x) => x.id !== activeId).map((x) => x.id))}>
                关闭其他标签
              </MenuItem>
              <MenuItem
                disabled={!activeId || sessions.findIndex((x) => x.id === activeId) === sessions.length - 1}
                onClick={() => closeTabs(sessions.slice(sessions.findIndex((x) => x.id === activeId) + 1).map((x) => x.id))}
              >
                关闭右侧标签
              </MenuItem>
              <MenuItem disabled={!sessions.length} onClick={() => closeTabs(sessions.map((x) => x.id))}>
                关闭所有标签
              </MenuItem>
            </MenuList>
          </MenuPopover>
        </Menu>
      </div>

      {!session ? (
        <EmptyState />
      ) : loading ? (
        <LoadingSkeleton />
      ) : (
        <>
          <SessionHead
            session={session}
            actions={
              <>
                {/* 选择：快捷选择菜单；"用表达式选择…"打开对话框 */}
                <Menu>
                  <MenuTrigger disableButtonEnhancement>
                    <Tooltip content="选择" relationship="label">
                      <Button size="small" appearance="subtle" icon={<SelectAllOn20Regular />} />
                    </Tooltip>
                  </MenuTrigger>
                  <MenuPopover>
                    <MenuList>
                      {[{ expr: "available", desc: "全选（可用的）" }, ...EXPR_HINTS.filter((h) => !/^[\d!]/.test(h.expr))].map((h) => (
                        <MenuItem
                          key={h.expr}
                          onClick={() => {
                            const r = resolveExpr(session, h.expr);
                            if (!r.error) setSelection(session.id, r.ids);
                          }}
                          secondaryContent={<code>{h.expr}</code>}
                        >
                          {h.desc}
                        </MenuItem>
                      ))}
                      <MenuItem
                        onClick={() =>
                          setSelection(session.id, new Set([...leaves(session)].filter((i) => i.access === "ok" && !selection.has(i.id)).map((i) => i.id)))
                        }
                      >
                        反选
                      </MenuItem>
                      <MenuItem onClick={() => setSelection(session.id, new Set())}>全不选</MenuItem>
                      <MenuDivider />
                      <MenuItem icon={<Code20Regular />} onClick={() => setExprOpen(true)} secondaryContent="如 1-12 !5">
                        用表达式选择…
                      </MenuItem>
                    </MenuList>
                  </MenuPopover>
                </Menu>
                <ExpandBox
                  open={filterOpen || !!query}
                  onOpenChange={setFilterOpen}
                  value={query}
                  onChange={setQuery}
                  icon={<Filter20Regular />}
                  label="筛选"
                  tooltip="筛选标题或序号"
                  placeholder="筛选标题或序号"
                  ariaLabel="筛选标题或序号"
                  width={200}
                  iconOnly
                />
                <div className={s.seg} role="radiogroup" aria-label="视图">
                  {(
                    [
                      { v: "cards", label: "卡片", icon: <Grid20Regular /> },
                      { v: "tree", label: "列表", icon: <TextBulletListTree20Regular /> },
                    ] as const
                  ).map((x) => (
                    <Tooltip key={x.v} content={x.label} relationship="label">
                      <button
                        className={mergeClasses(s.segBtn, view === x.v && s.segOn)}
                        role="radio"
                        aria-checked={view === x.v}
                        onClick={() => switchView(x.v)}
                      >
                        {x.icon}
                      </button>
                    </Tooltip>
                  ))}
                </div>
              </>
            }
          />
          <ExprDialog
            key={session.id}
            open={exprOpen}
            session={session}
            onCancel={() => setExprOpen(false)}
            onApply={(ids) => {
              setSelection(session.id, ids);
              setExprOpen(false);
            }}
          />
          <div className={s.body}>
            <div className={s.results}>
              <LayoutGroup id={`views-${session.id}`}>
                {view === "cards" ? (
                  <motion.div key="cards" className={s.viewLayer} initial={{ opacity: morph ? 1 : 0 }} animate={{ opacity: 1 }}>
                    <CardView session={session} selection={selection} onToggle={onToggle} onPick={onPick} onBox={onBox} focus={focus} scrollKey={session.id} morph={morph} overlayTitles={overlay} flat={dir.flatCards} query={query} />
                  </motion.div>
                ) : (
                  <motion.div key="tree" className={s.viewLayer} initial={{ opacity: morph ? 1 : 0 }} animate={{ opacity: 1 }}>
                    <TreeView session={session} selection={selection} onToggle={onToggle} onPick={onPick} onBox={onBox} focus={focus} scrollKey={session.id} morph={morph} overlayTitles={overlay} query={query} />
                  </motion.div>
                )}
              </LayoutGroup>
            </div>
          </div>
          <div className={s.dock}>
            <div style={{ minWidth: 150 }}>
              <Text weight="semibold">
                已选{" "}
                <motion.span key={selectedItems.length} initial={{ y: -6, opacity: 0 }} animate={{ y: 0, opacity: 1 }} style={{ display: "inline-block" }}>
                  {selectedItems.length}
                </motion.span>{" "}
                项
              </Text>
              <Text size={200} style={{ color: tokens.colorNeutralForeground3, marginLeft: 6 }}>
                共 {all.length} 项{selectedItems.length ? ` · 约 ${(size / 1024).toFixed(1)} GB` : ""}
              </Text>
            </div>
            <Tooltip content="下载选项（点击修改）" relationship="label">
              <button className={s.chips} onClick={() => selectedItems.length && setOptsOpen(true)}>
                <Options20Regular style={{ flexShrink: 0, color: tokens.colorNeutralForeground3 }} />
                {chips.map((c) => (
                  <Badge key={c} appearance="tint" color="informative" shape="rounded">
                    {c}
                  </Badge>
                ))}
              </button>
            </Tooltip>
            <Button ref={dlBtn} appearance="primary" size="large" icon={<ArrowDownload20Filled />} disabled={!selectedItems.length} onClick={download}>
              {selectedItems.length ? `下载 ${selectedItems.length} 项` : "下载"}<span className={s.kbd}>Ctrl+Enter</span>
            </Button>
          </div>
          <DownloadOptionsDialog
            open={optsOpen}
            items={selectedItems}
            kind={session.sources[0]?.kindLabel ?? ""}
            sessionTitle={session.title}
            onCancel={() => setOptsOpen(false)}
            onConfirm={afterOptions}
          />
          {dup && (
            <DuplicateDialog
              open
              cases={dup.cases}
              total={dup.items.length}
              onCancel={() => setDup(null)}
              onConfirm={(skipIds) => {
                commit(dup.items.filter((i) => !skipIds.has(i.id)));
                setDup(null);
              }}
            />
          )}
        </>
      )}
    </div>
  );
}
