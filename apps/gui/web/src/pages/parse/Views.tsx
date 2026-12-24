/**
 * 封面卡片视图与树视图。卡片有两种样式（设置 → 外观 → 卡片样式，默认跟随主题风格）：标题叠在封面上（沉浸感强）/ 标题在封面下方（信息更清楚）。
 * 两个视图共用同一份会话数据；切换时，可见条目的封面以共享元素过渡（layoutId）
 * 从一个视图"飞"到另一个视图的对应位置，帮助用户理解"这是同一批条目"（ADR-008 的布局动画）。
 */
import { memo, useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, Checkbox, Text, Tooltip, makeStyles, mergeClasses, shorthands, tokens } from "@fluentui/react-components";
import {
  ChevronDown16Regular,
  ChevronRight16Regular,
  ErrorCircle20Regular,
  ArrowClockwise16Regular,
  Checkmark12Filled,
  Location16Filled,
} from "@fluentui/react-icons";
import { motion } from "motion/react";
import { timeLabelOf, type ParseItem, type ParseSession, type ParseSource } from "../../model/parse";
import { fmtDuration, fmtTime } from "../../util/format";
import { Cover, CoverPill } from "../../components/Cover";
import { FlagBadges, LibIcon, QualityBadge } from "../../components/LibBadge";
import { PAGE_PAD } from "../../components/PageTitle";
import { VirtualRows } from "../../components/VirtualRows";
import { useMarquee, type MarqueePhase } from "../../components/marquee";
import { useParse, useUi, type TreeColumnKey } from "../../store";
import { Pager, isPaged } from "./Pager";
import { InteractiveBar } from "./InteractiveBranch";
import { menuKey, menuProps, type OpenMenu } from "./ItemMenu";
import { useNotify } from "../../components/notify";
import { COLUMN_GAP, TreeHeader, durationOf, gridTemplate, sortItems } from "./treeColumns";
import { cardRows, rowIndexOf, selectableIds, treeRows, triState, type Row } from "./rows";
import { layoutSpring } from "../../theme/motion";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  cardsRow: { display: "grid", gap: "14px", height: "100%", paddingBottom: "14px" },
  // 无底框卡片的选中描边画在封面外圈，上边让出它的宽度，第一行才不会被分组标题盖住
  cardsRowFlat: { paddingTop: "4px", paddingBottom: "10px" },
  card: {
    position: "relative",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    boxShadow: "var(--b23-shadow)",
    cursor: "pointer",
    overflow: "hidden",
    display: "flex",
    flexDirection: "column",
    transitionProperty: "transform, background",
    transitionDuration: tokens.durationFast,
    ":hover": { background: "var(--b23-card-hover)" },
    ":hover .b23-check": { opacity: 1 },
    ":focus-visible .b23-check": { opacity: 1 },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "2px" },
    // 用 Tab 往回走时让开吸顶的分组标题
    scrollMarginTop: "52px",
    // 选中描边画在最上层（封面之上），叠加样式下也能完整显示
    "::after": {
      content: '""',
      position: "absolute",
      inset: 0,
      borderRadius: "inherit",
      boxShadow: "inset 0 0 0 2px transparent",
      pointerEvents: "none",
      zIndex: 3,
      transitionProperty: "box-shadow, background",
      transitionDuration: tokens.durationFast,
    },
  },
  cardSel: {
    "::after": {
      boxShadow: "inset 0 0 0 2px var(--b23-brand), inset 0 0 0 3px rgba(255,255,255,.35)",
      background: "color-mix(in srgb, var(--b23-brand) 8%, transparent)",
    },
  },
  cardDisabled: { cursor: "not-allowed", opacity: 0.7 },
  coverWrap: { position: "relative", aspectRatio: "16 / 9", overflow: "hidden", borderRadius: "var(--b23-r-l) var(--b23-r-l) 0 0" },
  coverOnly: { borderRadius: "var(--b23-r-l)" },
  coverFill: { position: "absolute", inset: 0 },
  check: {
    position: "absolute",
    top: "4px",
    right: "4px",
    opacity: 0,
    transitionProperty: "opacity",
    transitionDuration: tokens.durationFast,
    background: "transparent",
    borderRadius: "6px",
  },
  checkOn: { opacity: 1 },
  // 尺寸、颜色与 Fluent 的 Checkbox 一致：32px 的点击范围，中间 16px 的方框
  pick: { width: "32px", height: "32px", display: "grid", placeItems: "center", flexShrink: 0, cursor: "pointer" },
  pickBox: {
    width: "16px",
    height: "16px",
    boxSizing: "border-box",
    display: "grid",
    placeItems: "center",
    border: `1px solid ${tokens.colorNeutralStrokeAccessible}`,
    borderRadius: tokens.borderRadiusSmall,
    color: tokens.colorNeutralForegroundInverted,
  },
  pickBoxOn: { background: tokens.colorCompoundBrandBackground, ...shorthands.borderColor(tokens.colorCompoundBrandBackground) },
  pickBoxDisabled: { ...shorthands.borderColor(tokens.colorNeutralStrokeDisabled) },
  cardText: { padding: "8px 10px 10px", display: "grid", gap: "4px", minHeight: 0 },
  // 无底框卡片（简约）：只有封面与文字，选中时封面外圈描边
  cardFlat: {
    background: "transparent",
    boxShadow: "none",
    overflow: "visible",
    ":hover": { background: "transparent" },
    ":hover .b23-cover": { filter: "brightness(.96)" },
    "::after": { display: "none" },
  },
  coverFlat: { borderRadius: "var(--b23-r-l)", boxShadow: "var(--b23-shadow)", transitionProperty: "box-shadow, filter", transitionDuration: tokens.durationFast },
  coverFlatSel: { boxShadow: "0 0 0 2px var(--b23-canvas), 0 0 0 4px var(--b23-brand)" },
  cardTextFlat: { padding: "8px 2px 0" },
  title: {
    fontSize: tokens.fontSizeBase300,
    lineHeight: "18px",
    overflow: "hidden",
    display: "-webkit-box",
    WebkitLineClamp: 1,
    WebkitBoxOrient: "vertical",
  },
  overlayText: {
    position: "absolute",
    left: 0,
    right: 0,
    bottom: 0,
    padding: "28px 10px 8px",
    // 标题所在的高度就要够暗，白字压在浅色封面上才看得清
    background: "linear-gradient(transparent, rgba(0,0,0,.28) 14%, rgba(0,0,0,.6) 36%, rgba(0,0,0,.78))",
    color: "#fff",
  },
  badges: { display: "flex", gap: "4px", flexWrap: "nowrap", overflow: "hidden", minHeight: "20px", alignItems: "center" },
  // 链接指向的条目：序号旁边一个定位图标（不带文字）
  target: {
    position: "absolute",
    top: "5px",
    width: "20px",
    height: "20px",
    display: "grid",
    placeItems: "center",
    borderRadius: "999px",
    background: tokens.colorBrandBackground,
    color: tokens.colorNeutralForegroundOnBrand,
  },
  boxWrap: { position: "relative", height: "100%", overflow: "hidden" },
  marquee: {
    position: "absolute",
    pointerEvents: "none",
    zIndex: 5,
    border: "1px solid var(--b23-brand)",
    background: "color-mix(in srgb, var(--b23-brand) 14%, transparent)",
    borderRadius: "2px",
  },
  // 从全局搜索跳到某个条目时闪一下
  flash: {
    animationName: { "0%": { outline: "3px solid var(--b23-brand)" }, "100%": { outline: "3px solid transparent" } },
    animationDuration: "1.8s",
    animationTimingFunction: "ease-out",
  },
  groupHead: {
    height: "100%",
    display: "flex",
    alignItems: "center",
    gap: "8px",
    background: "var(--b23-canvas)",
    borderBottom: "1px solid transparent",
  },
  // 列表视图：左右留白与条目行一致，各级勾选框在一条竖线上
  groupHeadTree: { padding: "0 10px" },
  groupHeadStuck: { borderBottomColor: "var(--b23-stroke)", boxShadow: "0 6px 8px -8px rgba(0,0,0,.25)" },
  groupTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold },
  muted: { color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200 },
  ellipsis: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  fixed: { flexShrink: 0, whiteSpace: "nowrap" },
  sourceRow: {
    height: "calc(100% - 10px)",
    marginTop: "10px",
    display: "flex",
    alignItems: "center",
    gap: "12px",
    // 加上 1px 边框，勾选框与条目行的对齐
    padding: "0 12px 0 9px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid var(--b23-stroke)",
  },
  sourceThumb: { width: "64px", height: "36px", borderRadius: "var(--b23-r-s)", overflow: "hidden", flexShrink: 0 },
  parentHead: { height: "100%", display: "flex", alignItems: "center", gap: "8px" },
  // 相邻两行之间留 2px，选中的行各自是完整的圆角块
  treeRow: {
    height: "calc(100% - 2px)",
    margin: "1px 0",
    display: "grid",
    columnGap: COLUMN_GAP,
    alignItems: "center",
    padding: "0 10px",
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "-2px" },
    scrollMarginTop: "48px",
  },
  treeRowSel: {
    background: "color-mix(in srgb, var(--b23-brand) 10%, transparent)",
    ":hover": { background: "color-mix(in srgb, var(--b23-brand) 16%, transparent)" },
  },
  treeRowDisabled: { opacity: 0.6, cursor: "not-allowed" },
  treeCheck: { display: "flex", alignItems: "center", justifyContent: "center", alignSelf: "stretch", height: "auto" },
  treeThumb: { width: "48px", height: "27px", borderRadius: "var(--b23-r-s)", overflow: "hidden", flexShrink: 0, position: "relative" },
  treeBadges: { display: "flex", alignItems: "center", gap: "4px", overflow: "hidden" },
  treeTitle: { flex: 1, minWidth: 0 },
  // 多P稿件：标题放不下时截断，后面的分P数量保持完整
  treeParentTitle: { flex: "0 1 auto", fontWeight: tokens.fontWeightSemibold },
  num: { textAlign: "right", whiteSpace: "nowrap", color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums", fontSize: tokens.fontSizeBase200 },
  chev: {
    width: "24px",
    height: "24px",
    padding: 0,
    border: 0,
    display: "grid",
    placeItems: "center",
    flexShrink: 0,
    color: "inherit",
    background: "transparent",
    borderRadius: "var(--b23-r-s)",
    cursor: "pointer",
    ":hover": { background: "var(--b23-inset-hover)" },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}` },
  },
  chevGap: { width: "24px", flexShrink: 0 },
});

interface ViewProps {
  session: ParseSession;
  selection: ReadonlySet<string>;
  onToggle: (ids: string[], on: boolean) => void;
  /** 点击单个条目：普通点击只选这一项、Ctrl 切换、Shift 连续选择；toggle 表示点的是复选框 */
  onPick: (id: string, m: PickMods) => void;
  /** 框选：hits 是框内的条目，additive 表示按住了 Ctrl / Shift */
  onBox: (hits: Set<string>, additive: boolean, phase: MarqueePhase) => void;
  /** 打开条目的右键菜单 */
  onMenu: OpenMenu;
  /** 滚动到某个条目（nonce 变化时执行）；flash 时让它闪一下 */
  focus?: { id: string; nonce: number; flash?: boolean } | null;
  /** 只在视图切换的那一刻开启 layoutId，避免滚动时触发布局动画 */
  morph: boolean;
  overlayTitles: boolean;
  /** 无底框卡片（只在标题位于封面下方时生效） */
  flat?: boolean;
  query: string;
}

export interface PickMods {
  ctrl: boolean;
  shift: boolean;
  toggle?: boolean;
  /** 可选条目在屏幕上的顺序（列表视图排序、收起之后与会话里的顺序不同），Shift 连续选择按它取区间 */
  order?: string[];
}

const mods = (e: React.MouseEvent | React.KeyboardEvent, toggle = false): PickMods => ({ ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey, toggle });

/** 焦点在条目上时，空格 / 回车 = 切换这一项；带 Ctrl 等修饰键的回车留给全局快捷键（Ctrl+Enter 下载） */
function pickKey(e: React.KeyboardEvent, disabled: boolean, pick: (m: PickMods) => void) {
  if (e.key !== " " && e.key !== "Enter") return;
  if (e.key === "Enter" && (e.ctrlKey || e.metaKey || e.altKey)) return;
  e.preventDefault();
  if (!disabled) pick(mods(e, true));
}

/**
 * 条目上的勾选框：点它 = 切换这一项，不影响其他已选条目。
 * 这里只画出样子：焦点、按键、读屏都在整张卡片 / 整行（role="checkbox"）上，不单独占一个 Tab 位。
 * 不用 Fluent 的 Checkbox：长列表滚动时每行都要新建，它的开销占了相当一部分。
 */
function PickBox({ checked, disabled = false, className, onPick }: { checked: boolean; disabled?: boolean; className: string; onPick: (m: PickMods) => void }) {
  const s = useStyles();
  return (
    <span
      className={mergeClasses(s.pick, className)}
      data-no-marquee
      onClick={(e) => {
        e.stopPropagation();
        if (!disabled) onPick(mods(e, true));
      }}
    >
      <span className={mergeClasses(s.pickBox, checked && s.pickBoxOn, disabled && s.pickBoxDisabled)}>{checked && <Checkmark12Filled />}</span>
    </span>
  );
}

/** 展开 / 收起箭头；没有可以展开的内容（或正在筛选，全部展开着）时不传 onClick，只占位置 */
function Chevron({ title, collapsed, onClick }: { title: string; collapsed: boolean; onClick?: () => void }) {
  const s = useStyles();
  if (!onClick) return <span className={s.chevGap} />;
  return (
    <button
      type="button"
      className={s.chev}
      aria-expanded={!collapsed}
      aria-label={tr`${collapsed ? tr`展开` : tr`收起`}：${title}`}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
    >
      {collapsed ? <ChevronRight16Regular /> : <ChevronDown16Regular />}
    </button>
  );
}

/** 框选外壳：包住虚拟列表，画出选框；列表内禁止文本选择，拖动一律是框选 */
function BoxSelect({ onBox, children }: { onBox: ViewProps["onBox"]; children: (setEl: (el: HTMLDivElement | null) => void) => React.ReactNode }) {
  const s = useStyles();
  const [el, setEl] = useState<HTMLDivElement | null>(null);
  const box = useMarquee(el, onBox);
  return (
    <div className={s.boxWrap} style={{ userSelect: "none" }}>
      {children(setEl)}
      {box && <div className={s.marquee} style={box} />}
    </div>
  );
}

/** 封面容器：morph 时带 layoutId */
function Morph({ id, morph, className, children }: { id: string; morph: boolean; className?: string; children: React.ReactNode }) {
  if (!morph) return <div className={className}>{children}</div>;
  return (
    <motion.div layoutId={`cv-${id}`} className={className} transition={layoutSpring} style={{ borderRadius: 8 }}>
      {children}
    </motion.div>
  );
}

const ItemCard = memo(function ItemCard({
  it,
  selected,
  onPick,
  onMenu,
  morph,
  overlay,
  flat,
  flash,
}: {
  it: ParseItem;
  selected: boolean;
  onPick: ViewProps["onPick"];
  onMenu: OpenMenu;
  morph: boolean;
  overlay: boolean;
  flat: boolean;
  flash?: boolean;
}) {
  const s = useStyles();
  const disabled = it.access === "invalid";
  const badges = (
    <>
      <LibIcon status={it.lib} note={it.libNote} progress={it.progress} />
      <QualityBadge quality={it.quality} onDark={overlay} />
      <FlagBadges flags={it.flags} access={it.access} onDark={overlay} />
    </>
  );
  return (
    <div
      className={mergeClasses(s.card, selected && s.cardSel, disabled && s.cardDisabled, flat && s.cardFlat, flash && s.flash)}
      data-sel-id={disabled ? undefined : it.id}
      onClick={(e) => !disabled && onPick(it.id, mods(e))}
      onMouseDown={(e) => e.shiftKey && e.preventDefault() /* Shift 连续选择时不要顺带选中文字 */}
      role="checkbox"
      aria-checked={selected}
      aria-disabled={disabled}
      tabIndex={0}
      onKeyDown={(e) => menuKey(e, it, onMenu) || pickKey(e, disabled, (m) => onPick(it.id, m))}
      {...menuProps(it, onMenu)}
    >
      <div className={mergeClasses("b23-cover", s.coverWrap, overlay && s.coverOnly, flat && s.coverFlat, flat && selected && s.coverFlatSel)}>
        <Morph id={it.id} morph={morph} className={s.coverFill}>
          <Cover url={it.cover} dim={disabled} />
        </Morph>
        <CoverPill style={{ top: 6, left: 6 }}>#{it.order}</CoverPill>
        {it.isTarget && (
          <Tooltip content={tr`链接指向的条目`} relationship="label">
            <span className={s.target} style={{ left: String(it.order).length * 7 + 30 }}>
              <Location16Filled style={{ width: 13, height: 13 }} />
            </span>
          </Tooltip>
        )}
        {!disabled && <PickBox checked={selected} className={mergeClasses("b23-check", s.check, selected && s.checkOn)} onPick={(m) => onPick(it.id, m)} />}
        {overlay && (
          <div className={s.overlayText}>
            <div className={s.title} style={{ fontWeight: 600 }} title={it.title}>{it.title}</div>
            <div className={s.badges} style={{ marginTop: 4 }}>
              {badges}
            </div>
          </div>
        )}
        {/* 时长固定在封面右下角（叠加样式下与徽标同一行） */}
        {/* 剧情节点等没有时长信息的不显示 */}
        {it.duration > 0 && <CoverPill style={{ bottom: overlay ? 9 : 6, right: overlay ? 8 : 6, zIndex: 2 }}>{fmtDuration(it.duration)}</CoverPill>}
      </div>
      {!overlay && (
        <div className={mergeClasses(s.cardText, flat && s.cardTextFlat)}>
          <div className={s.title} title={it.title}>{it.title}</div>
          <div className={s.badges}>{badges}</div>
        </div>
      )}
    </div>
  );
});

function SourceRow({ src, leaves, selection, onToggle, sessionId, collapsed, onCollapse }: {
  src: ParseSource;
  leaves: ParseItem[];
  selection: ReadonlySet<string>;
  onToggle: ViewProps["onToggle"];
  sessionId: string;
  collapsed: boolean;
  onCollapse?: () => void;
}) {
  const s = useStyles();
  const retrySource = useParse((x) => x.retrySource);
  const notify = useNotify();
  const ids = selectableIds(leaves);
  const st = triState(ids, selection);
  // 解析失败（或正在重试）的来源没有条目：勾选框与箭头只留出位置，各来源的缩略图与标题仍对齐
  const empty = !src.groups.length;
  return (
    <div className={s.sourceRow}>
      {empty ? (
        <span style={{ width: 32, flexShrink: 0 }} />
      ) : (
        <Checkbox checked={st} disabled={!ids.length} onChange={() => onToggle(ids, st !== true)} aria-label={tr`全选：${src.title}`} />
      )}
      <Chevron title={src.title} collapsed={collapsed} onClick={empty ? undefined : onCollapse} />
      <div className={s.sourceThumb}>
        {src.state === "failed" ? (
          <div style={{ height: "100%", display: "grid", placeItems: "center", background: tokens.colorStatusDangerBackground1 }}>
            <ErrorCircle20Regular color={tokens.colorStatusDangerForeground1} />
          </div>
        ) : (
          <Cover url={src.cover} size="small" />
        )}
      </div>
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text weight="semibold" truncate wrap={false} block>
          {src.title}
        </Text>
        <div className={mergeClasses(s.muted, s.ellipsis)}>
          {src.state === "failed" ? (
            <span style={{ color: tokens.colorStatusDangerForeground1 }} title={src.error}>{src.error}</span>
          ) : (
            <>
              {src.kindLabel}
              {src.upName && ` · ${src.upName}`}
              {!empty && tr` · ${leaves.length} 项`}
              {src.interactive && !src.interactive.count && tr` · 互动视频，要先读取剧情分支`}
              {!empty && src.state !== "loaded" && tr` · 已加载 ${src.pagesLoaded ?? 0}/${src.pagesTotal ?? "?"} 页`}
            </>
          )}
        </div>
      </div>
      {isPaged(src) && <Pager src={src} sessionId={sessionId} compact />}
      {src.state !== "failed" && <InteractiveBar src={src} sessionId={sessionId} compact />}
      {src.state === "failed" && (
        <Button size="small" icon={<ArrowClockwise16Regular />} onClick={() => void retrySource(sessionId, src.id).catch((e: unknown) => notify.error(e, tr`重新解析失败`))}>
          {tr`重试`}
        </Button>
      )}
    </div>
  );
}

function GroupHead({ title, count, ids, selection, onToggle, stuck, tree, collapsed = false, onCollapse }: {
  title: string;
  /** 上一行的来源信息里已经有同样的数量时不传 */
  count?: number;
  ids: string[];
  selection: ReadonlySet<string>;
  onToggle: ViewProps["onToggle"];
  stuck: boolean;
  /** 列表视图：可以展开 / 收起 */
  tree?: boolean;
  collapsed?: boolean;
  onCollapse?: () => void;
}) {
  const s = useStyles();
  const st = triState(ids, selection);
  return (
    <div className={mergeClasses(s.groupHead, tree && s.groupHeadTree, stuck && s.groupHeadStuck)} data-no-marquee>
      <Checkbox checked={st} disabled={!ids.length} onChange={() => onToggle(ids, st !== true)} aria-label={tr`全选：${title}`} />
      {tree && <Chevron title={title} collapsed={collapsed} onClick={onCollapse} />}
      <span className={mergeClasses(s.groupTitle, s.ellipsis)}>{title}</span>
      {count !== undefined && <span className={mergeClasses(s.muted, s.fixed)}>{tr`${count} 项`}</span>}
    </div>
  );
}

/** 批量解析里，来源只有一个分组时两行的数量相同，只在来源那一行写 */
const groupCount = (session: ParseSession, r: Extract<Row, { kind: "group" }>) =>
  session.sources.length > 1 && r.src.groups.length === 1 ? undefined : r.leaves.length;

/** 元素的宽度；量到之前是 null（首帧绘制之前就会量到） */
function useWidth(ref: React.RefObject<HTMLDivElement | null>): number | null {
  const [w, setW] = useState<number | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    setW(el.clientWidth);
    const ro = new ResizeObserver((e) => setW(e[0].contentRect.width));
    ro.observe(el);
    return () => ro.disconnect();
  }, [ref]);
  return w;
}

/** 收起的来源、分组、多P稿件：两个视图共用一份，离开解析页再回来也保留 */
function useCollapsed() {
  const collapsed = useParse((x) => x.collapsed);
  const setCollapsed = useParse((x) => x.setCollapsed);
  return [collapsed, (id: string) => setCollapsed([id], !collapsed.has(id))] as const;
}

/** 批量解析里每个来源各成一段 */
const isSource = (r: Row) => r.kind === "source";

export function CardView({ session, selection, onToggle, onPick, onBox, onMenu, focus, morph, overlayTitles, flat = false, query }: ViewProps) {
  const s = useStyles();
  // 卡片视图只能收起批量解析中的来源
  const [collapsed, toggleCollapse] = useCollapsed();
  const wrap = useRef<HTMLDivElement>(null);
  const width = useWidth(wrap);
  const inner = (width ?? 800) - PAGE_PAD.x * 2;
  const cols = Math.max(2, Math.floor((inner + 14) / (216 + 14)));
  const cardW = (inner - (cols - 1) * 14) / cols;
  const cardH = cardW * (9 / 16) + (overlayTitles ? 0 : 58) + 14;
  const q = query.trim().toLowerCase();
  const rows = useMemo(() => cardRows(session, cols, q, collapsed), [session, cols, q, collapsed]);
  // Shift 连续选择按屏幕上的顺序，不选中收起的来源里的条目；放在 ref 里，回调不变（卡片是 memo 的）
  const shown = useRef<string[]>([]);
  shown.current = useMemo(() => selectableIds(rows.flatMap((r) => (r.kind === "cards" ? r.items : []))), [rows]);
  const pick = useCallback((id: string, m: PickMods) => onPick(id, { ...m, order: shown.current }), [onPick]);
  const estimate = useCallback(
    (r: Row) => (r.kind === "cards" ? cardH : r.kind === "group" ? 48 : r.kind === "source" ? 76 : 40),
    [cardH],
  );
  const isSticky = useCallback((r: Row) => r.kind === "group", []);
  // 量到宽度、列数定下来之后才定位，否则会按错误的列数滚动
  const measured = width !== null;
  const scrollTo = useMemo(() => (measured && focus ? { index: rowIndexOf(rows, focus.id), nonce: focus.nonce } : null), [measured, focus, rows]);

  return (
    <div ref={wrap} style={{ height: "100%" }}>
      <BoxSelect onBox={onBox}>
        {(setEl) => (
      <VirtualRows
        rows={rows}
        rowKey={(r) => r.key}
        estimate={estimate}
        isSticky={isSticky}
        isBoundary={isSource}
        // 一行好几张卡片，封面也大：只多渲染两行
        overscan={2}
        measureKey={`${cols}-${Math.round(cardH)}-${collapsed.size}`}
        onScrollEl={setEl}
        scrollTo={scrollTo}
        // 各标签页、两个视图分别记住滚动位置
        scrollKey={`${session.id}:cards`}
        condition={q}
        render={(r, { stuck }) => {
          switch (r.kind) {
            case "source":
              return (
                <SourceRow
                  src={r.src}
                  leaves={r.leaves}
                  selection={selection}
                  onToggle={onToggle}
                  sessionId={session.id}
                  collapsed={collapsed.has(r.src.id)}
                  onCollapse={q ? undefined : () => toggleCollapse(r.src.id)}
                />
              );
            case "group":
              return <GroupHead title={r.group.title} count={groupCount(session, r)} ids={selectableIds(r.leaves)} selection={selection} onToggle={onToggle} stuck={stuck} />;
            case "parent": {
              const ids = selectableIds(r.leaves);
              const st = triState(ids, selection);
              return (
                <div className={s.parentHead} onContextMenu={menuProps(r.item, onMenu).onContextMenu} onKeyDown={(e) => void menuKey(e, r.item, onMenu)}>
                  <Checkbox checked={st} disabled={!ids.length} onChange={() => onToggle(ids, st !== true)} aria-label={tr`全选：${r.item.title}`} />
                  <Text weight="semibold" truncate wrap={false} title={r.item.title} style={{ minWidth: 0 }}>
                    {r.item.title}
                  </Text>
                  <span className={mergeClasses(s.muted, s.fixed)}>{tr`${r.leaves.length} 个分P`}</span>
                  <LibIcon status={r.item.lib} note={r.item.libNote} progress={r.item.progress} />
                  <QualityBadge quality={r.item.quality} />
                </div>
              );
            }
            case "cards":
              return (
                <div className={mergeClasses(s.cardsRow, flat && !overlayTitles && s.cardsRowFlat)} style={{ gridTemplateColumns: `repeat(${cols}, 1fr)` }}>
                  {r.items.map((it) => (
                    <ItemCard
                      key={it.id}
                      it={it}
                      selected={selection.has(it.id)}
                      onPick={pick}
                      onMenu={onMenu}
                      morph={morph}
                      overlay={overlayTitles}
                      flat={flat && !overlayTitles}
                      flash={!!focus?.flash && focus.id === it.id}
                    />
                  ))}
                </div>
              );
            default:
              return null;
          }
        }}
      />
        )}
      </BoxSelect>
    </div>
  );
}

export function TreeView({ session, selection, onToggle, onPick, onBox, onMenu, focus, morph, query }: ViewProps) {
  const s = useStyles();
  const [collapsed, toggleCollapse] = useCollapsed();
  const prefs = useUi((x) => x.treeColumns);
  const cols = useMemo(() => prefs.filter((p) => p.show).map((p) => p.key), [prefs]);
  const template = gridTemplate(cols);
  const savedSort = useParse((x) => x.sort[session.id]);
  const setSort = useParse((x) => x.setSort);
  // 排序的那一列被隐藏后按原来的顺序显示，否则看不出为什么是这个顺序，也没有表头可以点回来
  const sort = savedSort && cols.includes(savedSort.key) ? savedSort : null;
  // 点表头：升序 → 降序 → 恢复原顺序
  const onSort = (k: TreeColumnKey) => setSort(session.id, sort?.key !== k ? { key: k, dir: "asc" } : sort.dir === "asc" ? { key: k, dir: "desc" } : null);
  // 排序只在各分组内进行，不打乱分组与分P
  const sorted = useMemo<ParseSession>(
    () => (sort ? { ...session, sources: session.sources.map((src) => ({ ...src, groups: src.groups.map((g) => ({ ...g, items: sortItems(g.items, sort) })) })) } : session),
    [session, sort],
  );
  // "时间"列的含义随来源变化：收藏夹是收藏时间、历史记录是观看时间……混在一起时就叫"时间"
  const timeLabel = useMemo(() => {
    const labels = [...new Set(session.sources.map(timeLabelOf))];
    return labels.length === 1 ? labels[0] : tr`时间`;
  }, [session]);
  const q = query.trim().toLowerCase();
  const rows = useMemo(() => treeRows(sorted, collapsed, q), [sorted, collapsed, q]);
  // 屏幕上的顺序，Shift 连续选择用
  const shown = useMemo(() => selectableIds(rows.flatMap((r) => (r.kind === "item" ? [r.item] : []))), [rows]);
  const estimate = useCallback((r: Row) => (r.kind === "source" ? 76 : r.kind === "group" ? 44 : 40), []);
  const isSticky = useCallback((r: Row) => r.kind === "group", []);
  const scrollTo = useMemo(() => (focus ? { index: rowIndexOf(rows, focus.id), nonce: focus.nonce } : null), [focus, rows]);
  // 有多P稿件时，每一行的标题前面都留出展开箭头的位置，上下才能对齐；没有就让给标题
  const hasParts = useMemo(() => session.sources.some((src) => src.groups.some((g) => g.items.some((i) => i.parts))), [session]);

  /** 一行的各列（标题列里带缩进、展开箭头、缩略图） */
  const cells = (it: ParseItem, depth: number, opts: { parent?: boolean; disabled?: boolean; partCount?: number }) =>
    cols.map((k) => {
      switch (k) {
        case "order":
          return (
            <span key={k} className={s.num}>
              #{it.order}
            </span>
          );
        case "title":
          return (
            <span key={k} style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0, paddingLeft: Math.max(0, depth - 1) * 20 }}>
              {hasParts && <Chevron title={it.title} collapsed={collapsed.has(it.id)} onClick={opts.parent && !q ? () => toggleCollapse(it.id) : undefined} />}
              <Morph id={it.id} morph={morph && !opts.parent} className={s.treeThumb}>
                <Cover url={it.cover} size="small" dim={opts.disabled} />
              </Morph>
              <span className={mergeClasses(s.treeTitle, s.ellipsis, opts.parent && s.treeParentTitle)} title={it.title}>
                {it.isTarget && (
                  <Tooltip content={tr`链接指向的条目`} relationship="label">
                    <Location16Filled color="var(--b23-brand-fg)" style={{ verticalAlign: "-3px", marginRight: 4 }} />
                  </Tooltip>
                )}
                {it.title}
              </span>
              {opts.parent && <span className={mergeClasses(s.muted, s.fixed)}>{opts.partCount}{tr` 个分P`}</span>}
            </span>
          );
        case "flags":
          return (
            <span key={k} className={s.treeBadges}>
              <FlagBadges flags={it.flags} access={it.access} />
            </span>
          );
        case "lib":
          return (
            <span key={k} className={s.treeBadges}>
              <LibIcon status={it.lib} note={it.libNote} progress={it.progress} />
              <QualityBadge quality={it.quality} />
            </span>
          );
        case "duration":
          return (
            <span key={k} className={s.num}>
              {durationOf(it) > 0 ? fmtDuration(durationOf(it)) : "—"}
            </span>
          );
        case "time":
          return (
            <span key={k} className={s.num}>
              {it.time ? fmtTime(it.time) : "—"}
            </span>
          );
        case "up":
          return (
            <span key={k} className={mergeClasses(s.muted, s.ellipsis)} title={it.up}>
              {it.up ?? "—"}
            </span>
          );
      }
    });

  return (
    <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
      {/* 缩略图 48、展开箭头 24，后面各有 8 的间距 */}
      <TreeHeader timeLabel={timeLabel} titleInset={(hasParts ? 32 : 0) + 56} sort={sort} onSort={onSort} />
      <div style={{ flex: 1, minHeight: 0 }}>
        <BoxSelect onBox={onBox}>
          {(setEl) => (
            <VirtualRows
              rows={rows}
              rowKey={(r) => r.key}
              estimate={estimate}
              isSticky={isSticky}
              isBoundary={isSource}
              measureKey={`${collapsed.size}:${template}`}
              onScrollEl={setEl}
              scrollTo={scrollTo}
              scrollKey={`${session.id}:tree`}
              condition={q}
              render={(r, { stuck }) => {
                switch (r.kind) {
                  case "source":
                    return (
                      <SourceRow
                        src={r.src}
                        leaves={r.leaves}
                        selection={selection}
                        onToggle={onToggle}
                        sessionId={session.id}
                        collapsed={collapsed.has(r.src.id)}
                        onCollapse={q ? undefined : () => toggleCollapse(r.src.id)}
                      />
                    );
                  case "group":
                    return (
                      <GroupHead
                        title={r.group.title}
                        count={groupCount(session, r)}
                        ids={selectableIds(r.leaves)}
                        selection={selection}
                        onToggle={onToggle}
                        stuck={stuck}
                        tree
                        collapsed={collapsed.has(r.group.id)}
                        onCollapse={q ? undefined : () => toggleCollapse(r.group.id)}
                      />
                    );
                  case "parent": {
                    const ids = selectableIds(r.leaves);
                    const st = triState(ids, selection);
                    return (
                      // 这一行本身不是可以下载的条目：点它展开 / 收起，选择由勾选框负责
                      <div
                        className={mergeClasses(s.treeRow, st === true && s.treeRowSel)}
                        style={{ gridTemplateColumns: template, cursor: q ? "default" : undefined }}
                        onClick={q ? undefined : () => toggleCollapse(r.item.id)}
                        onContextMenu={menuProps(r.item, onMenu).onContextMenu}
                        onKeyDown={(e) => void menuKey(e, r.item, onMenu)}
                      >
                        <span className={s.treeCheck} onClick={(e) => e.stopPropagation()}>
                          <Checkbox checked={st} disabled={!ids.length} onChange={() => onToggle(ids, st !== true)} aria-label={tr`全选：${r.item.title}`} />
                        </span>
                        {cells(r.item, r.depth, { parent: true, partCount: r.leaves.length })}
                      </div>
                    );
                  }
                  case "item": {
                    const it = r.item;
                    const on = selection.has(it.id);
                    const disabled = it.access === "invalid";
                    const pick = (m: PickMods) => onPick(it.id, { ...m, order: shown });
                    return (
                      <div
                        className={mergeClasses(s.treeRow, on && s.treeRowSel, disabled && s.treeRowDisabled, focus?.flash && focus.id === it.id && s.flash)}
                        data-sel-id={disabled ? undefined : it.id}
                        style={{ gridTemplateColumns: template }}
                        onClick={(e) => !disabled && pick(mods(e))}
                        onMouseDown={(e) => e.shiftKey && e.preventDefault()}
                        role="checkbox"
                        aria-checked={on}
                        aria-disabled={disabled}
                        tabIndex={0}
                        onKeyDown={(e) => menuKey(e, it, onMenu) || pickKey(e, disabled, pick)}
                        {...menuProps(it, onMenu)}
                      >
                        <PickBox checked={on} disabled={disabled} className={s.treeCheck} onPick={pick} />
                        {cells(it, r.depth, { disabled })}
                      </div>
                    );
                  }
                  default:
                    return null;
                }
              }}
            />
          )}
        </BoxSelect>
      </div>
    </div>
  );
}
