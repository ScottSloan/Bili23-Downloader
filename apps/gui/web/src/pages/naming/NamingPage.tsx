/**
 * 可视化命名编辑器（草案 02 §8；ADR-008 指定 dnd-kit）。
 * - 每一行是一层目录，最后一行是文件名；整行可以设为"可选"（任意一个变量为空时不创建这一层）；
 * - 片段是"芯片"：变量芯片点开设置格式化器链，文字芯片直接编辑，可选段是虚线括号容器；
 * - 片段可以在一行内拖动，也可以拖进 / 拖出可选段；目录层可以上下拖动；
 * - 键盘：焦点在片段上时，Ctrl+Shift+左右方向键移动，Delete 删除，回车 / 空格打开变量的设置；
 *
 * 规则库、变量目录、校验与预览都来自 core（`naming.*`）；改动先放在编辑稿里，点"保存"才提交。
 * 可视化视图与文本视图编辑的是同一份 AST，文本由 core 解析和生成。
 *
 * 未实现：跨行拖动片段；FirstOf 在可视化视图里只显示，要在文本视图里改。
 */
import { createContext, useContext, useEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Divider,
  Dropdown,
  Field,
  Input,
  Menu,
  MenuGroup,
  MenuGroupHeader,
  MenuItem,
  MenuList,
  MenuPopover,
  MenuTrigger,
  Option,
  Popover,
  PopoverSurface,
  PopoverTrigger,
  Spinner,
  Switch,
  Tab,
  TabList,
  Text,
  Textarea,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import {
  Add16Regular,
  Add20Regular,
  ArrowImport20Regular,
  BracesVariable20Regular,
  Code20Regular,
  Copy20Regular,
  Delete16Regular,
  Delete20Regular,
  Dismiss12Regular,
  Folder20Regular,
  Document20Regular,
  SquareHint20Regular,
  TextT20Regular,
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
import { naming } from "../../core/api";
import { errorText } from "../../core/errors";
import type { Formatter, NamingContext, NamingPreview, NumberAlias, Template } from "../../core/types.gen";
import { boundContexts, defaultContext, useNaming, useUi } from "../../store";
import { useSurfaceMotion } from "../../theme/context";
import { layoutSpring } from "../../theme/motion";
import {
  CONTEXTS,
  GROUP_LABEL,
  NUMBER_ALIASES,
  contextLabel,
  formatterArg,
  formatterLabel,
  formattersFor,
  newFormatter,
  rawLabel,
  ruleName,
  sampleText,
  segId,
  toEditor,
  toRows,
  toTemplate,
  unavailableReason,
  varLabel,
  type EditableKind,
  type EditorRule,
  type RuleRow,
  type Segment,
} from "./rules";
import { ImportDialog } from "./ImportDialog";
import { PreviewCard } from "./PreviewCard";
import { fitListbox } from "../../components/OptionList";
import { useNotify } from "../../components/notify";
import { PaneItem, TwoPane } from "../../components/TwoPane";
import { zhDndA11y } from "../../components/dndA11y";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  // 侧栏底部的操作：字重与规则条目一致
  sideAction: { justifyContent: "flex-start", fontWeight: tokens.fontWeightRegular },
  // 主内容的排布（滚动与内边距由 TwoPane 提供）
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
  // 片段、目录层标签获得键盘焦点时的外框
  focusRing: { ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "1px" } },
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
  chipText: {
    maxWidth: "100%",
    background: tokens.colorNeutralBackground3,
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    fontFamily: tokens.fontFamilyMonospace,
    fontSize: "12px",
    ":focus-within": { border: "1px solid var(--b23-brand)" },
  },
  // 文字片段的输入框与一份看不见的同样文字叠在一格里，宽度由文字撑开（中文、空格都量得准）
  textBox: { display: "inline-grid", gridTemplateColumns: "minmax(0,auto)", minWidth: 0 },
  textMirror: { gridArea: "1 / 1", visibility: "hidden", whiteSpace: "pre", overflow: "hidden", minWidth: "6px", paddingRight: "1px" },
  textInput: {
    gridArea: "1 / 1",
    width: "100%",
    minWidth: 0,
    padding: 0,
    border: "none",
    outline: "none",
    background: "transparent",
    color: "inherit",
    font: "inherit",
    whiteSpace: "pre",
    cursor: "text",
  },
  chipOpt: { border: `1.5px dashed ${tokens.colorNeutralStroke1}`, padding: "2px 8px", height: "auto", minHeight: "34px", gap: "6px", background: "transparent" },
  // 规则适用的类型没有这个变量：去掉品牌色
  chipUnavailable: { background: tokens.colorNeutralBackground3, color: tokens.colorNeutralForeground3, border: `1px solid ${tokens.colorNeutralStroke2}` },
  varIcon: { width: "16px", height: "16px", color: "var(--b23-brand-fg)" },
  varIconOff: { color: "inherit" },
  // 拖动中的副本
  chipLifted: { boxShadow: tokens.shadow16, cursor: "grabbing", whiteSpace: "pre" },
  // 可选段内部的放置区：空的时候也留出位置，拖到上面时高亮
  chipsInner: { minWidth: "56px", minHeight: "30px", padding: "0 2px", borderRadius: "var(--b23-r-s)" },
  dropOver: { background: "var(--b23-brand-softer)", border: "1.5px dashed var(--b23-brand)" },
  dropHint: { fontSize: "11px", color: tokens.colorNeutralForeground4, padding: "0 4px" },
  rowLabelDrag: { cursor: "grab", userSelect: "none", touchAction: "none", borderRadius: "var(--b23-r-s)", ":hover": { color: tokens.colorNeutralForeground1 } },
  fmt: { fontSize: "11px", padding: "0 5px", borderRadius: "4px", background: "rgba(127,127,127,.16)", color: tokens.colorNeutralForeground2 },
  srOnly: { position: "absolute", width: "1px", height: "1px", overflow: "hidden", clip: "rect(0 0 0 0)" },
});

/** 每层目录的缩进 */
const INDENT = 24;

/** 变量目录随规则库一起载入，页面在载入之后才渲染编辑器 */
const varDef = (name: string) => useNaming.getState().variables.find((v) => v.name === name);

/** 弹窗里能编辑的参数：名称、单位、读屏名称；digits 表示只能填数字，最多几位 */
const FORMATTER_FIELD: Record<EditableKind, { label: string; unit?: string; aria: string; digits?: number }> = {
  pad: { label: tr`补零到`, unit: tr`位`, aria: tr`补零到的位数`, digits: 2 },
  truncate: { label: tr`最多`, unit: tr`字`, aria: tr`最多保留的字数`, digits: 3 },
  date: { label: tr`日期格式`, aria: tr`日期格式` },
  default: { label: tr`为空时用`, aria: tr`变量为空时使用的文字` },
};

/** 输入框里的值 ↔ 格式的参数；数字清空时记为 0，显示为空 */
function fieldValue(f: Formatter): string {
  if (f.type === "pad") return f.width ? String(f.width) : "";
  if (f.type === "truncate") return f.max ? String(f.max) : "";
  return formatterArg(f);
}
function withValue(f: Formatter, v: string): Formatter {
  const n = Number(v.replace(/[^0-9]/g, ""));
  switch (f.type) {
    case "pad":
      return { ...f, width: n };
    case "truncate":
      return { ...f, max: n };
    case "date":
      return { ...f, pattern: v };
    case "default":
      return { ...f, text: v };
    default:
      return f;
  }
}

/** 新插入的变量片段；时间变量必须有日期格式，插入时就带上 */
const newVar = (name: string): Segment => ({
  id: segId(),
  type: "var",
  name,
  formatters: varDef(name)?.type === "time" ? [newFormatter("date")] : [],
});

/** 按哪个类型判断变量能不能用；与预览的类型一致 */
const RuleTypeCtx = createContext<NamingContext>("normal");

/** "编号"变量指向哪个序号，是整条规则的选项 */
const NumberCtx = createContext<{ value: NumberAlias; set: (v: NumberAlias) => void }>({ value: "order", set: () => {} });

/** 片段的读屏名字 */
function segName(seg?: Segment): string {
  if (!seg) return tr`片段`;
  if (seg.type === "var") return tr`“${varLabel(seg.name)}”片段`;
  if (seg.type === "text") return tr`文字“${seg.value}”`;
  if (seg.type === "raw") return rawLabel(seg.fragment);
  return tr`可选段`;
}

function FormatterEditor({ seg, onChange }: { seg: Extract<Segment, { type: "var" }>; onChange: (s: Segment) => void }) {
  const def = varDef(seg.name);
  const reason = unavailableReason(def, useContext(RuleTypeCtx));
  const number = useContext(NumberCtx);
  const box = useRef<HTMLDivElement>(null);
  const addable = formattersFor(def?.type).filter((k) => !seg.formatters.some((f) => f.type === k));
  const set = (i: number, f: Formatter | null) => {
    const fs = [...seg.formatters];
    if (f) fs[i] = f;
    else fs.splice(i, 1);
    onChange({ ...seg, formatters: fs });
  };
  // 添加、移除之后按下的按钮会消失，把焦点接到新的输入框或添加按钮上，否则焦点会掉出弹窗
  const focusOn = (selector: string) => setTimeout(() => box.current?.querySelector<HTMLElement>(selector)?.focus(), 0);
  return (
    <div ref={box} style={{ display: "grid", gap: 10, width: 280 }}>
      <div>
        <Text weight="semibold">{varLabel(seg.name)}</Text>
        <Text size={200} block style={{ color: tokens.colorNeutralForeground3 }}>
          {`{${seg.name}}`}
          {def && tr` · 示例：${sampleText(def)}`}
        </Text>
        {reason && (
          <Text size={200} block style={{ color: tokens.colorStatusWarningForeground1 }}>
            {reason}
          </Text>
        )}
      </div>
      {seg.name === "number" && (
        <Field label={tr`编号取自`} hint={tr`对整条规则生效`} size="small">
          <Dropdown
            {...fitListbox}
            size="small"
            value={NUMBER_ALIASES.find(([v]) => v === number.value)?.[1]}
            selectedOptions={[number.value]}
            onOptionSelect={(_, d) => d.optionValue && number.set(d.optionValue as NumberAlias)}
            style={{ minWidth: 0 }}
          >
            {NUMBER_ALIASES.map(([v, label]) => (
              <Option key={v} value={v}>
                {label}
              </Option>
            ))}
          </Dropdown>
        </Field>
      )}
      <Divider />
      <Text size={200} weight="semibold">
        {tr`格式化`}
      </Text>
      {seg.formatters.map((f, i) => {
        const field = f.type in FORMATTER_FIELD ? FORMATTER_FIELD[f.type as EditableKind] : undefined;
        return (
          <div key={i} data-fmt={f.type} style={{ display: "grid", gridTemplateColumns: "52px minmax(0,1fr) auto", gap: 6, alignItems: "center" }}>
            <Text size={200}>{field?.label ?? formatterLabel(f.type)}</Text>
            {field ? (
              <Input
                size="small"
                style={{ minWidth: 0 }}
                value={fieldValue(f)}
                onChange={(_, d) => set(i, withValue(f, d.value))}
                inputMode={field.digits ? "numeric" : undefined}
                maxLength={field.digits}
                contentAfter={field.unit}
                aria-label={field.aria}
              />
            ) : (
              <Text size={200}>{formatterArg(f)}</Text>
            )}
            <Button
              size="small"
              appearance="subtle"
              icon={<Dismiss12Regular />}
              onClick={() => {
                set(i, null);
                focusOn("[data-add]");
              }}
              aria-label={tr`移除${formatterLabel(f.type)}`}
            />
          </div>
        );
      })}
      {addable.length > 0 && (
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {addable.map((k) => (
            <Button
              key={k}
              data-add={k}
              size="small"
              icon={<Add16Regular />}
              onClick={() => {
                onChange({ ...seg, formatters: [...seg.formatters, newFormatter(k)] });
                focusOn(`[data-fmt="${k}"] input`);
              }}
            >
              {formatterLabel(k)}
            </Button>
          ))}
        </div>
      )}
    </div>
  );
}

/** 一行里的片段共用的状态与操作，由 RowChips 提供 */
interface RowApi {
  /** 拖动时指针正停在哪个可选段里（用来高亮它） */
  overOpt: string | null;
  /** 键盘移动：-1 向左，1 向右 */
  move: (id: string, dir: -1 | 1) => void;
  /** 键盘删除 */
  remove: (id: string) => void;
}
const RowCtx = createContext<RowApi>({ overOpt: null, move: () => {}, remove: () => {} });

function SortableChip({ seg, onChange, onRemove }: { seg: Segment; onChange: (s: Segment) => void; onRemove: () => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, isDragging } = useSortable({ id: seg.id });
  const row = useContext(RowCtx);
  const ruleType = useContext(RuleTypeCtx);
  // 拖动时原位置留一个半透明的占位，跟随指针的是 DragOverlay 里的副本；
  // 换位用布局动画平滑移动（只动位置，不改大小）
  // 明确给出 1：motion 组件在样式值变为 undefined 时会保留上一次的值，不写的话拖完会一直半透明
  const style: React.CSSProperties = { opacity: isDragging ? 0.35 : 1 };
  const layoutProps = { layout: "position" as const, transition: layoutSpring };
  // 拖动绑定在整个片段上
  const drag = {
    ...attributes,
    ...listeners,
    "data-seg": seg.id,
    "aria-roledescription": tr`可拖动的片段`,
    "aria-keyshortcuts": "Control+Shift+ArrowLeft Control+Shift+ArrowRight Delete",
    onKeyDown: (e: React.KeyboardEvent) => {
      // 只处理焦点就在这个片段上的按键：弹窗、输入框、内层片段里的按键也会冒泡上来，不归这一层管
      if (e.target !== e.currentTarget || isDragging) return;
      if (e.ctrlKey && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
        e.preventDefault();
        row.move(seg.id, e.key === "ArrowLeft" ? -1 : 1);
      } else if (e.key === "Delete") {
        e.preventDefault();
        row.remove(seg.id);
      }
    },
  };
  // 只给鼠标用，键盘按 Delete
  const removeBtn = (
    <span
      className={mergeClasses("b23-chip-x", s.chipX)}
      aria-hidden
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
      <motion.span ref={setNodeRef} style={style} {...layoutProps} className={mergeClasses("b23-chip", s.chip, s.focusRing, s.chipText)} {...drag} role="group" aria-label={segName(seg)}>
        <span className={s.textBox}>
          <span aria-hidden className={s.textMirror}>
            {seg.value || " "}
          </span>
          <input className={s.textInput} size={1} value={seg.value} onChange={(e) => onChange({ ...seg, value: e.target.value })} aria-label={tr`文字内容`} />
        </span>
        {removeBtn}
      </motion.span>
    );

  if (seg.type === "optional")
    return (
      <motion.span
        ref={setNodeRef}
        style={style}
        {...layoutProps}
        className={mergeClasses("b23-chip", s.chip, s.focusRing, s.chipOpt, row.overOpt === seg.id && s.dropOver)}
        {...drag}
        role="group"
        aria-label={segName(seg)}
      >
        <Tooltip content={tr`里面任意一个变量为空时，整段省略`} relationship="description">
          <span style={{ fontSize: 11, color: tokens.colorNeutralForeground3 }}>{tr`可选`}</span>
        </Tooltip>
        <span onPointerDown={(e) => e.stopPropagation() /* 拖里面的片段时不带动整个可选段 */}>
          <ChipList containerId={seg.id} compact segments={seg.children} onChange={(children) => onChange({ ...seg, children })} />
        </span>
        {removeBtn}
      </motion.span>
    );

  if (seg.type === "raw")
    return (
      <motion.span ref={setNodeRef} style={style} {...layoutProps} className={mergeClasses("b23-chip", s.chip, s.focusRing, s.chipOpt)} {...drag} role="group" aria-label={segName(seg)}>
        <Tooltip content={tr`在“文本”视图里修改`} relationship="description">
          <span>{rawLabel(seg.fragment)}</span>
        </Tooltip>
        {removeBtn}
      </motion.span>
    );

  const def = varDef(seg.name);
  const off = !!unavailableReason(def, ruleType);
  return (
    <Popover withArrow trapFocus positioning="below-start">
      <PopoverTrigger disableButtonEnhancement>
        <motion.span ref={setNodeRef} style={style} {...layoutProps} className={mergeClasses("b23-chip", s.chip, s.focusRing, s.chipVar, off && s.chipUnavailable)} {...drag}>
          <BracesVariable20Regular className={mergeClasses(s.varIcon, off && s.varIconOff)} />
          {varLabel(seg.name)}
          {seg.formatters.map((f, i) => (
            <span key={i} className={s.fmt}>
              {formatterLabel(f.type)} {formatterArg(f)}
            </span>
          ))}
          {removeBtn}
        </motion.span>
      </PopoverTrigger>
      <PopoverSurface>
        <FormatterEditor seg={seg} onChange={onChange} />
      </PopoverSurface>
    </Popover>
  );
}

/** 根容器（一行本身）的 id；可选段的容器 id 就是可选段自己的 id */
const ROOT = "root";
const DROP = "drop:";

type OptionalSeg = Extract<Segment, { type: "optional" }>;

/** 不让 dnd-kit 用变换"预演"换位：顺序在拖动过程中直接改，位置变化交给 motion 的布局动画，宽度不同的片段也不会互相挤压变形 */
const noPreview = () => null;

/** 一个容器（一行或一个可选段）里的片段列表；拖放由外层 RowChips 统一处理。tail 接在最后一个片段后面，跟着一起换行 */
function ChipList({ containerId, segments, onChange, compact, tail }: { containerId: string; segments: Segment[]; onChange: (segs: Segment[]) => void; compact?: boolean; tail?: React.ReactNode }) {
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
        {compact && !segments.length && <span className={s.dropHint}>{tr`拖入片段`}</span>}
        {tail}
      </span>
    </SortableContext>
  );
}

/** 拖动时跟随指针的片段外观 */
function ChipPreview({ seg }: { seg: Segment }) {
  const s = useStyles();
  const ruleType = useContext(RuleTypeCtx);
  if (seg.type === "text") return <span className={mergeClasses(s.chip, s.chipText, s.chipLifted)}>{seg.value || " "}</span>;
  if (seg.type === "raw") return <span className={mergeClasses(s.chip, s.chipOpt, s.chipLifted)}>{rawLabel(seg.fragment)}</span>;
  if (seg.type === "optional")
    return (
      <span className={mergeClasses(s.chip, s.chipOpt, s.chipLifted)}>
        <span style={{ fontSize: 11, color: tokens.colorNeutralForeground3 }}>{tr`可选`}</span>
        {seg.children.map((c) => (c.type === "var" ? varLabel(c.name) : c.type === "text" ? c.value : "…")).join("")}
      </span>
    );
  const def = varDef(seg.name);
  const off = !!unavailableReason(def, ruleType);
  return (
    <span className={mergeClasses(s.chip, s.chipVar, off && s.chipUnavailable, s.chipLifted)}>
      <BracesVariable20Regular className={mergeClasses(s.varIcon, off && s.varIconOff)} />
      {varLabel(seg.name)}
      {seg.formatters.map((f, i) => (
        <span key={i} className={s.fmt}>
          {formatterLabel(f.type)} {formatterArg(f)}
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
 * 键盘不走拖放，按一次键移动一步（moveByKey）。
 */
function RowChips({ segments, onChange }: { segments: Segment[]; onChange: (segs: Segment[]) => void }) {
  const s = useStyles();
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }));
  const [activeId, setActiveId] = useState<string | null>(null);
  const [overOpt, setOverOpt] = useState<string | null>(null);
  // 拖动过程中会多次改动片段，回调里总是读最新的一份
  const segsRef = useRef(segments);
  segsRef.current = segments;
  const commit = (next: Segment[]) => {
    segsRef.current = next;
    onChange(next);
  };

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
    commit(next);
  };

  const end = () => {
    setActiveId(null);
    setOverOpt(null);
    lastOver.current = null;
    justMoved.current = false;
  };

  const [announce, setAnnounce] = useState("");
  const insertBtn = useRef<HTMLButtonElement>(null);
  // 片段换了容器或被删掉后元素会重建，等渲染完再放回焦点；一个片段都不剩时放到"插入"按钮上
  const focusSeg = (id?: string) => setTimeout(() => (id ? document.querySelector<HTMLElement>(`[data-seg="${id}"]`) : insertBtn.current)?.focus(), 0);

  /** 键盘移动一步：与相邻片段交换；相邻的是可选段就进入它；已经在可选段的边上就移到它外面 */
  const moveByKey = (id: string, dir: -1 | 1) => {
    const segs = segsRef.current;
    const from = findContainer(segs, id);
    if (!from) return;
    const list = childrenOf(segs, from);
    const i = list.findIndex((x) => x.id === id);
    const item = list[i];
    const beside = list[i + dir];
    const rest = list.filter((x) => x.id !== id);
    let next: Segment[];
    let how = tr`移到了`;
    if (beside?.type === "optional" && item.type !== "optional") {
      // 从左边进放在开头，从右边进放在末尾
      next = withChildren(rest, beside.id, dir > 0 ? [item, ...beside.children] : [...beside.children, item]);
      how = tr`移进了可选段，排在`;
    } else if (beside) {
      next = withChildren(segs, from, arrayMove(list, i, i + dir));
    } else if (from !== ROOT) {
      const outer = withChildren(segs, from, rest);
      const at = outer.findIndex((x) => x.id === from) + (dir > 0 ? 1 : 0);
      next = [...outer.slice(0, at), item, ...outer.slice(at)];
      how = tr`移出了可选段，排在`;
    } else return;
    commit(next);
    const now = childrenOf(next, findContainer(next, id) ?? ROOT);
    setAnnounce(tr`${segName(item)}${how}第 ${now.findIndex((x) => x.id === id) + 1} 个，共 ${now.length} 个`);
    focusSeg(id);
  };

  /** 键盘删除：焦点接到旁边的片段；可选段里删空了就接到可选段上 */
  const removeByKey = (id: string) => {
    const segs = segsRef.current;
    const from = findContainer(segs, id);
    if (!from) return;
    const list = childrenOf(segs, from);
    const i = list.findIndex((x) => x.id === id);
    const rest = list.filter((x) => x.id !== id);
    commit(withChildren(segs, from, rest));
    setAnnounce(tr`删除了${segName(list[i])}`);
    focusSeg((list[i + 1] ?? list[i - 1])?.id ?? (from === ROOT ? undefined : from));
  };

  const active = activeId ? find(segments, activeId) : undefined;
  return (
    <DndContext
      sensors={sensors}
      accessibility={zhDndA11y(tr`这个片段`, (id) => segName(find(segments, String(id))), tr`按住鼠标拖动可以移动片段；用键盘时按 Ctrl+Shift+左右方向键移动当前片段，按 Delete 删除。`)}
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
      <RowCtx.Provider value={{ overOpt, move: moveByKey, remove: removeByKey }}>
        <ChipList
          containerId={ROOT}
          segments={segments}
          onChange={onChange}
          tail={
            <>
              <InsertMenu ref={insertBtn} onInsert={(seg) => onChange([...segments, seg])} />
              <span aria-live="polite" className={s.srOnly}>
                {announce}
              </span>
            </>
          }
        />
      </RowCtx.Provider>
      <DragOverlay dropAnimation={null}>{active ? <ChipPreview seg={active} /> : null}</DragOverlay>
    </DndContext>
  );
}

function InsertMenu({ ref, onInsert }: { ref?: React.Ref<HTMLButtonElement>; onInsert: (seg: Segment) => void }) {
  const ruleType = useContext(RuleTypeCtx);
  const variables = useNaming((x) => x.variables);
  const groups = [...new Set(variables.map((v) => v.group))];
  return (
    <Menu hasIcons>
      <MenuTrigger disableButtonEnhancement>
        <Button ref={ref} size="small" appearance="subtle" icon={<Add20Regular />}>
          {tr`插入`}
        </Button>
      </MenuTrigger>
      <MenuPopover style={{ maxHeight: 420, overflow: "auto" }}>
        <MenuList>
          <MenuItem icon={<TextT20Regular />} onClick={() => onInsert({ id: segId(), type: "text", value: " - " })}>
            {tr`文字`}
          </MenuItem>
          <MenuItem
            icon={<SquareHint20Regular />}
            subText={tr`变量为空时，整段省略`}
            onClick={() => onInsert({ id: segId(), type: "optional", children: [{ id: segId(), type: "text", value: " - " }] })}
          >
            {tr`可选段`}
          </MenuItem>
          {groups.map((g) => (
            <MenuGroup key={g}>
              <MenuGroupHeader>{GROUP_LABEL[g]}</MenuGroupHeader>
              {variables.filter((v) => v.group === g).map((v) => {
                const reason = unavailableReason(v, ruleType);
                return (
                  <MenuItem
                    key={v.name}
                    onClick={() => onInsert(newVar(v.name))}
                    secondaryContent={reason ?? sampleText(v)}
                    style={reason ? { color: tokens.colorNeutralForeground4 } : undefined}
                  >
                    {varLabel(v.name)}
                  </MenuItem>
                );
              })}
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
function RuleRowCard({ row, index, last, onChange, onRemove }: { row: RuleRow; index: number; last: boolean; onChange: (r: RuleRow) => void; onRemove: () => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: row.id, disabled: last });
  const [tip, setTip] = useState(false);
  const label = (
    <span className={mergeClasses(s.rowLabel, !last && s.rowLabelDrag, !last && s.focusRing)} {...(last ? {} : { ...attributes, ...listeners, "aria-roledescription": tr`可拖动的目录层` })}>
      {last ? <Document20Regular /> : <Folder20Regular />}
      {last ? tr`文件名` : tr`第 ${index + 1} 层目录`}
    </span>
  );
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
        boxShadow: isDragging ? tokens.shadow16 : undefined,
      }}
    >
      {last ? (
        label
      ) : (
        // 拖动中指针一直在标签上，不让提示挡着
        <Tooltip content={tr`拖动调整层级`} relationship="description" visible={tip && !isDragging} onVisibleChange={(_, d) => setTip(d.visible)}>
          {label}
        </Tooltip>
      )}
      <div style={{ minWidth: 0 }}>
        <RowChips segments={row.segments} onChange={(segs) => onChange({ ...row, segments: segs })} />
      </div>
      <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
        {!last && (
          <Tooltip content={tr`这一层里任意一个变量为空时，不创建这层目录`} relationship="description">
            <Switch checked={row.optional} onChange={(_, d) => onChange({ ...row, optional: d.checked })} label={tr`可选`} />
          </Tooltip>
        )}
        {!last && (
          <Tooltip content={tr`删除这一层`} relationship="label">
            <Button size="small" appearance="subtle" icon={<Delete16Regular />} onClick={onRemove} data-remove-row />
          </Tooltip>
        )}
      </span>
    </div>
  );
}

/** 预览与校验：停止改动 150ms 后请求，只采用最后一次的结果 */
function usePreview(rule: EditorRule | undefined, context: NamingContext) {
  const [preview, setPreview] = useState<NamingPreview | null>(null);
  const notify = useNotify();
  useEffect(() => {
    if (!rule) return;
    let alive = true;
    const t = setTimeout(() => {
      naming
        .preview(toTemplate(rule.rows), rule.options, [context])
        .then((p) => alive && setPreview(p))
        .catch((e: unknown) => alive && notify.error(e, tr`预览失败`));
    }, 150);
    return () => {
      alive = false;
      clearTimeout(t);
    };
    // rule 来自 store 或 useMemo，内容不变时引用不变
  }, [rule, context, notify]);
  return preview;
}

/** 文本视图：core 解析成功后写回编辑稿，解析不了时在下方指出位置 */
function TextView({ rule, text, onChange, onValid }: { rule: EditorRule; text: string; onChange: (t: Template) => void; onValid: (ok: boolean) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const latest = useRef(0);
  const input = (v: string) => {
    setTyped(v);
    // 解析有结果之前不让保存，否则存下的会是上一次的内容
    onValid(false);
    const n = ++latest.current;
    naming
      .parseText(v)
      .then((t) => {
        if (n !== latest.current) return;
        setError(null);
        onValid(true);
        onChange(t);
      })
      .catch((e: unknown) => n === latest.current && setError(errorText(e)));
  };
  // 离开文本视图时，没有解析成功的文字作废，编辑稿仍是最后一次有效的内容
  useEffect(
    () => () => {
      latest.current++;
      onValid(true);
    },
    [onValid],
  );
  return (
    <Field validationMessage={error ?? undefined} validationState={error ? "error" : "none"} hint={tr`{变量|格式}，<可选段>，[选项1|选项2]，用 / 分隔文件夹`}>
      <Textarea
        aria-label={tr`规则文本`}
        value={typed ?? text}
        readOnly={rule.builtin}
        onChange={(_, d) => input(d.value)}
        resize="vertical"
        spellCheck={false}
        textarea={{ style: { fontFamily: tokens.fontFamilyMonospace, minHeight: 72 } }}
      />
    </Field>
  );
}

export function NamingPage() {
  const load = useNaming((x) => x.load);
  const ready = useNaming((x) => !!x.book);
  const [error, setError] = useState<string | null>(null);
  const reload = () => {
    setError(null);
    load().catch((e: unknown) => setError(errorText(e)));
  };
  useEffect(reload, [load]);
  if (ready) return <RuleEditor />;
  return (
    <TwoPane title={tr`命名规则`} sideLabel={tr`规则库`} back={{ label: tr`设置`, onClick: () => useUi.getState().setPage("settings") }} side={null}>
      {error ? (
        <div style={{ display: "grid", gap: 12, justifyItems: "start" }}>
          <Text>{tr`读取命名规则失败：${error}`}</Text>
          <Button onClick={reload}>{tr`重试`}</Button>
        </div>
      ) : (
        <Spinner size="small" label={tr`正在读取命名规则…`} />
      )}
    </TwoPane>
  );
}

function RuleEditor() {
  const s = useStyles();
  const notify = useNotify();
  const surfaceMotion = useSurfaceMotion();
  const book = useNaming((x) => x.book)!;
  const drafts = useNaming((x) => x.drafts);
  const activeId = useNaming((x) => x.activeId);
  const { setActive, edit, discard, create, save, remove, bind } = useNaming.getState();

  const saved = book.rules.find((r) => r.rule.id === activeId) ?? book.rules[0];
  const base = useMemo(() => toEditor(saved), [saved]);
  const rule = drafts[activeId] ?? base;
  const dirty = !!drafts[rule.id];
  const update = (r: EditorRule) => !r.builtin && edit(r);

  const [mode, setMode] = useState<"visual" | "text">("visual");
  const [importOpen, setImportOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [textValid, setTextValid] = useState(true);
  // 预览的类型跟着规则走，手动选过的只对这条规则有效
  const [picked, setPicked] = useState<{ id: string; context: NamingContext } | null>(null);
  const context = picked?.id === rule.id ? picked.context : defaultContext(book, rule.id);
  const preview = usePreview(rule, context);
  const bound = boundContexts(book, rule.id);

  const nameInput = useRef<HTMLInputElement>(null);
  const addRowBtn = useRef<HTMLButtonElement>(null);

  const startNew = (name: string, rows: RuleRow[], options: EditorRule["options"] = {}) => {
    create(name, { rows, options });
    setMode("visual");
    // 新建后先起名字
    setTimeout(() => {
      nameInput.current?.focus();
      nameInput.current?.select();
    }, 0);
  };
  const focusActiveRule = () => setTimeout(() => document.querySelector<HTMLElement>('main nav [aria-current="true"]')?.focus(), 0);
  const run = async (what: string, f: () => Promise<void>) => {
    setBusy(true);
    try {
      await f();
    } catch (e) {
      notify.error(e, what);
    } finally {
      setBusy(false);
    }
  };

  const setRow = (i: number, row: RuleRow) => update({ ...rule, rows: rule.rows.map((r, j) => (j === i ? row : r)) });
  const removeRow = (i: number) => {
    update({ ...rule, rows: rule.rows.filter((_, j) => j !== i) });
    // 删除按钮随这一层消失，焦点接到补上来的那一层；一层都不剩时放到"添加目录层"上
    setTimeout(() => {
      const left = document.querySelectorAll<HTMLElement>("[data-remove-row]");
      (left[Math.min(i, left.length - 1)] ?? addRowBtn.current)?.focus();
    }, 0);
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

  const number = { value: (rule.options.number ?? "order") as NumberAlias, set: (v: NumberAlias) => update({ ...rule, options: { ...rule.options, number: v } }) };

  const paneItem = (id: string, name: string) => {
    const used = boundContexts(book, id);
    const note = [used.length ? tr`用于${used.map(contextLabel).join(tr`、`)}` : "", drafts[id] ? tr`未保存` : ""].filter(Boolean).join(" · ");
    return (
      <PaneItem key={id} active={id === rule.id} onClick={() => setActive(id)}>
        <span style={{ display: "grid", gap: 2 }}>
          <span>{ruleName(id, name)}</span>
          {note && (
            <Text size={200} weight="regular" style={{ color: tokens.colorNeutralForeground3 }}>
              {note}
            </Text>
          )}
        </span>
      </PaneItem>
    );
  };
  const heading = (text: string) => (
    <Text size={200} weight="semibold" style={{ padding: "8px 12px 4px", color: tokens.colorNeutralForeground3 }}>
      {text}
    </Text>
  );
  const custom = book.rules.filter((r) => !r.builtin);
  const unsaved = Object.values(drafts).filter((d) => d.isNew);

  return (
    <TwoPane
      title={tr`命名规则`}
      sideLabel={tr`规则库`}
      back={{ label: tr`设置`, onClick: () => useUi.getState().setPage("settings") }}
      contentClassName={s.main}
      side={
        <>
          {custom.length + unsaved.length > 0 && heading(tr`我的规则`)}
          {custom.map((r) => paneItem(r.rule.id, drafts[r.rule.id]?.name ?? r.rule.name))}
          {unsaved.map((d) => paneItem(d.id, d.name))}
          <Button
            appearance="subtle"
            icon={<Add20Regular />}
            className={s.sideAction}
            onClick={() => startNew(tr`新规则`, [{ id: segId(), optional: false, segments: [newVar("leaf_title")] }])}
          >
            {tr`新建规则`}
          </Button>
          <Button appearance="subtle" icon={<ArrowImport20Regular />} className={s.sideAction} onClick={() => setImportOpen(true)}>
            {tr`从 2.x 规则转换…`}
          </Button>
          {heading(tr`内置规则`)}
          {book.rules.filter((r) => r.builtin).map((r) => paneItem(r.rule.id, r.rule.name))}
        </>
      }
    >
      <div style={{ display: "flex", alignItems: "flex-end", gap: 12, flexWrap: "wrap" }}>
        {/* 窗口窄时由名称让出宽度，这一行不折行 */}
        <Field label={tr`规则名称`} style={{ flex: "1 1 140px", minWidth: 0, maxWidth: 280 }}>
          <Input ref={nameInput} value={rule.builtin ? ruleName(rule.id, rule.name) : rule.name} readOnly={rule.builtin} onChange={(_, d) => update({ ...rule, name: d.value })} />
        </Field>
        <Field label={tr`下载时用于`}>
          {/* 一个类型只用一条规则：在这里选上，就不再用原来那条；取消则改回内置规则 */}
          <Dropdown
            {...fitListbox}
            multiselect
            disabled={rule.isNew || busy}
            placeholder={rule.isNew ? tr`保存后可以设置` : tr`没有在用`}
            value={bound.map(contextLabel).join(tr`、`)}
            selectedOptions={bound}
            onOptionSelect={(_, d) => {
              const c = d.optionValue as NamingContext | undefined;
              if (c) void run(tr`设置失败`, () => bind(c, d.selectedOptions.includes(c) ? rule.id : null));
            }}
            style={{ minWidth: 0, width: 180 }}
          >
            {CONTEXTS.map(([c, label]) => (
              <Option key={c} value={c}>
                {label}
              </Option>
            ))}
          </Dropdown>
        </Field>
        <div style={{ display: "flex", alignItems: "center", gap: 4, marginLeft: "auto" }}>
          <Tooltip content={tr`复制为新规则`} relationship="label">
            <Button appearance="subtle" icon={<Copy20Regular />} onClick={() => startNew(tr`${ruleName(rule.id, rule.name)} 副本`, toRows(toTemplate(rule.rows)), rule.options)} />
          </Tooltip>
          {!rule.builtin && !rule.isNew && (
            <Tooltip content={tr`删除规则`} relationship="label">
              <Button appearance="subtle" icon={<Delete20Regular />} onClick={() => setConfirmDelete(true)} />
            </Tooltip>
          )}
          <TabList size="small" selectedValue={mode} onTabSelect={(_, d) => setMode(d.value as typeof mode)}>
            <Tab value="visual" icon={<DesignIdeas20Regular />}>
              {tr`可视化`}
            </Tab>
            <Tab value="text" icon={<Code20Regular />}>
              {tr`文本`}
            </Tab>
          </TabList>
        </div>
      </div>

      {rule.builtin && (
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
          {tr`内置规则不能修改，可以复制为新规则再改。`}
        </Text>
      )}

      {mode === "visual" ? (
        // inert：内置规则只能看，不能点、也不进入 Tab 顺序
        <div style={{ display: "grid", gap: 8 }} inert={rule.builtin}>
          {/* 目录层可以上下拖动调整顺序（按住左侧"第 N 层目录"拖）；文件名一行固定在最后 */}
          <NumberCtx.Provider value={number}>
            <RuleTypeCtx.Provider value={context}>
              <DndContext
                sensors={rowSensors}
                accessibility={zhDndA11y(tr`这一层目录`, (id) => tr`第 ${rule.rows.findIndex((r) => r.id === id) + 1} 层目录`)}
                collisionDetection={closestCenter}
                onDragEnd={onRowDragEnd}
              >
                <SortableContext items={rule.rows.slice(0, -1).map((r) => r.id)} strategy={verticalListSortingStrategy}>
                  {rule.rows.map((row, i) => (
                    <RuleRowCard key={row.id} row={row} index={i} last={i === rule.rows.length - 1} onChange={(r) => setRow(i, r)} onRemove={() => removeRow(i)} />
                  ))}
                </SortableContext>
              </DndContext>
            </RuleTypeCtx.Provider>
          </NumberCtx.Provider>
          {!rule.builtin && (
            <Button
              ref={addRowBtn}
              appearance="subtle"
              icon={<Add20Regular />}
              style={{ justifySelf: "start" }}
              // 加在文件名上面，也就是最深的一层目录
              onClick={() => update({ ...rule, rows: [...rule.rows.slice(0, -1), { id: segId(), optional: false, segments: [] }, rule.rows[rule.rows.length - 1]] })}
            >
              {tr`添加目录层`}
            </Button>
          )}
        </div>
      ) : (
        <TextView key={rule.id} rule={rule} text={preview?.text ?? ""} onChange={(t) => update({ ...rule, rows: toRows(t) })} onValid={setTextValid} />
      )}

      <PreviewCard preview={preview} layers={rule.rows.length} context={context} onContext={(c) => setPicked({ id: rule.id, context: c })} />

      {dirty && (
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
          <Button
            disabled={busy}
            onClick={() => {
              discard(rule.id);
              setMode("visual");
              focusActiveRule();
            }}
          >
            {rule.isNew ? tr`放弃` : tr`撤销修改`}
          </Button>
          <Button appearance="primary" disabled={busy || !textValid || !preview?.valid} onClick={() => void run(tr`没有保存命名规则`, () => save(rule.id))}>
            {tr`保存`}
          </Button>
        </div>
      )}

      <ImportDialog open={importOpen} onClose={() => setImportOpen(false)} onImport={(t) => startNew(tr`从 2.x 转换的规则`, toRows(t))} />
      <Dialog modalType="alert" open={confirmDelete} onOpenChange={(_, d) => setConfirmDelete(d.open)} {...surfaceMotion}>
        <DialogSurface style={{ maxWidth: 440 }}>
          <DialogBody>
            <DialogTitle>{tr`删除“${ruleName(rule.id, rule.name)}”？`}</DialogTitle>
            <DialogContent>{tr`${bound.length ? tr`${bound.map(contextLabel).join(tr`、`)}会改用内置规则。` : ""}已经在下载列表里的任务不受影响。删除后不能恢复。`}</DialogContent>
            <DialogActions>
              <Button onClick={() => setConfirmDelete(false)}>{tr`取消`}</Button>
              <Button
                appearance="primary"
                onClick={() => {
                  setConfirmDelete(false);
                  void run(tr`没有删除命名规则`, () => remove(rule.id)).then(focusActiveRule);
                }}
              >
                {tr`删除`}
              </Button>
            </DialogActions>
          </DialogBody>
        </DialogSurface>
      </Dialog>
    </TwoPane>
  );
}
