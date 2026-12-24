/**
 * 解析页：多标签（每个标签一个解析会话，新解析不覆盖旧结果，草案 01）。
 * 结构：标签条 → 会话头（左侧来源摘要；右侧选择、筛选、视图切换，都只有图标）
 *       → 结果（卡片 / 列表）→ 底部 Dock（已选汇总、下载选项、Ctrl+Enter 下载）。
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
  ToastBody,
  ToastTitle,
  ToastTrigger,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
  useRestoreFocusTarget,
  useToastController,
  Checkbox,
} from "@fluentui/react-components";
import {
  Add16Regular,
  ArrowDownload16Filled,
  CheckmarkCircle16Filled,
  ArrowClockwise20Regular,
  ErrorCircle16Filled,
  DocumentDismiss24Regular,
  ErrorCircle24Regular,
  MoreHorizontal16Regular,
  Checkmark16Regular,
  ArrowDownload20Filled,
  ArrowRight20Filled,
  Dismiss12Regular,
  Filter20Regular,
  Filter24Regular,
  Grid20Regular,
  Options20Regular,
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
import { useApp, useParse, useUi, type ViewMode } from "../../store";
import { useEffective } from "../../theme/context";
import { getDirection } from "../../theme/directions";
import { leaves, type ParseItem, type ParseSession } from "../../model/parse";
import { Cover } from "../../components/Cover";
import { enter, exit, layoutSpring } from "../../theme/motion";
import { CardView, TreeView, type PickMods } from "./Views";
import { hasMatch, locate, orderedSelectable } from "./rows";
import { Pager, isPaged, pageView } from "./Pager";
import { InteractiveBar, InteractiveHint } from "./InteractiveBranch";
import { ItemMenu, type MenuTarget } from "./ItemMenu";
import { SINGLE_VIDEO_RULE } from "../naming/rules";
import type { MarqueePhase } from "../../components/marquee";
import { DEFAULT_CREATE_OPTIONS, DownloadOptionsDialog, useOptionChips } from "./DownloadOptionsDialog";
import { useDownloadAfter } from "./useDownloadAfter";
import { task as taskApi } from "../../core/api";
import type { CreateOptions } from "../../core/types.gen";
import { useNotify } from "../../components/notify";
import { resolveExpr } from "./selectExpr";
import { TOASTER_ID } from "../../components/toaster";
import { EmptyHint } from "../../components/EmptyHint";
import { ExpandBox } from "../../components/ExpandBox";
import { PAGE_PAD } from "../../components/PageTitle";
import { ViewSwitch } from "../../components/ViewSwitch";
import { SourceSearch } from "./SourceSearch";
import { StartSections } from "./StartSections";
import { ExprDialog } from "./ExprDialog";
import { AnonymousDownloadDialog } from "../../dialogs/AnonymousDownloadDialog";
import { kindIcon } from "./kindIcon";
import { AppMark } from "../../components/AppMark";
import { usePlatform } from "../../shell/WindowControls";
import { zhDndA11y } from "../../components/dndA11y";
import { flyToDownloads } from "../../components/fly";
import { tr } from "../../i18n";

/** 标签的基准宽度：随窗口变化，最大 200px */
const TAB_W = "clamp(120px, 15%, 200px)";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%", minHeight: 0 },
  tabs: {
    display: "flex",
    alignItems: "flex-end",
    gap: "2px",
    // 第一个标签的图标、右端菜单的图标与页面两侧的边距对齐
    padding: "8px 14px 0 10px",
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
    // 焦点框画在里面：标签栏会裁掉超出的部分
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "-2px" },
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
  tabGhost: { width: "160px", boxShadow: tokens.shadow16, borderRadius: "var(--b23-r-m)", cursor: "grabbing" },
  tabLine: { position: "absolute", left: "10px", right: "10px", bottom: 0, height: "3px", borderRadius: "3px 3px 0 0", background: "var(--b23-brand)" },
  tabTitle: { flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  tabIcon: { width: "16px", height: "16px", display: "grid", placeItems: "center", flexShrink: 0 },
  tabClose: { width: "20px", height: "20px", flexShrink: 0, display: "grid", placeItems: "center", borderRadius: "var(--b23-r-s)", ":hover": { background: "var(--b23-inset-hover)" } },
  head: { display: "flex", alignItems: "center", gap: "14px", padding: `14px ${PAGE_PAD.x}px 10px`, flexShrink: 0 },
  headCover: { width: "112px", height: "63px", borderRadius: "var(--b23-r-m)", overflow: "hidden", flexShrink: 0, boxShadow: "var(--b23-shadow)" },
  headTitle: { fontSize: tokens.fontSizeBase500, fontWeight: tokens.fontWeightSemibold, lineHeight: "26px" },
  // 会话头右侧：选择、筛选、视图切换（都只有图标）
  actions: { marginLeft: "auto", display: "flex", alignItems: "center", gap: "4px", flexShrink: 0, alignSelf: "flex-end" },
  meta: { display: "flex", alignItems: "center", gap: "8px", color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200, flexWrap: "wrap" },
  results: { flex: 1, minHeight: 0, position: "relative" },
  viewLayer: { position: "absolute", inset: 0 },
  // 单个分页来源的页码条：结果区下方、底栏上方，居中（B 站网页端的位置）
  pagerBar: { display: "flex", justifyContent: "center", padding: `8px ${PAGE_PAD.x}px`, borderTop: "1px solid var(--b23-stroke)", flexShrink: 0 },
  dock: {
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: `10px ${PAGE_PAD.x}px`,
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
    // 悬停时的底色向两侧各多出 6px，图标与左边文字的间距不变
    padding: "4px 0 4px 6px",
    margin: "0 -6px",
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    color: "inherit",
    fontFamily: "inherit",
    ":hover:enabled": { background: tokens.colorSubtleBackgroundHover },
    ":disabled": { opacity: 0.5, cursor: "default" },
  },
  // 右端 12px 平时是留白；窗口窄、选项又多时，放不下的部分在这里渐隐
  chipRow: { display: "flex", gap: "6px", flex: 1, minWidth: 0, overflow: "hidden", paddingRight: "12px", maskImage: "linear-gradient(to left, transparent, #000 12px)" },
  chip: { whiteSpace: "nowrap", flexShrink: 0 },
  // 最后一个（命名规则名）在窗口窄时缩短，其余保持完整
  chipLast: { flexShrink: 1, minWidth: "48px" },
  chipText: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis" },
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
    background: tokens.colorBrandBackground,
    color: tokens.colorNeutralForegroundOnBrand,
    cursor: "pointer",
    ":hover:enabled": { filter: "brightness(1.08)" },
    ":disabled": { background: "var(--b23-inset)", color: tokens.colorNeutralForegroundDisabled, cursor: "default" },
  },
  kbd: { fontSize: "11px", opacity: 0.75, marginLeft: "6px", fontWeight: 400 },
});

/**
 * 新标签页：应用标志 + 一个会长高的链接输入框（参考 cite-me 的输入框）。
 * Enter 解析，Shift+Enter 换行；默认一行，多行时逐行列出所有链接，放在一个批量标签页里解析。
 */
function EmptyState() {
  const s = useStyles();
  const openUrl = useParse((x) => x.openUrl);
  const notify = useNotify();
  const downloadAfter = useDownloadAfter();
  const { autoDownload, setAutoDownload } = useUi();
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
    const text = lines.join("\n");
    setV("");
    const batch = lines.length > 1 && autoDownload;
    void openUrl(text)
      // 批量解析后直接下载：每个链接只要它指向的稿件，不带上所在合集的其他视频（2.x #497）
      .then((r) => r && batch && void downloadAfter(r.sessionId, r.op, (view) => view.sources.flatMap((x) => x.suggested)))
      // 失败时把输入放回去，方便改
      .catch((e: unknown) => {
        setV(text);
        notify.error(e, tr`无法开始解析`);
      });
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
            placeholder={tr`粘贴视频、番剧、合集、收藏夹或 UP 主空间的链接，也可以输入 BV 号`}
            aria-label={tr`要解析的链接，Shift+Enter 换行`}
            spellCheck={false}
          />
          <Tooltip content={lines.length > 1 ? tr`解析 ${lines.length} 个链接（Enter）` : tr`解析（Enter）`} relationship="label">
            <button className={s.linkGo} disabled={!lines.length} onClick={submit}>
              <ArrowRight20Filled />
            </button>
          </Tooltip>
        </div>
        {lines.length > 1 && <Checkbox checked={autoDownload} onChange={(_, d) => setAutoDownload(d.checked === true)} label={tr`解析后按默认设置直接加入下载`} />}
      </motion.div>
      <motion.div style={{ width: "100%", display: "grid", justifyItems: "center" }} initial={{ opacity: 0, y: 12 }} animate={{ opacity: 1, y: 0, transition: { ...enter, delay: 0.06 } }}>
        <StartSections />
      </motion.div>
    </div>
  );
}

/**
 * 标签前面的状态图标与它的说明（优先级从上到下）：
 * 解析中（转圈）→ 有来源解析失败（红色）→ 有条目正在下载 / 排队（下载箭头；只有排队时跳动）
 * → 可下载的条目都已下载（绿色对勾）→ 其余按来源类型显示（番剧、合集、收藏夹、批量……）。
 */
function tabStatus(session: ParseSession, loading: boolean): { icon: React.ReactElement; tip: string } {
  if (loading) return { icon: <Spinner size="extra-tiny" />, tip: tr`正在解析` };
  const failed = session.sources.filter((x) => x.state === "failed").length;
  if (failed) return { icon: <ErrorCircle16Filled color={tokens.colorStatusDangerForeground1} />, tip: tr`${failed} 个来源解析失败` };
  let downloading = 0;
  let queued = 0;
  let ok = 0;
  let done = 0;
  for (const it of leaves(session)) {
    if (it.lib === "downloading") downloading++;
    else if (it.lib === "queued") queued++;
    if (it.access !== "invalid") {
      ok++;
      if (it.lib === "complete") done++;
    }
  }
  if (downloading || queued)
    return {
      icon: <ArrowDownload16Filled color="var(--b23-brand-fg)" className={downloading ? undefined : "b23-dl-pulse"} />,
      tip: [downloading && tr`${downloading} 项正在下载`, queued && tr`${queued} 项排队中`].filter(Boolean).join(tr`，`),
    };
  if (ok > 0 && done === ok) return { icon: <CheckmarkCircle16Filled color={tokens.colorPaletteGreenForeground1} />, tip: tr`全部已下载` };
  if (session.sources.length > 1) return { icon: kindIcon("batch"), tip: tr`批量` };
  return { icon: kindIcon(session.sources[0]?.linkKind), tip: session.sources[0]?.kindLabel || tr`已解析` };
}

/** 列表视图骨架各行的宽度 */
const SKELETON_ROWS = ["48%", "36%", "56%", "42%", "60%", "38%", "52%", "45%", "35%", "50%"];

/** 解析中的骨架屏：位置、尺寸与解析完成后的布局一致（会话头、列表表头、来源行、分组标题、卡片或列表行） */
function LoadingSkeleton({ view, overlay, batch }: { view: ViewMode; overlay: boolean; batch: boolean }) {
  const s = useStyles();
  return (
    <Skeleton appearance="translucent" aria-label={tr`正在解析`} style={{ flex: 1, minHeight: 0, overflow: "hidden" }}>
      <div className={s.head}>
        {!batch && <SkeletonItem style={{ width: 112, height: 63, borderRadius: "var(--b23-r-m)", flexShrink: 0 }} />}
        <div style={{ flex: 1, display: "grid", gap: 8 }}>
          <SkeletonItem size={24} style={{ width: "40%" }} />
          <SkeletonItem size={12} style={{ width: "25%" }} />
        </div>
      </div>
      <div style={{ padding: `0 ${PAGE_PAD.x}px` }}>
        {view === "tree" && <div style={{ height: 34, borderBottom: "1px solid var(--b23-stroke)" }} />}
        {batch && <SkeletonItem style={{ height: 66, marginTop: 10, borderRadius: "var(--b23-r-l)" }} />}
        <div style={{ height: view === "tree" ? 44 : 48, display: "flex", alignItems: "center" }}>
          <SkeletonItem size={16} style={{ width: 96 }} />
        </div>
        {view === "tree" ? (
          SKELETON_ROWS.map((w) => (
            <div key={w} style={{ height: 40, display: "flex", alignItems: "center" }}>
              <SkeletonItem size={16} style={{ width: w }} />
            </div>
          ))
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(216px, 1fr))", gap: 14 }}>
            {Array.from({ length: 8 }, (_, i) => (
              <div key={i} style={{ display: "grid", gap: 8 }}>
                <SkeletonItem style={{ aspectRatio: "16 / 9", height: "auto", borderRadius: "var(--b23-r-l)" }} />
                {!overlay && <SkeletonItem size={16} style={{ width: "80%" }} />}
              </div>
            ))}
          </div>
        )}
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
            <span>{tr`${session.sources.length} 个来源`}</span>
            {failed > 0 && (
              <Badge appearance="tint" color="danger" size="small">
                {tr`${failed} 个失败`}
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
        <Cover url={src.cover} />
      </div>
      <div style={{ minWidth: 0 }}>
        <div className={s.headTitle}>{src.title}</div>
        <div className={s.meta}>
          <Badge appearance="filled" color="brand" size="small" shape="rounded">
            {src.kindLabel}
          </Badge>
          {src.upName && <span>{src.upName}</span>}
        </div>
      </div>
      {right}
    </div>
  );
}

/** 不用 dnd-kit 的变换预演，顺序在拖动中直接改，位置变化交给 motion 的布局动画 */
const noPreview = () => null;

/** 用键盘关掉标签页后，把焦点移到新的当前标签页（关到最后一个时由新标签页的链接框接手） */
const focusCurrentTab = () => setTimeout(() => document.querySelector<HTMLElement>(`[data-tab-id="${useParse.getState().activeId}"]`)?.focus(), 0);

function SortableTab({ session, on, loading, onSelect, onClose, onMove }: { session: ParseSession; on: boolean; loading: boolean; onSelect: () => void; onClose: () => void; onMove: (dir: -1 | 1) => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, isDragging } = useSortable({ id: session.id });
  const { icon, tip } = useMemo(() => tabStatus(session, loading), [session, loading]);
  return (
    <motion.button
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      layout
      role="tab"
      data-tab-id={session.id}
      aria-selected={on}
      aria-roledescription={tr`可拖动的标签页`}
      aria-keyshortcuts="Delete Control+Shift+ArrowLeft Control+Shift+ArrowRight"
      className={mergeClasses(s.tab, on && s.tabOn)}
      onClick={onSelect}
      onAuxClick={(e) => e.button === 1 && onClose()}
      onKeyDown={(e) => {
        // 键盘调整顺序：Ctrl+Shift+左右方向键（与浏览器移动标签的习惯一致；空格仍是切换到这个标签）
        if (e.ctrlKey && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
          e.preventDefault();
          onMove(e.key === "ArrowLeft" ? -1 : 1);
        } else if (e.key === "Delete") {
          e.preventDefault();
          onClose();
          focusCurrentTab();
        }
      }}
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: isDragging ? 0.4 : 1, y: 0, transition: enter }}
      exit={{ opacity: 0, scale: 0.9, transition: exit }}
      transition={layoutSpring}
      title={`${session.title}
${tip}`}
    >
      <span className={s.tabIcon} role="img" aria-label={tip}>
        {icon}
      </span>
      <span className={s.tabTitle}>{session.title}</span>
      {/* 只给鼠标用；键盘按 Delete 关闭 */}
      <span
        className={s.tabClose}
        title={tr`关闭标签页`}
        aria-hidden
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

/** 已经定位过"链接指向"条目的标签页；离开解析页再回来时保留滚动位置，不再跳一次 */
const shownTarget = new Set<string>();

/** 标签页菜单打开时，把当前标签页滚到可见处（函数不变，只在菜单出现时执行一次，之后可以自由滚动） */
const revealActiveTab = (el: HTMLDivElement | null) => {
  el?.querySelector<HTMLElement>("[data-active-tab]")?.scrollIntoView({ block: "nearest" });
};

const NO_SELECTION: ReadonlySet<string> = new Set<string>();

export function ParsePage() {
  const s = useStyles();
  const sessions = useParse((x) => x.sessions);
  const activeId = useParse((x) => x.activeId);
  const setActive = useParse((x) => x.setActive);
  const close = useParse((x) => x.close);
  const closeTabs = useParse((x) => x.closeTabs);
  const closeNewTab = useParse((x) => x.closeNewTab);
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
  const pulse = useUi((x) => x.pulseDownload);
  const setPage = useUi((x) => x.setPage);
  const cardPref = useUi((x) => x.cardStyle);
  const dir = getDirection(useUi((x) => x.direction));
  // 卡片样式"跟随主题风格"时用主题的默认样式
  const overlay = (cardPref === "auto" ? dir.card : cardPref) === "overlay";
  const reduce = useEffective().reduceMotion;
  const mac = usePlatform() === "mac";
  // 下载选项、查重对话框关闭后，焦点回到打开它的按钮
  const returnFocus = useRestoreFocusTarget();
  const [optsOpen, setOptsOpen] = useState(false);
  const askOptions = useUi((x) => x.askDownloadOptions);
  const prepareDownload = useParse((x) => x.prepareDownload);
  const notify = useNotify();
  const [creating, setCreating] = useState(false);
  const [morph, setMorph] = useState(false);
  // 筛选词按标签页分别记住；切换标签页时，没有筛选词的自动收起筛选框
  const query = useParse((x) => x.query[activeId] ?? "");
  const setQuery = useParse((x) => x.setQuery);
  const [filterOpen, setFilterOpen] = useState(false);
  const filterBtn = useRef<HTMLButtonElement>(null);
  useEffect(() => setFilterOpen(false), [activeId]);
  const clearFilter = useCallback(
    (id: string) => {
      setQuery(id, "");
      setFilterOpen(false);
    },
    [setQuery],
  );
  const setCollapsed = useParse((x) => x.setCollapsed);
  const [exprOpen, setExprOpen] = useState(false);
  const dlBtn = useRef<HTMLButtonElement>(null);
  const { dispatchToast } = useToastController(TOASTER_ID);

  const session = sessions.find((x) => x.id === activeId);
  const view: ViewMode = session ? (viewMap[session.id] ?? "cards") : "cards";
  const selection = (session && selMap[session.id]) ?? NO_SELECTION;
  const loading = session ? loadingIds.has(session.id) : false;
  const all = useMemo(() => (session ? [...leaves(session)] : []), [session]);
  // 分页来源只显示当前页（勾选与建任务仍以整个会话为准）
  const pageMap = useParse((x) => x.page);
  const goPage = useParse((x) => x.goPage);
  const shown = useMemo(() => (session ? pageView(session, pageMap) : undefined), [session, pageMap]);
  const selectedItems = useMemo(() => all.filter((i) => selection.has(i.id)), [all, selection]);
  const onToggle = useCallback((ids: string[], on: boolean) => session && toggle(session.id, ids, on), [session, toggle]);

  // ---- 多选：普通点击只选这一项；Ctrl 切换；Shift 从锚点连续选择（Ctrl+Shift 追加）；点复选框只切换这一项 ----
  const anchor = useRef<Record<string, string>>({});
  const order = useMemo(() => (shown ? orderedSelectable(shown, query.toLowerCase()) : []), [shown, query]);
  const noHit = useMemo(() => !!query && !!shown && !hasMatch(shown, query.toLowerCase()), [shown, query]);
  // 回调里读最新的选择与顺序，回调本身保持稳定（卡片是 memo 的）
  const latest = useRef({ selection, order, session });
  latest.current = { selection, order, session };
  const onPick = useCallback(
    (id: string, m: PickMods) => {
      const { selection: cur, session: sess } = latest.current;
      if (!sess) return;
      // 列表视图可以按列排序，连续选择以它给出的显示顺序为准
      const ord = m.order ?? latest.current.order;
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

  // ---- "选择"菜单：有筛选词时只作用于筛出来的条目（order 就是当前能看到的可选条目） ----
  const selectAll = () => session && setSelection(session.id, new Set([...selection, ...order]));
  const invert = () => {
    if (!session) return;
    const next = new Set(selection);
    order.forEach((id) => (next.has(id) ? next.delete(id) : next.add(id)));
    setSelection(session.id, next);
  };
  const selectOnly = (expr: string) => {
    if (!session) return;
    const sid = session.id;
    void resolveExpr(sid, expr).then(({ ids, error }) => {
      if (error) notify.error(new Error(error));
      else setSelection(sid, new Set(order.filter((id) => ids.has(id))));
    });
  };

  // ---- 定位：打开带"链接指向"条目的标签时滚到它；从全局搜索跳来时滚到并闪一下 ----
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  const [focus, setFocus] = useState<{ id: string; nonce: number; flash?: boolean } | null>(null);
  useEffect(() => {
    if (!session || loading) return;
    if (searchFocus?.kind === "parseItem" && searchFocus.sessionId === session.id) {
      // 要看的条目可能被筛掉了，或者藏在收起的来源、分组里
      clearFilter(session.id);
      const at = locate(session, searchFocus.itemId);
      if (at) {
        setCollapsed([at.src.id, at.group.id, at.parent?.id ?? ""], false);
        // 条目在分页来源的另一页上：先翻到那一页
        const page = (at.parent ?? at.group.items.find((i) => i.id === searchFocus.itemId))?.page;
        if (page && isPaged(at.src) && (pageMap[at.src.id] ?? at.src.loadedPages[0]) !== page) void goPage(session.id, at.src.id, page);
      }
      setFocus({ id: searchFocus.itemId, nonce: Date.now(), flash: true });
      setSearchFocus(null);
      // 已经有要看的条目，不再滚到"链接指向"的那一项
      shownTarget.add(session.id);
      return;
    }
    if (shownTarget.has(session.id)) return;
    shownTarget.add(session.id);
    const t = all.find((i) => i.isTarget);
    setFocus(t ? { id: t.id, nonce: Date.now() } : null);
  }, [session, loading, searchFocus, setSearchFocus, all, clearFilter, setCollapsed, pageMap, goPage]);
  // 闪过之后去掉标记：条目滚出视口再滚回来、切换视图时不会重播（nonce 不变，不会再次滚动）
  useEffect(() => {
    if (!focus?.flash) return;
    const t = setTimeout(() => setFocus((f) => f && { ...f, flash: false }), 2000);
    return () => clearTimeout(t);
  }, [focus]);

  const switchView = (v: ViewMode) => {
    if (!session || v === view) return;
    // 先给当前视图的封面打上 layoutId，下一帧再切换，让共享元素过渡有起点
    // （用 flushSync 同步提交这一步，不依赖 requestAnimationFrame，后台窗口里也能切换）
    flushSync(() => setMorph(true));
    setView(session.id, v);
    setTimeout(() => setMorph(false), 650);
  };

  /**
   * 建任务：先把还没展开的条目展开（收藏夹里的稿件等），再交给 core 的 `task.create`。
   * 查重按设置里的策略在 core 中进行，需要用户决定的任务会出现在下载页的"需要处理"里。
   */
  const commit = async (items: ParseItem[], o: CreateOptions) => {
    if (!items.length || !session || creating) return;
    setCreating(true);
    try {
      const ids = await prepareDownload(session.id, items.map((i) => i.id));
      const report = await taskApi.create(session.id, ids, o);
      if (dlBtn.current && !reduce) flyToDownloads(dlBtn.current, items.slice(0, 5).map((i) => i.cover));
      setTimeout(pulse, reduce ? 0 : 520);
      const notes = [
        report.reused?.length ? tr`${report.reused.length} 项沿用已有任务` : "",
        report.replaced?.length ? tr`${report.replaced.length} 项按新选项重建` : "",
        report.duplicates.length ? tr`${report.duplicates.length} 项与同批其他条目重复，已略过` : "",
      ].filter(Boolean);
      dispatchToast(
        <Toast>
          <ToastTitle
            action={
              <ToastTrigger>
                <Link onClick={() => setPage("downloads")}>{tr`查看`}</Link>
              </ToastTrigger>
            }
          >
            {tr`已加入下载队列：${report.tasks.length} 项`}
          </ToastTitle>
          {notes.length > 0 && <ToastBody>{notes.join(tr`；`)}</ToastBody>}
        </Toast>,
        { intent: "success", timeout: 3500 },
      );
    } catch (e) {
      notify.error(e, tr`没有建立下载任务`);
    } finally {
      setCreating(false);
    }
  };

  // 未登录时先确认；选了登录的，登录成功后接着下载，没登录就关掉登录对话框的当作取消
  const [anonymous, setAnonymous] = useState<{ items: ParseItem[]; options: CreateOptions; waiting?: boolean } | null>(null);
  const loggedIn = useApp((x) => x.auth?.logged_in);
  const loginOpen = useUi((x) => x.loginOpen);
  const confirmThenCommit = (items: ParseItem[], options: CreateOptions) => {
    // 登录状态还没读到（undefined）时不拦：由服务器按实际账号给出画质
    if (loggedIn === false && options.streams !== "none" && useUi.getState().confirmAnonymous) setAnonymous({ items, options });
    else void commit(items, options);
  };
  // commit 每次渲染都不同；第一行保证只在等待登录时才改状态
  // oxlint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!anonymous?.waiting || loginOpen) return;
    setAnonymous(null);
    if (loggedIn) void commit(anonymous.items, anonymous.options);
  });

  // 点"下载"：先弹出下载选项（2.x 的习惯；可以设为不再弹出）
  const download = () => {
    if (!selectedItems.length || creating) return;
    if (askOptions) setOptsOpen(true);
    else confirmThenCommit(selectedItems, DEFAULT_CREATE_OPTIONS);
  };
  // 剪贴板里的链接解析完，直接弹出下载选项
  const optionsFor = useParse((x) => x.optionsFor);
  const setOptionsFor = useParse((x) => x.setOptionsFor);
  useEffect(() => {
    if (!optionsFor || optionsFor !== session?.id || loading) return;
    setOptionsFor(null);
    if (selectedItems.length) setOptsOpen(true);
  }, [optionsFor, session, loading, selectedItems, setOptionsFor]);
  const afterOptions = (o: CreateOptions) => {
    setOptsOpen(false);
    confirmThenCommit(selectedItems, o);
  };

  // Ctrl+Enter 下载；解析中、任何对话框打开时不响应（下载选项与查重对话框自己处理这个快捷键）
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key !== "Enter" || e.defaultPrevented || e.repeat) return;
      if (!selectedItems.length || loading || optsOpen || exprOpen || creating) return;
      if (document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
      e.preventDefault();
      download();
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  });

  // 条目的右键菜单；"作为单个视频下载"立即按默认选项建任务，不弹下载选项（2.x 同样）
  const [menu, setMenu] = useState<MenuTarget | null>(null);
  useEffect(() => setMenu(null), [activeId]);
  const downloadSingle = (it: ParseItem) => confirmThenCommit([it], { ...DEFAULT_CREATE_OPTIONS, naming_rule: SINGLE_VIDEO_RULE });

  const chips = useOptionChips();
  const retrySource = useParse((x) => x.retrySource);
  // 批量解析时每个来源各有一行，失败原因与重试按钮在那一行里；只有一个来源时没有那一行，单独提示
  const onlySource = session?.sources.length === 1 ? session.sources[0] : undefined;
  const onlyFailed = onlySource?.state === "failed" ? onlySource : undefined;
  // 互动视频要先读取剧情分支才有条目
  const onlyBranch = onlySource?.interactive && !onlySource.interactive.count ? onlySource : undefined;
  // 解析成功但一个条目也没有（例如还没有上架剧集的番剧、空的收藏夹）
  const onlyEmpty = onlySource?.state === "loaded" && !onlyBranch && !onlySource.groups.some((g) => g.items.length) ? onlySource : undefined;

  return (
    <div className={s.root}>
      <div className={s.tabs} role="tablist" aria-label={tr`解析标签页`}>
        <span aria-live="polite" style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}>
          {tabAnnounce}
        </span>
        <LayoutGroup id="tabs">
          {/* 标签可以左右拖动调整顺序（按下后移动 6px 才开始拖，单击仍是切换标签） */}
          <DndContext
            sensors={tabSensors}
            accessibility={zhDndA11y(tr`这个标签页`, (id) => tr`“${sessions.find((x) => x.id === id)?.title ?? ""}”标签页`, tr`按住鼠标左右拖动可以调整标签页的顺序；用键盘时按 Ctrl+Shift+左右方向键移动，按 Delete 关闭。`)}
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
                      setTabAnnounce(tr`“${x.title}”标签页移到了第 ${i + d + 1} 个，共 ${sessions.length} 个`);
                      // 移动后焦点留在这个标签上，方便连续移动
                      setTimeout(() => document.querySelector<HTMLElement>(`[data-tab-id="${x.id}"]`)?.focus(), 0);
                    }}
                  />
                ))}
              </AnimatePresence>
            </SortableContext>
            {/* 新标签页：还没有解析内容时也占一个标签，关掉它回到之前看的标签页 */}
            {activeId === "" && sessions.length > 0 && (
              <motion.div
                className={mergeClasses(s.tab, s.tabOn)}
                role="tab"
                data-tab-id=""
                aria-selected
                aria-keyshortcuts="Delete"
                tabIndex={0}
                onAuxClick={(e) => e.button === 1 && closeNewTab()}
                onKeyDown={(e) => {
                  if (e.key !== "Delete") return;
                  closeNewTab();
                  focusCurrentTab();
                }}
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0, transition: enter }}
              >
                <Add16Regular style={{ flexShrink: 0 }} />
                <span className={s.tabTitle}>{tr`新标签页`}</span>
                <span className={s.tabClose} title={tr`关闭标签页`} aria-hidden onClick={closeNewTab}>
                  <Dismiss12Regular />
                </span>
                <motion.span layoutId="tab-line" className={s.tabLine} transition={layoutSpring} />
              </motion.div>
            )}
            <DragOverlay dropAnimation={null}>
              {dragTabSession ? (
                <div className={mergeClasses(s.tab, s.tabOn, s.tabGhost)}>
                  <span className={s.tabIcon}>{tabStatus(dragTabSession, false).icon}</span>
                  <span className={s.tabTitle}>{dragTabSession.title}</span>
                </div>
              ) : null}
            </DragOverlay>
          </DndContext>
          <Tooltip content={tr`新建标签页`} relationship="label">
            <Button appearance="subtle" size="small" icon={<Add16Regular />} onClick={() => setActive("")} style={{ marginBottom: 4, flexShrink: 0 }} />
          </Tooltip>
        </LayoutGroup>
        <div style={{ flex: "1 1 0", minWidth: 0 }} />
        {/* 标签菜单：标签变窄后标题看不全，这里列出全部标签；以及批量关闭 */}
        <Menu positioning={{ align: "end" }}>
          <MenuTrigger disableButtonEnhancement>
            <Tooltip content={tr`标签页菜单`} relationship="label">
              <Button appearance="subtle" size="small" icon={<MoreHorizontal16Regular />} style={{ marginBottom: 4, flexShrink: 0 }} />
            </Tooltip>
          </MenuTrigger>
          <MenuPopover>
            <MenuList hasIcons style={{ maxWidth: 360 }}>
              {/* 标签列表单独滚动（标签很多时不撑出屏幕），下面的操作项始终可见。hasIcons 让没有图标的项也对齐 */}
              <div ref={revealActiveTab} style={{ maxHeight: "min(360px, calc(100vh - 300px))", overflowY: "auto", display: "grid", gap: 2 }}>
                {sessions.map((x) => (
                  <MenuItem
                    key={x.id}
                    data-active-tab={x.id === activeId ? "" : undefined}
                    icon={x.id === activeId ? <Checkmark16Regular /> : undefined}
                    onClick={() => setActive(x.id)}
                    style={{ whiteSpace: "nowrap", flexShrink: 0 }}
                  >
                    <span style={{ display: "block", overflow: "hidden", textOverflow: "ellipsis", maxWidth: 280 }}>{x.title}</span>
                  </MenuItem>
                ))}
              </div>
              {sessions.length > 0 && <MenuDivider />}
              <MenuItem icon={<Add16Regular />} onClick={() => setActive("")}>
                {tr`新建标签页`}
              </MenuItem>
              <MenuDivider />
              <MenuItem disabled={!sessions.length} onClick={() => (activeId ? close(activeId) : closeNewTab())}>
                {tr`关闭当前标签页`}
              </MenuItem>
              <MenuItem disabled={sessions.length < 2 || !activeId} onClick={() => closeTabs(sessions.filter((x) => x.id !== activeId).map((x) => x.id))}>
                {tr`关闭其他标签页`}
              </MenuItem>
              <MenuItem
                disabled={!activeId || sessions.findIndex((x) => x.id === activeId) === sessions.length - 1}
                onClick={() => closeTabs(sessions.slice(sessions.findIndex((x) => x.id === activeId) + 1).map((x) => x.id))}
              >
                {tr`关闭右侧标签页`}
              </MenuItem>
              <MenuItem disabled={!sessions.length} onClick={() => closeTabs(sessions.map((x) => x.id))}>
                {tr`关闭所有标签页`}
              </MenuItem>
            </MenuList>
          </MenuPopover>
        </Menu>
      </div>

      {!session ? (
        <EmptyState />
      ) : loading ? (
        <LoadingSkeleton view={view} overlay={overlay} batch={session.sources.length > 1} />
      ) : (
        <>
          <SessionHead
            session={session}
            actions={
              <>
                {/* 选择：快捷选择菜单；"用表达式选择…"打开对话框 */}
                <Menu>
                  <MenuTrigger disableButtonEnhancement>
                    <Tooltip content={tr`选择`} relationship="label">
                      <Button size="small" appearance="subtle" icon={<SelectAllOn20Regular />} {...returnFocus} />
                    </Tooltip>
                  </MenuTrigger>
                  <MenuPopover>
                    <MenuList>
                      <MenuItem onClick={selectAll}>{tr`全选`}</MenuItem>
                      <MenuItem onClick={() => selectOnly("not-in-library")}>{tr`只选未下载`}</MenuItem>
                      {session.sources.some((x) => x.linkKind === "bangumi") && <MenuItem onClick={() => selectOnly("main")}>{tr`只选正片`}</MenuItem>}
                      <MenuItem onClick={invert}>{tr`反选`}</MenuItem>
                      <MenuItem onClick={() => setSelection(session.id, new Set())}>{tr`全不选`}</MenuItem>
                      <MenuDivider />
                      <MenuItem onClick={() => setExprOpen(true)}>{tr`用表达式选择…`}</MenuItem>
                    </MenuList>
                  </MenuPopover>
                </Menu>
                <ExpandBox
                  open={filterOpen || !!query}
                  onOpenChange={setFilterOpen}
                  value={query}
                  onChange={(v) => {
                    // 输入过程中删空了也保持展开，失去焦点或点"清空"时才收起
                    setFilterOpen(true);
                    setQuery(session.id, v);
                  }}
                  icon={<Filter20Regular />}
                  label={tr`筛选标题或序号`}
                  width={200}
                  buttonRef={filterBtn}
                />
                <ViewSwitch
                  value={view}
                  onChange={switchView}
                  options={[
                    { value: "cards", label: tr`卡片`, icon: <Grid20Regular /> },
                    { value: "tree", label: tr`列表`, icon: <TextBulletListTree20Regular /> },
                  ]}
                />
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
          {session.sources.length === 1 && <SourceSearch src={session.sources[0]} query={query} />}
          <div className={s.results}>
            {onlyFailed ? (
              <div className={s.viewLayer}>
                <EmptyHint
                  icon={<ErrorCircle24Regular />}
                  text={onlyFailed.error ?? tr`解析失败`}
                  action={
                    <Button icon={<ArrowClockwise20Regular />} onClick={() => void retrySource(session.id, onlyFailed.id).catch((e: unknown) => notify.error(e, tr`重新解析失败`))}>
                      {tr`重试`}
                    </Button>
                  }
                />
              </div>
            ) : onlyBranch ? (
              <div className={s.viewLayer}>
                <InteractiveHint src={onlyBranch} sessionId={session.id} />
              </div>
            ) : onlyEmpty ? (
              <div className={s.viewLayer}>
                <EmptyHint
                  icon={<DocumentDismiss24Regular />}
                  text={tr`这个链接里没有可以下载的条目`}
                  action={
                    <Button icon={<ArrowClockwise20Regular />} onClick={() => void retrySource(session.id, onlyEmpty.id).catch((e: unknown) => notify.error(e, tr`重新解析失败`))}>
                      {tr`重新解析`}
                    </Button>
                  }
                />
              </div>
            ) : noHit ? (
              <div className={s.viewLayer}>
                <EmptyHint
                  icon={<Filter24Regular />}
                  text={tr`没有符合“${query}”的条目`}
                  action={
                    <Button
                      onClick={() => {
                        clearFilter(session.id);
                        // 这个按钮随提示一起消失，焦点放到筛选按钮上
                        setTimeout(() => filterBtn.current?.focus(), 0);
                      }}
                    >
                      {tr`清除筛选`}
                    </Button>
                  }
                />
              </div>
            ) : (
              <LayoutGroup id={`views-${session.id}`}>
                {view === "cards" ? (
                  <motion.div key="cards" className={s.viewLayer} initial={{ opacity: morph ? 1 : 0 }} animate={{ opacity: 1, transition: enter }}>
                    <CardView session={shown!} selection={selection} onToggle={onToggle} onPick={onPick} onBox={onBox} focus={focus} morph={morph} overlayTitles={overlay} flat={dir.flatCards} query={query} onMenu={setMenu} />
                  </motion.div>
                ) : (
                  <motion.div key="tree" className={s.viewLayer} initial={{ opacity: morph ? 1 : 0 }} animate={{ opacity: 1, transition: enter }}>
                    <TreeView session={shown!} selection={selection} onToggle={onToggle} onPick={onPick} onBox={onBox} focus={focus} morph={morph} overlayTitles={overlay} query={query} onMenu={setMenu} />
                  </motion.div>
                )}
              </LayoutGroup>
            )}
          </div>
          {session.sources.length === 1 && isPaged(session.sources[0]) && (
            <div className={s.pagerBar}>
              <Pager key={session.sources[0].id} src={session.sources[0]} sessionId={session.id} />
            </div>
          )}
          {onlySource?.interactive && !onlyFailed && !onlyBranch && onlySource.interactive.status !== "complete" && (
            <div className={s.pagerBar}>
              <InteractiveBar src={onlySource} sessionId={session.id} />
            </div>
          )}
          <div className={s.dock}>
            <div style={{ whiteSpace: "nowrap", flexShrink: 0 }}>
              <Text weight="semibold">
                {tr`已选 `}<motion.span key={selectedItems.length} initial={{ y: -6, opacity: 0 }} animate={{ y: 0, opacity: 1, transition: enter }} style={{ display: "inline-block" }}>
                  {selectedItems.length}
                </motion.span>{tr` / ${all.length} 项`}
              </Text>
            </div>
            <Tooltip content={tr`修改下载选项`} relationship="description">
              <button className={s.chips} disabled={!selectedItems.length} onClick={() => setOptsOpen(true)} {...returnFocus}>
                <Options20Regular style={{ flexShrink: 0, color: tokens.colorNeutralForeground3 }} />
                <span className={s.chipRow}>
                  {chips.map((c, i) => (
                    <Badge key={i} appearance="tint" color="informative" shape="rounded" className={mergeClasses(s.chip, i === chips.length - 1 && s.chipLast)}>
                      <span className={s.chipText}>{c}</span>
                    </Badge>
                  ))}
                </span>
              </button>
            </Tooltip>
            <Button ref={dlBtn} appearance="primary" size="large" icon={<ArrowDownload20Filled />} disabled={!selectedItems.length || creating} onClick={download} style={{ flexShrink: 0 }} {...returnFocus}>
              {selectedItems.length ? tr`下载 ${selectedItems.length} 项` : tr`开始下载`}<span className={s.kbd}>{mac ? "⌘↩" : "Ctrl+Enter"}</span>
            </Button>
          </div>
          <ItemMenu key={`menu-${session.id}`} session={session} target={menu} onClose={() => setMenu(null)} onDownloadSingle={downloadSingle} />
          <AnonymousDownloadDialog
            open={!!anonymous && !anonymous.waiting}
            onCancel={() => setAnonymous(null)}
            onContinue={() => {
              setAnonymous(null);
              if (anonymous) void commit(anonymous.items, anonymous.options);
            }}
            onLogin={() => {
              setAnonymous((a) => a && { ...a, waiting: true });
              useUi.getState().setLoginOpen(true);
            }}
          />
          <DownloadOptionsDialog
            open={optsOpen}
            session={session}
            items={selectedItems}
            onCancel={() => setOptsOpen(false)}
            onConfirm={afterOptions}
          />
        </>
      )}
    </div>
  );
}
