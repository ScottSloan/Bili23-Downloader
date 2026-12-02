/**
 * 可视化命名编辑器（草案 02 §8；ADR-008 指定 dnd-kit）。
 * - 每一行是一层目录，最后一行是文件名；整行可以设为"可选"（变量为空时这一层省略）；
 * - 片段是"芯片"：变量芯片点开设置格式化器链，文字芯片直接编辑，可选段是虚线括号容器；
 * - 同一行内拖拽排序，支持键盘（空格拾起、方向键移动、空格放下）；
 * - 预览与诊断在 P5 中调用 core 的 `naming.preview`，demo 为前端模拟。
 *
 * demo 未实现：跨行拖拽、拖入可选段、FirstOf 容器、高级文本视图的编辑（只读展示）。
 */
import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import {
  Badge,
  Button,
  Divider,
  Field,
  Input,
  Menu,
  MenuGroup,
  MenuGroupHeader,
  MenuItem,
  MenuList,
  MenuPopover,
  MenuTrigger,
  Popover,
  PopoverSurface,
  PopoverTrigger,
  Switch,
  Tab,
  TabList,
  Text,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import {
  Add16Regular,
  Add20Regular,
  BracesVariable20Regular,
  Code20Regular,
  Delete16Regular,
  Dismiss12Regular,
  Folder20Regular,
  Document20Regular,
  Star16Filled,
  TextT20Regular,
  Warning16Filled,
  Info16Regular,
  DesignIdeas20Regular,
} from "@fluentui/react-icons";
import {
  DndContext,
  KeyboardSensor,
  PointerSensor,
  DragOverlay,
  closestCenter,
  getClientRect,
  pointerWithin,
  useDroppable,
  useSensor,
  useSensors,
  type CollisionDetection,
  type DragEndEvent,
  type DragMoveEvent,
  type DragOverEvent,
} from "@dnd-kit/core";
import {
  SortableContext,
  arrayMove,
  verticalListSortingStrategy,
  sortableKeyboardCoordinates,
  useSortable,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { motion } from "motion/react";
import { useNaming, useUi } from "../../store";
import { layoutSpring } from "../../theme/motion";
import { FORMATTER_LABEL, SAMPLES, VARIABLES, segId, type Formatter, type NamingRule, type RuleRow, type Segment } from "../../mock/naming";
import { fakeRender } from "./fakeRender";
import { PaneItem, TwoPane } from "../../components/TwoPane";
import { zhDndA11y } from "../../components/dndA11y";

const useStyles = makeStyles({
  // 主内容的排布（滚动、内边距、最大宽度由 TwoPane 统一提供）
  main: { display: "grid", gap: "16px", alignContent: "start" },
  rowCard: {
    display: "grid",
    gridTemplateColumns: "92px minmax(0,1fr) auto",
    alignItems: "center",
    gap: "12px",
    padding: "10px 12px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid var(--b23-stroke)",
  },
  rowLabel: { display: "flex", alignItems: "center", gap: "6px", fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  chips: { display: "flex", flexWrap: "wrap", alignItems: "center", gap: "6px", minHeight: "34px" },
  // 整个片段都可以拖动排序（按下后移动 4px 才开始拖，单击仍是打开 / 编辑）
  chip: {
    position: "relative",
    display: "inline-flex",
    alignItems: "center",
    gap: "4px",
    height: "30px",
    padding: "0 8px",
    borderRadius: "var(--b23-r-m)",
    fontSize: tokens.fontSizeBase300,
    cursor: "grab",
    userSelect: "none",
    border: "1px solid transparent",
    touchAction: "none",
    ":active": { cursor: "grabbing" },
    // 悬停在片段上时才显示右上角的删除按钮（只看自己这一层，不连带外层可选段）
    // 悬停在可选段里的片段上时，可选段本身也处于悬停状态；用 :has 排除这种情况，只显示最里层那一个叉
    ":hover:not(:has(.b23-chip:hover)) > .b23-chip-x": { opacity: 1, transform: "scale(1)" },
  },
  // 删除按钮：浮在片段右上角，默认隐藏
  chipX: {
    position: "absolute",
    top: "-7px",
    right: "-7px",
    width: "16px",
    height: "16px",
    borderRadius: "50%",
    display: "grid",
    placeItems: "center",
    background: tokens.colorNeutralForeground2,
    color: tokens.colorNeutralBackground1,
    cursor: "pointer",
    opacity: 0,
    transform: "scale(.6)",
    transitionProperty: "opacity, transform",
    transitionDuration: tokens.durationFaster,
    zIndex: 2,
    ":hover": { background: tokens.colorStatusDangerForeground1 },
  },
  chipVar: { background: "var(--b23-brand-soft)", color: tokens.colorNeutralForeground1, border: "1px solid color-mix(in srgb, var(--b23-brand) 35%, transparent)" },
  chipText: { background: tokens.colorNeutralBackground3, border: `1px solid ${tokens.colorNeutralStroke2}`, fontFamily: tokens.fontFamilyMonospace, fontSize: "12px" },
  chipOpt: { border: `1.5px dashed ${tokens.colorNeutralStroke1}`, padding: "2px 8px", height: "auto", minHeight: "34px", gap: "6px", background: "transparent" },
  chipUnavailable: { opacity: 0.55 },
  // 拖动中的副本
  chipLifted: { boxShadow: "0 8px 20px rgba(0,0,0,.28)", cursor: "grabbing", whiteSpace: "pre" },
  // 可选段内部的放置区：空的时候也留出位置，拖到上面时高亮
  chipsInner: { minWidth: "56px", minHeight: "30px", padding: "0 2px", borderRadius: "var(--b23-r-s)" },
  dropOver: { background: "var(--b23-brand-softer)", border: "1.5px dashed var(--b23-brand)" },
  dropHint: { fontSize: "11px", color: tokens.colorNeutralForeground4, padding: "0 4px" },
  rowLabelDrag: { cursor: "grab", userSelect: "none", touchAction: "none", borderRadius: "var(--b23-r-s)", ":hover": { color: tokens.colorNeutralForeground1 } },
  fmt: { fontSize: "11px", padding: "0 5px", borderRadius: "4px", background: "rgba(127,127,127,.16)", color: tokens.colorNeutralForeground2 },
  preview: { display: "grid", gap: "10px", padding: "14px", borderRadius: "var(--b23-r-l)", background: "var(--b23-card)", border: "1px solid var(--b23-stroke)" },
  path: { fontFamily: tokens.fontFamilyMonospace, fontSize: "13px", lineHeight: "22px", wordBreak: "break-all" },
  pVar: { color: "var(--b23-brand)", fontWeight: tokens.fontWeightSemibold },
  pSan: { background: tokens.colorStatusWarningBackground2, color: tokens.colorStatusWarningForeground2, borderRadius: "3px", padding: "0 2px", textDecoration: "underline wavy" },
  pDrop: { color: tokens.colorNeutralForeground4, textDecoration: "line-through", fontSize: "11px", padding: "0 2px" },
  sep: { color: tokens.colorNeutralForeground4, padding: "0 3px" },
  diag: { display: "flex", alignItems: "flex-start", gap: "6px", fontSize: tokens.fontSizeBase200 },
  code: { fontFamily: tokens.fontFamilyMonospace, fontSize: "13px", padding: "12px 14px", borderRadius: "var(--b23-r-l)", background: tokens.colorNeutralBackground3, wordBreak: "break-all", lineHeight: "22px" },
});

/** 每层目录的缩进 */
const INDENT = 24;

const varDef = (name: string) => VARIABLES.find((v) => v.name === name);

/** 读屏播报中片段的名字 */
function segName(seg?: Segment): string {
  if (!seg) return "片段";
  if (seg.type === "var") return `"${varDef(seg.name)?.label ?? seg.name}"片段`;
  if (seg.type === "text") return `文字"${seg.value}"`;
  return "可选段";
}

/** AST → 文本语法（草案 02 §9），只读展示 */
function segToText(seg: Segment): string {
  if (seg.type === "text") return seg.value.replace(/([<>[\]|/\\])/g, "\\$1");
  if (seg.type === "var") return `{${seg.name}${seg.formatters.map((f) => `|${f.kind}${f.arg ? `:${f.arg}` : ""}`).join("")}}`;
  return `<${seg.children.map(segToText).join("")}>`;
}
function ruleToText(rule: NamingRule): string {
  return rule.rows
    .map((r, i) => {
      const body = r.segments.map(segToText).join("");
      const last = i === rule.rows.length - 1;
      return r.optional && !last ? `<${body}/>` : body + (last ? "" : "/");
    })
    .join("");
}

function FormatterEditor({ seg, onChange, onRemove }: { seg: Extract<Segment, { type: "var" }>; onChange: (s: Segment) => void; onRemove: () => void }) {
  const def = varDef(seg.name);
  const set = (i: number, f: Formatter | null) => {
    const fs = [...seg.formatters];
    if (f) fs[i] = f;
    else fs.splice(i, 1);
    onChange({ ...seg, formatters: fs });
  };
  return (
    <div style={{ display: "grid", gap: 10, width: 280 }}>
      <div>
        <Text weight="semibold">{def?.label ?? seg.name}</Text>
        <Text size={200} block style={{ color: tokens.colorNeutralForeground3 }}>
          {`{${seg.name}}`} · 示例：{def?.example}
        </Text>
        {def?.unavailable && (
          <Text size={200} block style={{ color: tokens.colorStatusWarningForeground1 }}>
            {def.unavailable}
          </Text>
        )}
      </div>
      <Divider />
      <Text size={200} weight="semibold">
        格式化（按顺序执行）
      </Text>
      {seg.formatters.length === 0 && (
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
          未设置
        </Text>
      )}
      {seg.formatters.map((f, i) => (
        <div key={i} style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <Badge appearance="tint" shape="rounded">
            {FORMATTER_LABEL[f.kind]}
          </Badge>
          <Input size="small" style={{ flex: 1 }} value={f.arg} onChange={(_, d) => set(i, { ...f, arg: d.value })} />
          <Button size="small" appearance="subtle" icon={<Dismiss12Regular />} onClick={() => set(i, null)} aria-label="移除格式化" />
        </div>
      ))}
      <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
        {(Object.keys(FORMATTER_LABEL) as Formatter["kind"][]).map((k) => (
          <Button
            key={k}
            size="small"
            icon={<Add16Regular />}
            onClick={() => onChange({ ...seg, formatters: [...seg.formatters, { kind: k, arg: k === "pad" ? "2" : k === "truncate" ? "40" : k === "date" ? "YYYY-MM-DD" : "未知" }] })}
          >
            {FORMATTER_LABEL[k]}
          </Button>
        ))}
      </div>
      <Divider />
      <Button size="small" appearance="subtle" icon={<Delete16Regular />} onClick={onRemove}>
        删除这个片段
      </Button>
    </div>
  );
}

function SortableChip({ seg, onChange, onRemove }: { seg: Segment; onChange: (s: Segment) => void; onRemove: () => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, isDragging } = useSortable({ id: seg.id });
  const overOpt = useContext(DropTargetCtx);
  // 拖动时原位置留一个半透明的占位，跟随指针的是 DragOverlay 里的副本；
  // 换位用布局动画平滑移动（只动位置，不改大小）
  // 明确给出 1：motion 组件在样式值变为 undefined 时会保留上一次的值（之前拖完一直半透明就是这个原因）
  const style: React.CSSProperties = { opacity: isDragging ? 0.35 : 1 };
  const layoutProps = { layout: "position" as const, transition: layoutSpring };
  // 拖动绑定在整个片段上
  const drag = { ...attributes, ...listeners, "aria-roledescription": "可拖动的片段" };
  const removeBtn = (label: string) => (
    <span
      className={mergeClasses("b23-chip-x", s.chipX)}
      role="button"
      aria-label={label}
      onPointerDown={(e) => e.stopPropagation() /* 不触发拖动 */}
      onClick={(e) => {
        e.stopPropagation();
        onRemove();
      }}
    >
      <Dismiss12Regular style={{ width: 10, height: 10 }} />
    </span>
  );

  if (seg.type === "text")
    return (
      <motion.span ref={setNodeRef} style={style} {...layoutProps} className={mergeClasses("b23-chip", s.chip, s.chipText)} {...drag}>
        <input
          value={seg.value}
          onChange={(e) => onChange({ ...seg, value: e.target.value })}
          size={Math.max(1, seg.value.length)}
          style={{ border: "none", background: "transparent", color: "inherit", font: "inherit", outline: "none", whiteSpace: "pre", cursor: "text" }}
          aria-label="文字片段"
          // 在输入框里按键是编辑文字，不是键盘拖动
          onKeyDown={(e) => e.stopPropagation()}
        />
        {removeBtn("删除")}
      </motion.span>
    );

  if (seg.type === "optional")
    return (
      <motion.span
        ref={setNodeRef}
        style={style}
        {...layoutProps}
        className={mergeClasses("b23-chip", s.chip, s.chipOpt, overOpt === seg.id && s.dropOver)}
        {...drag}
      >
        <Tooltip content="可选段：里面任何一个变量为空时，整段省略" relationship="description">
          <span style={{ fontSize: 11, color: tokens.colorNeutralForeground3 }}>可选</span>
        </Tooltip>
        <span onPointerDown={(e) => e.stopPropagation() /* 拖里面的片段时不带动整个可选段 */}>
          <ChipList containerId={seg.id} compact segments={seg.children} onChange={(children) => onChange({ ...seg, children })} />
        </span>
        {removeBtn("删除可选段")}
      </motion.span>
    );

  const def = varDef(seg.name);
  return (
    <Popover withArrow trapFocus positioning="below-start">
      <PopoverTrigger disableButtonEnhancement>
        <motion.span ref={setNodeRef} style={style} {...layoutProps} className={mergeClasses("b23-chip", s.chip, s.chipVar, def?.unavailable && s.chipUnavailable)} {...drag}>
          <BracesVariable20Regular style={{ width: 16, height: 16, color: "var(--b23-brand)" }} />
          {def?.label ?? seg.name}
          {seg.formatters.map((f, i) => (
            <span key={i} className={s.fmt}>
              {FORMATTER_LABEL[f.kind]} {f.arg}
            </span>
          ))}
          {removeBtn("删除变量")}
        </motion.span>
      </PopoverTrigger>
      <PopoverSurface>
        <FormatterEditor seg={seg} onChange={onChange} onRemove={onRemove} />
      </PopoverSurface>
    </Popover>
  );
}

/** 根容器（一行本身）的 id；可选段的容器 id 就是可选段自己的 id */
const ROOT = "root";
const DROP = "drop:";

type OptionalSeg = Extract<Segment, { type: "optional" }>;

/** 拖动时指针正停在哪个可选段里（用来高亮它） */
const DropTargetCtx = createContext<string | null>(null);

/** 不让 dnd-kit 用变换"预演"换位：顺序在拖动过程中直接改，位置变化交给 motion 的布局动画，宽度不同的片段也不会互相挤压变形 */
const noPreview = () => null;

/** 一个容器（一行或一个可选段）里的片段列表；拖放由外层 RowChips 统一处理 */
function ChipList({ containerId, segments, onChange, compact }: { containerId: string; segments: Segment[]; onChange: (segs: Segment[]) => void; compact?: boolean }) {
  const s = useStyles();
  // 容器本身也是放置目标：可选段为空、或指针落在片段之间的空白处时也能放进去
  const { setNodeRef } = useDroppable({ id: `${DROP}${containerId}` });
  return (
    <SortableContext items={segments.map((x) => x.id)} strategy={noPreview}>
      <span ref={setNodeRef} className={mergeClasses(s.chips, compact && s.chipsInner)}>
        {segments.map((seg, i) => (
          <SortableChip
            key={seg.id}
            seg={seg}
            onChange={(n) => onChange(segments.map((x, j) => (j === i ? n : x)))}
            onRemove={() => onChange(segments.filter((_, j) => j !== i))}
          />
        ))}
        {compact && !segments.length && <span className={s.dropHint}>拖入字段</span>}
      </span>
    </SortableContext>
  );
}

/** 拖动时跟随指针的片段外观 */
function ChipPreview({ seg }: { seg: Segment }) {
  const s = useStyles();
  if (seg.type === "text") return <span className={mergeClasses(s.chip, s.chipText, s.chipLifted)}>{seg.value || " "}</span>;
  if (seg.type === "optional")
    return (
      <span className={mergeClasses(s.chip, s.chipOpt, s.chipLifted)}>
        <span style={{ fontSize: 11, color: tokens.colorNeutralForeground3 }}>可选</span>
        {seg.children.map((c) => (c.type === "var" ? (varDef(c.name)?.label ?? c.name) : c.type === "text" ? c.value : "…")).join("")}
      </span>
    );
  return (
    <span className={mergeClasses(s.chip, s.chipVar, s.chipLifted)}>
      <BracesVariable20Regular style={{ width: 16, height: 16, color: "var(--b23-brand)" }} />
      {varDef(seg.name)?.label ?? seg.name}
      {seg.formatters.map((f, i) => (
        <span key={i} className={s.fmt}>
          {FORMATTER_LABEL[f.kind]} {f.arg}
        </span>
      ))}
    </span>
  );
}

/**
 * 一行的所有片段共用一个拖放上下文，片段可以在"行"和"行里的可选段"之间来回拖：
 * - 拖进可选段：指针进入可选段框内（离左右边缘 12px 以内算在框外，便于把片段放到可选段前后）；
 * - 拖出可选段：拖到行里的其他片段上；
 * - 可选段不能嵌套。
 * 换位在拖动中实时发生：指针越过目标片段的中线才换，避免宽度不同的片段来回抖动。
 */
function RowChips({ segments, onChange }: { segments: Segment[]; onChange: (segs: Segment[]) => void }) {
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }));
  const [activeId, setActiveId] = useState<string | null>(null);
  const [overOpt, setOverOpt] = useState<string | null>(null);
  // 拖动过程中会多次改动片段，回调里总是读最新的一份
  const segsRef = useRef(segments);
  segsRef.current = segments;

  const childrenOf = (segs: Segment[], cid: string): Segment[] =>
    cid === ROOT ? segs : ((segs.find((x) => x.id === cid && x.type === "optional") as OptionalSeg | undefined)?.children ?? []);
  const withChildren = (segs: Segment[], cid: string, list: Segment[]): Segment[] =>
    cid === ROOT ? list : segs.map((x) => (x.id === cid && x.type === "optional" ? { ...x, children: list } : x));
  const findContainer = (segs: Segment[], id: string): string | null => {
    if (id.startsWith(DROP)) return id.slice(DROP.length);
    if (segs.some((x) => x.id === id)) return ROOT;
    const o = segs.find((x) => x.type === "optional" && x.children.some((c) => c.id === id));
    return o ? o.id : null;
  };
  const find = (segs: Segment[], id: string): Segment | undefined => {
    const c = findContainer(segs, id);
    return c ? childrenOf(segs, c).find((x) => x.id === id) : undefined;
  };

  // 防止来回换位的死循环：
  // 1. 指针停在被拖片段自己的占位上时，目标就是它自己（不换位）；
  // 2. 刚把片段移到另一个容器后，在下一帧布局稳定之前沿用上一次的目标。
  const lastOver = useRef<string | null>(null);
  const justMoved = useRef(false);
  // 用短定时器而不是 requestAnimationFrame：窗口在后台时 rAF 不执行，会让拖动一直卡在"等待"状态
  useEffect(() => {
    const id = setTimeout(() => (justMoved.current = false), 30);
    return () => clearTimeout(id);
  }, [segments]);

  const collision: CollisionDetection = (args) => {
    const r = detect(args);
    lastOver.current = r[0] ? String(r[0].id) : null;
    return r;
  };
  const detect: CollisionDetection = (args) => {
    const segs = segsRef.current;
    const a = String(args.active.id);
    if (justMoved.current && lastOver.current) return [{ id: lastOver.current }];
    const activeIsOpt = find(segs, a)?.type === "optional";
    const p = args.pointerCoordinates;
    const all = pointerWithin(args);
    const self = all.find((h) => String(h.id) === a);
    const hits = all.filter((h) => String(h.id) !== a);
    // 指针在自己的占位上：保持不动
    if (self) return [self];
    if (p && !activeIsOpt) {
      // 指针在可选段里的某个片段上 / 可选段内部空白处
      const inner = hits.find((h) => {
        const c = findContainer(segs, String(h.id));
        return c !== null && c !== ROOT;
      });
      if (inner) return [inner];
      // 指针在可选段的边框、"可选"标签上：只要不贴着左右边缘，也算拖进去
      const opt = hits.find((h) => find(segs, String(h.id))?.type === "optional");
      if (opt) {
        const r = args.droppableRects.get(opt.id);
        if (r && p.x > r.left + 12 && p.x < r.right - 12) {
          const id = `${DROP}${String(opt.id)}`;
          return [{ id, data: { droppableContainer: args.droppableContainers.find((d) => d.id === id), value: 0 } }];
        }
      }
    }
    const root = hits.find((h) => !String(h.id).startsWith(DROP) && findContainer(segs, String(h.id)) === ROOT);
    if (root) return [root];
    // 指针不在任何片段上（例如片段之间的空隙）：取这一行里最近的片段
    return closestCenter({
      ...args,
      droppableContainers: args.droppableContainers.filter((d) => {
        const id = String(d.id);
        return id !== a && !id.startsWith(DROP) && (activeIsOpt ? findContainer(segs, id) === ROOT : true);
      }),
    });
  };

  /**
   * 拖动中每次移动指针都检查一次（不只在目标改变时）：指针越过目标片段的中线就换位。
   * 换位后等下一帧布局稳定再允许下一次换位，避免测量到动画中途的位置而来回换。
   */
  const tryMove = (e: DragOverEvent | DragMoveEvent | DragEndEvent) => {
    if (!e.over || justMoved.current) return;
    const segs = segsRef.current;
    const a = String(e.active.id);
    const o = String(e.over.id);
    if (o === a) return;
    const from = findContainer(segs, a);
    const to = findContainer(segs, o);
    if (!from || !to) return;
    const opt = to === ROOT ? null : to;
    if (opt !== overOpt) setOverOpt(opt);
    const item = childrenOf(segs, from).find((x) => x.id === a);
    if (!item || (item.type === "optional" && to !== ROOT) || item.id === to) return;

    // 指针在目标片段中线的哪一侧
    const ev = e.activatorEvent as PointerEvent;
    const px = typeof ev.clientX === "number" ? ev.clientX + e.delta.x : NaN;
    const r = e.over.rect;
    const after = Number.isFinite(px) ? px > r.left + r.width / 2 : true;

    let next: Segment[];
    if (from === to) {
      if (o.startsWith(DROP)) return;
      const list = childrenOf(segs, from);
      const i = list.findIndex((x) => x.id === a);
      const j = list.findIndex((x) => x.id === o);
      if (i < 0 || j < 0) return;
      // 向右拖要越过目标中线才换，向左同理
      if ((j > i && !after) || (j < i && after)) return;
      next = withChildren(segs, from, arrayMove(list, i, j));
    } else {
      next = withChildren(segs, from, childrenOf(segs, from).filter((x) => x.id !== a));
      const target = [...childrenOf(next, to)];
      const at = target.findIndex((x) => x.id === o);
      // 落在片段上：放在它前面或后面；落在可选段的框 / 标签上：左半边放到最前，右半边放到最后
      target.splice(at >= 0 ? at + (after ? 1 : 0) : after ? target.length : 0, 0, item);
      next = withChildren(next, to, target);
    }
    justMoved.current = true;
    segsRef.current = next;
    onChange(next);
  };

  const end = () => {
    setActiveId(null);
    setOverOpt(null);
    lastOver.current = null;
    justMoved.current = false;
  };

  const active = activeId ? find(segments, activeId) : undefined;
  return (
    <DndContext
      sensors={sensors}
      accessibility={zhDndA11y("这个片段", (id) => segName(find(segments, String(id))))}
      collisionDetection={collision}
      onDragStart={(e) => setActiveId(String(e.active.id))}
      onDragOver={tryMove}
      onDragMove={tryMove}
      // 测量片段位置时忽略布局动画的中间变换，按最终位置判断落点
      measuring={{ droppable: { measure: (el) => getClientRect(el, { ignoreTransform: true }) } }}
      onDragEnd={(e) => {
        // 松手时再判断一次落点（指针停下时可能正处在等待布局稳定的间隙里）
        justMoved.current = false;
        tryMove(e);
        end();
      }}
      onDragCancel={end}
    >
      <DropTargetCtx.Provider value={overOpt}>
        <ChipList containerId={ROOT} segments={segments} onChange={onChange} />
      </DropTargetCtx.Provider>
      <DragOverlay dropAnimation={null}>{active ? <ChipPreview seg={active} /> : null}</DragOverlay>
    </DndContext>
  );
}

function InsertMenu({ onInsert }: { onInsert: (seg: Segment) => void }) {
  const groups = [...new Set(VARIABLES.map((v) => v.group))];
  return (
    <Menu>
      <MenuTrigger disableButtonEnhancement>
        <Button size="small" appearance="subtle" icon={<Add20Regular />}>
          插入
        </Button>
      </MenuTrigger>
      <MenuPopover style={{ maxHeight: 420, overflow: "auto" }}>
        <MenuList>
          <MenuItem icon={<TextT20Regular />} onClick={() => onInsert({ id: segId(), type: "text", value: " - " })}>
            文字
          </MenuItem>
          <MenuItem icon={<DesignIdeas20Regular />} onClick={() => onInsert({ id: segId(), type: "optional", children: [{ id: segId(), type: "text", value: " - " }] })}>
            可选段
          </MenuItem>
          {groups.map((g) => (
            <MenuGroup key={g}>
              <MenuGroupHeader>{g}</MenuGroupHeader>
              {VARIABLES.filter((v) => v.group === g).map((v) => (
                <MenuItem
                  key={v.name}
                  onClick={() => onInsert({ id: segId(), type: "var", name: v.name, formatters: [] })}
                  secondaryContent={v.unavailable ? "本类型不可用" : v.example}
                  style={v.unavailable ? { opacity: 0.55 } : undefined}
                  icon={v.recommended ? <Star16Filled color="var(--b23-accent2)" /> : undefined}
                >
                  {v.label}
                </MenuItem>
              ))}
            </MenuGroup>
          ))}
        </MenuList>
      </MenuPopover>
    </Menu>
  );
}

/**
 * 规则中的一行（一层目录或文件名）。每深一层向右缩进一格，看起来就是一棵目录树。
 * 目录层按住左侧标签上下拖动可以调整层级顺序；文件名一行不能拖，总在最后。
 */
function RuleRowCard({ row, index, last, onChange }: { row: RuleRow; index: number; last: boolean; onChange: (r: RuleRow | null) => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: row.id, disabled: last });
  return (
    <div
      ref={setNodeRef}
      className={s.rowCard}
      style={{
        marginLeft: index * INDENT,
        transform: CSS.Translate.toString(transform),
        transition,
        position: "relative",
        zIndex: isDragging ? 5 : undefined,
        boxShadow: isDragging ? "0 8px 20px rgba(0,0,0,.25)" : undefined,
      }}
    >
      <span
        className={mergeClasses(s.rowLabel, !last && s.rowLabelDrag)}
        {...(last ? {} : { ...attributes, ...listeners, "aria-roledescription": "可拖动的目录层", title: "拖动以调整目录层级的顺序" })}
      >
        {last ? <Document20Regular /> : <Folder20Regular />}
        {last ? "文件名" : `第 ${index + 1} 层目录`}
      </span>
      <span style={{ display: "flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
        <RowChips segments={row.segments} onChange={(segs) => onChange({ ...row, segments: segs })} />
        <InsertMenu onInsert={(seg) => onChange({ ...row, segments: [...row.segments, seg] })} />
      </span>
      <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
        {!last && (
          <Tooltip content="这一层的变量都为空时，整层目录省略" relationship="description">
            <Switch checked={row.optional} onChange={(_, d) => onChange({ ...row, optional: d.checked })} label="可选" />
          </Tooltip>
        )}
        {!last && <Button size="small" appearance="subtle" icon={<Delete16Regular />} onClick={() => onChange(null)} aria-label="删除这一层" />}
      </span>
    </div>
  );
}

export function NamingPage() {
  const s = useStyles();
  const rules = useNaming((x) => x.rules);
  const activeId = useNaming((x) => x.activeId);
  const setActive = useNaming((x) => x.setActive);
  const update = useNaming((x) => x.update);
  const rule = rules.find((r) => r.id === activeId) ?? rules[0];
  const [mode, setMode] = useState<"visual" | "text">("visual");

  const setRow = (i: number, row: RuleRow | null) => {
    const rows = [...rule.rows];
    if (row) rows[i] = row;
    else rows.splice(i, 1);
    update({ ...rule, rows });
  };

  // 目录层上下拖动：只在目录层之间排序，文件名一行保持在最后
  const rowSensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }));
  const onRowDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const dirs = rule.rows.slice(0, -1);
    const i = dirs.findIndex((r) => r.id === e.active.id);
    const j = dirs.findIndex((r) => r.id === e.over!.id);
    if (i < 0 || j < 0) return;
    update({ ...rule, rows: [...arrayMove(dirs, i, j), rule.rows[rule.rows.length - 1]] });
  };

  const rendered = useMemo(() => SAMPLES.map((sm) => fakeRender(rule, sm)), [rule]);
  const diags = useMemo(() => {
    const out: { level: "warn" | "info"; text: string }[] = [];
    rendered.forEach((rows, i) => {
      const pieces = rows.flatMap((r) => r.pieces);
      if (pieces.some((p) => p.kind === "sanitized")) out.push({ level: "warn", text: `样本 ${i + 1}：标题中有不能用在文件名中的字符，已替换为"_"` });
      if (pieces.some((p) => p.kind === "dropped" && !p.note?.startsWith("可选段"))) out.push({ level: "warn", text: `样本 ${i + 1}：${pieces.find((p) => p.kind === "dropped")?.note}，对应部分留空` });
      if (rows.some((r) => r.omitted)) out.push({ level: "info", text: `样本 ${i + 1}：可选目录层为空，已省略` });
    });
    const usesUnavailable = rule.rows.some((r) => r.segments.some((sg) => sg.type === "var" && varDef(sg.name)?.unavailable));
    if (usesUnavailable) out.push({ level: "warn", text: "使用了本类型不可用的变量，渲染时它总是为空" });
    return out;
  }, [rendered, rule]);

  return (
    <TwoPane
      title="命名规则"
      sideLabel="规则库"
      back={{ label: "设置", onClick: () => useUi.getState().setPage("settings") }}
      contentClassName={s.main}
      side={
        <>
          {rules.map((r) => (
            <PaneItem key={r.id} active={r.id === rule.id} onClick={() => setActive(r.id)}>
              <span style={{ display: "grid", gap: 2 }}>
                <span>{r.name}</span>
                <Text size={200} weight="regular" style={{ color: tokens.colorNeutralForeground3 }}>
                  {r.appliesTo}
                  {r.isDefault ? " · 默认" : ""}
                </Text>
              </span>
            </PaneItem>
          ))}
          <Button appearance="subtle" icon={<Add20Regular />} style={{ justifyContent: "flex-start", marginTop: 6 }}>
            新建规则
          </Button>
          <Button appearance="subtle" style={{ justifyContent: "flex-start" }}>
            从 2.x 规则转换…
          </Button>
        </>
      }
    >
        <div style={{ display: "flex", alignItems: "flex-end", gap: 12, flexWrap: "wrap" }}>
          <Field label="规则名称" style={{ minWidth: 260 }}>
            <Input value={rule.name} onChange={(_, d) => update({ ...rule, name: d.value })} />
          </Field>
          <Field label="用于">
            <Input value={rule.appliesTo} readOnly style={{ width: 120 }} />
          </Field>
          <div style={{ flex: 1 }} />
          <TabList size="small" selectedValue={mode} onTabSelect={(_, d) => setMode(d.value as typeof mode)}>
            <Tab value="visual" icon={<DesignIdeas20Regular />}>
              可视化
            </Tab>
            <Tab value="text" icon={<Code20Regular />}>
              文本
            </Tab>
          </TabList>
        </div>

        {mode === "visual" ? (
          <div style={{ display: "grid", gap: 8 }}>
            {/* 目录层可以上下拖动调整顺序（按住左侧"第 N 层目录"拖）；文件名一行固定在最后 */}
            <DndContext
              sensors={rowSensors}
              accessibility={zhDndA11y("这一层目录", (id) => `第 ${rule.rows.findIndex((r) => r.id === id) + 1} 层目录`)}
              collisionDetection={closestCenter}
              onDragEnd={onRowDragEnd}
            >
              <SortableContext items={rule.rows.slice(0, -1).map((r) => r.id)} strategy={verticalListSortingStrategy}>
                {rule.rows.map((row, i) => (
                  <RuleRowCard
                    key={row.id}
                    row={row}
                    index={i}
                    last={i === rule.rows.length - 1}
                    onChange={(r) => setRow(i, r)}
                  />
                ))}
              </SortableContext>
            </DndContext>
            <Button
              appearance="subtle"
              icon={<Add20Regular />}
              style={{ justifySelf: "start" }}
              onClick={() => update({ ...rule, rows: [{ id: segId(), optional: false, segments: [] }, ...rule.rows] })}
            >
              添加目录层
            </Button>
          </div>
        ) : (
          <div style={{ display: "grid", gap: 8 }}>
            <div className={s.code}>{ruleToText(rule)}</div>
            <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
              文本视图与可视化视图是同一条规则，双向无损同步（语法见设计草案 02 §9）。demo 中只读。
            </Text>
          </div>
        )}

        <div className={s.preview}>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Text weight="semibold">预览</Text>
          </div>
          {rendered.map((rows, i) => (
            <div key={i} className={s.path}>
              {rows.map((r, ri) => (
                <span key={ri}>
                  {ri > 0 && <span className={s.sep}>/</span>}
                  {r.omitted ? (
                    <span className={s.pDrop}>（此层省略）</span>
                  ) : (
                    r.pieces.map((p, pi) =>
                      p.kind === "dropped" ? (
                        <Tooltip key={pi} content={p.note ?? ""} relationship="description">
                          <span className={s.pDrop}>∅</span>
                        </Tooltip>
                      ) : p.kind === "sanitized" ? (
                        <Tooltip key={pi} content={p.note ?? ""} relationship="description">
                          <span className={s.pSan}>{p.text}</span>
                        </Tooltip>
                      ) : (
                        <span key={pi} className={p.kind === "var" ? s.pVar : undefined}>
                          {p.text}
                        </span>
                      ),
                    )
                  )}
                </span>
              ))}
            </div>
          ))}
          {diags.length > 0 && <Divider />}
          {diags.map((d, i) => (
            <div key={i} className={s.diag} style={{ color: d.level === "warn" ? tokens.colorStatusWarningForeground1 : tokens.colorNeutralForeground3 }}>
              {d.level === "warn" ? <Warning16Filled style={{ flexShrink: 0, marginTop: 2 }} /> : <Info16Regular style={{ flexShrink: 0, marginTop: 2 }} />}
              {d.text}
            </div>
          ))}
        </div>
    </TwoPane>
  );
}
