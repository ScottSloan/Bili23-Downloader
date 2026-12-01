/**
 * 封面卡片视图与树视图。卡片有两种样式（设置 → 外观 → 卡片样式）：标题叠在封面上（默认，沉浸感强）/ 标题在封面下方（信息更清楚）。
 * 两个视图共用同一份会话数据；切换时，可见条目的封面以共享元素过渡（layoutId）
 * 从一个视图"飞"到另一个视图的对应位置，帮助用户理解"这是同一批条目"（ADR-008 的布局动画）。
 */
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button, Checkbox, Text, Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import {
  ChevronDown16Regular,
  ChevronRight16Regular,
  ErrorCircle20Regular,
  ArrowClockwise16Regular,
  Location16Filled,
  ArrowDown16Regular,
} from "@fluentui/react-icons";
import { motion } from "motion/react";
import type { ParseItem, ParseSession, ParseSource } from "../../mock/parse";
import { fmtDuration } from "../../mock/rand";
import { Cover } from "../../components/Cover";
import { FlagBadges, LibBadge } from "../../components/LibBadge";
import { VirtualRows } from "../../components/VirtualRows";
import { cardRows, leafIdsOfGroup, leafIdsOfItem, leafIdsOfSource, selectableIds, treeRows, triState, type Row } from "./rows";
import { layoutSpring } from "../../theme/motion";

const useStyles = makeStyles({
  cardsRow: { display: "grid", gap: "14px", height: "100%", paddingBottom: "14px" },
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
  pill: {
    position: "absolute",
    padding: "1px 6px",
    borderRadius: "999px",
    background: "rgba(0,0,0,.55)",
    color: "#fff",
    fontSize: "11px",
    lineHeight: "18px",
    fontVariantNumeric: "tabular-nums",
    backdropFilter: "blur(6px)",
  },
  check: {
    position: "absolute",
    top: "4px",
    right: "4px",
    opacity: 0,
    transitionProperty: "opacity",
    transitionDuration: tokens.durationFast,
    background: "rgba(255,255,255,.85)",
    borderRadius: "6px",
  },
  checkOn: { opacity: 1 },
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
    background: "linear-gradient(transparent, rgba(0,0,0,.78))",
    color: "#fff",
  },
  badges: { display: "flex", gap: "4px", flexWrap: "nowrap", overflow: "hidden", minHeight: "20px", alignItems: "center" },
  target: {
    position: "absolute",
    top: "6px",
    left: "6px",
    display: "flex",
    alignItems: "center",
    gap: "2px",
    padding: "1px 7px 1px 5px",
    borderRadius: "999px",
    background: "var(--b23-brand)",
    color: "#fff",
    fontSize: "11px",
    lineHeight: "18px",
  },
  groupHead: {
    height: "100%",
    display: "flex",
    alignItems: "center",
    gap: "8px",
    background: "var(--b23-canvas)",
    borderBottom: "1px solid transparent",
  },
  groupHeadStuck: { borderBottomColor: "var(--b23-stroke)", boxShadow: "0 6px 8px -8px rgba(0,0,0,.25)" },
  groupTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold },
  muted: { color: tokens.colorNeutralForeground3, fontSize: tokens.fontSizeBase200 },
  sourceRow: {
    height: "calc(100% - 10px)",
    marginTop: "10px",
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: "0 12px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid var(--b23-stroke)",
  },
  sourceThumb: { width: "64px", height: "36px", borderRadius: "var(--b23-r-s)", overflow: "hidden", flexShrink: 0 },
  parentHead: { height: "100%", display: "flex", alignItems: "center", gap: "8px", paddingLeft: "4px" },
  treeRow: {
    height: "100%",
    display: "flex",
    alignItems: "center",
    gap: "8px",
    borderRadius: "var(--b23-r-m)",
    paddingRight: "10px",
    cursor: "pointer",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  treeRowSel: { background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  treeThumb: { width: "48px", height: "27px", borderRadius: "4px", overflow: "hidden", flexShrink: 0, position: "relative" },
  order: { width: "40px", textAlign: "right", color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums", fontSize: tokens.fontSizeBase200, flexShrink: 0 },
  treeTitle: { flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  dur: { width: "60px", textAlign: "right", color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums", fontSize: tokens.fontSizeBase200 },
  chev: { width: "24px", height: "24px", display: "grid", placeItems: "center", flexShrink: 0, borderRadius: "4px", ":hover": { background: tokens.colorSubtleBackgroundPressed } },
});

interface ViewProps {
  session: ParseSession;
  selection: Set<string>;
  onToggle: (ids: string[], on: boolean) => void;
  /** 只在视图切换的那一刻开启 layoutId，避免滚动时触发布局动画 */
  morph: boolean;
  overlayTitles: boolean;
  /** 无底框卡片（只在标题位于封面下方时生效） */
  flat?: boolean;
  query: string;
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
  onToggle,
  morph,
  overlay,
  flat,
}: {
  it: ParseItem;
  selected: boolean;
  onToggle: (ids: string[], on: boolean) => void;
  morph: boolean;
  overlay: boolean;
  flat: boolean;
}) {
  const s = useStyles();
  const disabled = it.access !== "ok";
  return (
    <div
      className={mergeClasses(s.card, selected && s.cardSel, disabled && s.cardDisabled, flat && s.cardFlat)}
      onClick={() => !disabled && onToggle([it.id], !selected)}
      role="checkbox"
      aria-checked={selected}
      aria-disabled={disabled}
      tabIndex={0}
      onKeyDown={(e) => (e.key === " " || e.key === "Enter") && !disabled && (e.preventDefault(), onToggle([it.id], !selected))}
    >
      <div className={mergeClasses("b23-cover", s.coverWrap, overlay && s.coverOnly, flat && s.coverFlat, flat && selected && s.coverFlatSel)}>
        <Morph id={it.id} morph={morph} className={s.coverFill}>
          <Cover seed={it.coverSeed} dim={disabled} />
        </Morph>
        {it.isTarget && (
          <span className={s.target}>
            <Location16Filled /> 链接指向
          </span>
        )}
        {!it.isTarget && <span className={s.pill} style={{ top: 6, left: 6 }}>#{it.order}</span>}
        <span className={s.pill} style={{ bottom: overlay ? undefined : 6, top: overlay ? 6 : undefined, right: overlay ? 40 : 6 }}>
          {fmtDuration(it.duration)}
        </span>
        {!disabled && (
          <span className={mergeClasses("b23-check", s.check, selected && s.checkOn)}>
            <Checkbox checked={selected} tabIndex={-1} size="medium" />
          </span>
        )}
        {overlay && (
          <div className={s.overlayText}>
            <div className={s.title} style={{ fontWeight: 600 }}>{it.title}</div>
            <div className={s.badges} style={{ marginTop: 4 }}>
              <LibBadge status={it.lib} note={it.libNote} />
              <FlagBadges flags={it.flags} access={it.access} />
            </div>
          </div>
        )}
      </div>
      {!overlay && (
        <div className={mergeClasses(s.cardText, flat && s.cardTextFlat)}>
          <div className={s.title} title={it.title}>{it.title}</div>
          <div className={s.badges}>
            <LibBadge status={it.lib} note={it.libNote} />
            <FlagBadges flags={it.flags} access={it.access} />
          </div>
        </div>
      )}
    </div>
  );
});

function SourceRow({ src, selection, onToggle, session, collapsed, onCollapse }: {
  src: ParseSource;
  selection: Set<string>;
  onToggle: ViewProps["onToggle"];
  session: ParseSession;
  collapsed?: boolean;
  onCollapse?: () => void;
}) {
  const s = useStyles();
  const ids = selectableIds(leafIdsOfSource(src), session);
  const st = triState(ids, selection);
  return (
    <div className={s.sourceRow}>
      {onCollapse && (
        <span className={s.chev} onClick={onCollapse}>
          {collapsed ? <ChevronRight16Regular /> : <ChevronDown16Regular />}
        </span>
      )}
      {src.state !== "failed" && <Checkbox checked={st} onChange={() => onToggle(ids, st !== true)} aria-label="全选此来源" />}
      <div className={s.sourceThumb}>
        {src.state === "failed" ? (
          <div style={{ height: "100%", display: "grid", placeItems: "center", background: tokens.colorStatusDangerBackground1 }}>
            <ErrorCircle20Regular color={tokens.colorStatusDangerForeground1} />
          </div>
        ) : (
          <Cover seed={src.coverSeed} />
        )}
      </div>
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text weight="semibold" truncate wrap={false} block>
          {src.title}
        </Text>
        <div className={s.muted}>
          {src.state === "failed" ? (
            <span style={{ color: tokens.colorStatusDangerForeground1 }}>{src.error}</span>
          ) : (
            <>
              {src.kindLabel}
              {src.upName && ` · ${src.upName}`} · {leafIdsOfSource(src).length} 项
              {src.state === "partial" && ` · 已加载 ${src.pagesLoaded}/${src.pagesTotal} 页`}
            </>
          )}
        </div>
      </div>
      {src.state === "partial" && (
        <Button size="small" icon={<ArrowDown16Regular />}>加载剩余 {(src.pagesTotal ?? 0) - (src.pagesLoaded ?? 0)} 页</Button>
      )}
      {src.state === "failed" && <Button size="small" icon={<ArrowClockwise16Regular />}>重试</Button>}
    </div>
  );
}

function GroupHead({ title, count, ids, selection, onToggle, stuck, collapsed, onCollapse }: {
  title: string;
  count: number;
  ids: string[];
  selection: Set<string>;
  onToggle: ViewProps["onToggle"];
  stuck: boolean;
  collapsed?: boolean;
  onCollapse?: () => void;
}) {
  const s = useStyles();
  const st = triState(ids, selection);
  const n = ids.filter((i) => selection.has(i)).length;
  return (
    <div className={mergeClasses(s.groupHead, stuck && s.groupHeadStuck)}>
      {onCollapse && (
        <span className={s.chev} onClick={onCollapse}>
          {collapsed ? <ChevronRight16Regular /> : <ChevronDown16Regular />}
        </span>
      )}
      <Checkbox checked={st} disabled={!ids.length} onChange={() => onToggle(ids, st !== true)} aria-label={`全选：${title}`} />
      <span className={s.groupTitle}>{title}</span>
      <span className={s.muted}>
        {count} 项{n ? ` · 已选 ${n}` : ""}
      </span>
    </div>
  );
}

function useWidth(ref: React.RefObject<HTMLDivElement | null>) {
  const [w, setW] = useState(800);
  useEffect(() => {
    if (!ref.current) return;
    const ro = new ResizeObserver((e) => setW(e[0].contentRect.width));
    ro.observe(ref.current);
    return () => ro.disconnect();
  }, [ref]);
  return w;
}

export function CardView({ session, selection, onToggle, morph, overlayTitles, flat = false, query }: ViewProps) {
  const s = useStyles();
  const wrap = useRef<HTMLDivElement>(null);
  const width = useWidth(wrap);
  const inner = width - 32;
  const cols = Math.max(2, Math.floor((inner + 14) / (216 + 14)));
  const cardW = (inner - (cols - 1) * 14) / cols;
  const cardH = cardW * (9 / 16) + (overlayTitles ? 0 : 58) + 14;
  const rows = useMemo(() => cardRows(session, cols, query.toLowerCase()), [session, cols, query]);
  const estimate = useCallback(
    (r: Row) => (r.kind === "cards" ? cardH : r.kind === "group" ? 48 : r.kind === "source" ? 76 : 40),
    [cardH],
  );
  const isSticky = useCallback((r: Row) => r.kind === "group", []);

  return (
    <div ref={wrap} style={{ height: "100%" }}>
      <VirtualRows
        rows={rows}
        rowKey={(r) => r.key}
        estimate={estimate}
        isSticky={isSticky}
        measureKey={`${cols}-${Math.round(cardH)}`}
        render={(r, { stuck }) => {
          switch (r.kind) {
            case "source":
              return <SourceRow src={r.src} selection={selection} onToggle={onToggle} session={session} />;
            case "group": {
              const ids = selectableIds(leafIdsOfGroup(r.group), session);
              return (
                <GroupHead title={r.group.title} count={leafIdsOfGroup(r.group).length} ids={ids} selection={selection} onToggle={onToggle} stuck={stuck} />
              );
            }
            case "parent": {
              const ids = leafIdsOfItem(r.item);
              const st = triState(ids, selection);
              return (
                <div className={s.parentHead}>
                  <Checkbox checked={st} onChange={() => onToggle(ids, st !== true)} />
                  <Text weight="semibold">{r.item.title}</Text>
                  <span className={s.muted}>{ids.length} 个分P</span>
                  <LibBadge status={r.item.lib} note={r.item.libNote} />
                </div>
              );
            }
            case "cards":
              return (
                <div className={s.cardsRow} style={{ gridTemplateColumns: `repeat(${cols}, 1fr)` }}>
                  {r.items.map((it) => (
                    <ItemCard key={it.id} it={it} selected={selection.has(it.id)} onToggle={onToggle} morph={morph} overlay={overlayTitles} flat={flat && !overlayTitles} />
                  ))}
                </div>
              );
            default:
              return null;
          }
        }}
      />
    </div>
  );
}

export function TreeView({ session, selection, onToggle, morph, query }: ViewProps) {
  const s = useStyles();
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const toggleCollapse = (id: string) =>
    setCollapsed((c) => {
      const n = new Set(c);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const rows = useMemo(() => treeRows(session, collapsed, query.toLowerCase()), [session, collapsed, query]);
  const estimate = useCallback((r: Row) => (r.kind === "source" ? 76 : r.kind === "group" ? 44 : 40), []);
  const isSticky = useCallback((r: Row) => r.kind === "group", []);

  return (
    <VirtualRows
      rows={rows}
      rowKey={(r) => r.key}
      estimate={estimate}
      isSticky={isSticky}
      measureKey={collapsed.size}
      render={(r, { stuck }) => {
        switch (r.kind) {
          case "source":
            return (
              <SourceRow
                src={r.src}
                selection={selection}
                onToggle={onToggle}
                session={session}
                collapsed={collapsed.has(r.src.id)}
                onCollapse={() => toggleCollapse(r.src.id)}
              />
            );
          case "group": {
            const ids = selectableIds(leafIdsOfGroup(r.group), session);
            return (
              <GroupHead
                title={r.group.title}
                count={leafIdsOfGroup(r.group).length}
                ids={ids}
                selection={selection}
                onToggle={onToggle}
                stuck={stuck}
                collapsed={collapsed.has(r.group.id)}
                onCollapse={() => toggleCollapse(r.group.id)}
              />
            );
          }
          case "parent": {
            const ids = leafIdsOfItem(r.item);
            const st = triState(ids, selection);
            return (
              <div className={s.treeRow} style={{ paddingLeft: r.depth * 20 }}>
                <span className={s.chev} onClick={() => toggleCollapse(r.item.id)}>
                  {collapsed.has(r.item.id) ? <ChevronRight16Regular /> : <ChevronDown16Regular />}
                </span>
                <Checkbox checked={st} onChange={() => onToggle(ids, st !== true)} />
                <div className={s.treeThumb}>
                  <Cover seed={r.item.coverSeed} />
                </div>
                <span className={s.order}>#{r.item.order}</span>
                <span className={s.treeTitle}>
                  <Text weight="semibold">{r.item.title}</Text> <span className={s.muted}>· {ids.length} 个分P</span>
                </span>
                <LibBadge status={r.item.lib} note={r.item.libNote} />
              </div>
            );
          }
          case "item": {
            const it = r.item;
            const on = selection.has(it.id);
            const disabled = it.access !== "ok";
            return (
              <div
                className={mergeClasses(s.treeRow, on && s.treeRowSel)}
                style={{ paddingLeft: r.depth * 20 + 24, opacity: disabled ? 0.6 : 1, cursor: disabled ? "not-allowed" : "pointer" }}
                onClick={() => !disabled && onToggle([it.id], !on)}
              >
                <Checkbox checked={on} disabled={disabled} tabIndex={-1} />
                <Morph id={it.id} morph={morph} className={s.treeThumb}>
                  <Cover seed={it.coverSeed} dim={disabled} />
                </Morph>
                <span className={s.order}>#{it.order}</span>
                <span className={s.treeTitle}>
                  {it.isTarget && (
                    <Tooltip content="链接指向的条目" relationship="label">
                      <Location16Filled color="var(--b23-brand)" style={{ verticalAlign: "-3px", marginRight: 4 }} />
                    </Tooltip>
                  )}
                  {it.title}
                </span>
                <span style={{ display: "flex", gap: 4 }}>
                  <FlagBadges flags={it.flags} access={it.access} />
                  <LibBadge status={it.lib} note={it.libNote} />
                </span>
                <span className={s.dur}>{fmtDuration(it.duration)}</span>
              </div>
            );
          }
          default:
            return null;
        }
      }}
    />
  );
}
