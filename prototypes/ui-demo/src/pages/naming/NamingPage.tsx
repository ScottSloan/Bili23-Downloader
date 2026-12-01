/**
 * 可视化命名编辑器（草案 02 §8；ADR-008 指定 dnd-kit）。
 * - 每一行是一层目录，最后一行是文件名；整行可以设为"可选"（变量为空时这一层省略）；
 * - 片段是"芯片"：变量芯片点开设置格式化器链，文字芯片直接编辑，可选段是虚线括号容器；
 * - 同一行内拖拽排序，支持键盘（空格拾起、方向键移动、空格放下）；
 * - 预览与诊断在 P5 中调用 core 的 `naming.preview`，demo 为前端模拟。
 *
 * demo 未实现：跨行拖拽、拖入可选段、FirstOf 容器、高级文本视图的编辑（只读展示）。
 */
import { useMemo, useState } from "react";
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
  ReOrderDotsVertical16Regular,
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
  closestCenter,
  useSensor,
  useSensors,
  type DragEndEvent,
} from "@dnd-kit/core";
import {
  SortableContext,
  arrayMove,
  horizontalListSortingStrategy,
  sortableKeyboardCoordinates,
  useSortable,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { AnimatePresence, motion } from "motion/react";
import { useNaming } from "../../store";
import { FORMATTER_LABEL, SAMPLES, VARIABLES, segId, type Formatter, type NamingRule, type RuleRow, type Segment } from "../../mock/naming";
import { fakeRender } from "./fakeRender";

const useStyles = makeStyles({
  root: { display: "grid", gridTemplateColumns: "240px minmax(0,1fr)", height: "100%" },
  lib: { borderRight: "1px solid var(--b23-stroke)", padding: "16px 10px", display: "flex", flexDirection: "column", gap: "4px", overflow: "auto" },
  libItem: {
    textAlign: "left",
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    padding: "8px 10px",
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    display: "grid",
    gap: "2px",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  libOn: { background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  main: { overflow: "auto", padding: "18px 24px 32px", display: "grid", gap: "16px", alignContent: "start" },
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
  chip: {
    display: "inline-flex",
    alignItems: "center",
    gap: "4px",
    height: "30px",
    padding: "0 6px 0 2px",
    borderRadius: "var(--b23-r-m)",
    fontSize: tokens.fontSizeBase300,
    cursor: "pointer",
    userSelect: "none",
    border: "1px solid transparent",
    touchAction: "none",
  },
  chipVar: { background: "var(--b23-brand-soft)", color: tokens.colorNeutralForeground1, border: "1px solid color-mix(in srgb, var(--b23-brand) 35%, transparent)" },
  chipText: { background: tokens.colorNeutralBackground3, border: `1px solid ${tokens.colorNeutralStroke2}`, fontFamily: tokens.fontFamilyMonospace, fontSize: "12px" },
  chipOpt: { border: `1.5px dashed ${tokens.colorNeutralStroke1}`, padding: "2px 6px 2px 2px", height: "auto", minHeight: "34px", gap: "6px", background: "transparent" },
  chipUnavailable: { opacity: 0.55 },
  handle: { display: "grid", placeItems: "center", color: tokens.colorNeutralForeground3, cursor: "grab", width: "16px" },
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

const varDef = (name: string) => VARIABLES.find((v) => v.name === name);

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
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: seg.id });
  const style: React.CSSProperties = {
    transform: CSS.Transform.toString(transform),
    transition,
    zIndex: isDragging ? 5 : undefined,
    boxShadow: isDragging ? "0 6px 16px rgba(0,0,0,.2)" : undefined,
  };
  const handle = (
    <span className={s.handle} {...attributes} {...listeners} aria-label="拖动以调整顺序">
      <ReOrderDotsVertical16Regular />
    </span>
  );

  if (seg.type === "text")
    return (
      <span ref={setNodeRef} style={style} className={mergeClasses(s.chip, s.chipText)}>
        {handle}
        <input
          value={seg.value}
          onChange={(e) => onChange({ ...seg, value: e.target.value })}
          size={Math.max(1, seg.value.length)}
          style={{ border: "none", background: "transparent", color: "inherit", font: "inherit", outline: "none", whiteSpace: "pre" }}
          aria-label="文字片段"
        />
        <span role="button" aria-label="删除" onClick={onRemove} style={{ opacity: 0.5, display: "grid" }}>
          <Dismiss12Regular />
        </span>
      </span>
    );

  if (seg.type === "optional")
    return (
      <span ref={setNodeRef} style={style} className={mergeClasses(s.chip, s.chipOpt)}>
        {handle}
        <Tooltip content="可选段：里面任何一个变量为空时，整段省略" relationship="description">
          <span style={{ fontSize: 11, color: tokens.colorNeutralForeground3 }}>可选</span>
        </Tooltip>
        <ChipList
          segments={seg.children}
          onChange={(children) => onChange({ ...seg, children })}
        />
        <span role="button" aria-label="删除可选段" onClick={onRemove} style={{ opacity: 0.5, display: "grid" }}>
          <Dismiss12Regular />
        </span>
      </span>
    );

  const def = varDef(seg.name);
  return (
    <Popover withArrow trapFocus positioning="below-start">
      <PopoverTrigger disableButtonEnhancement>
        <span ref={setNodeRef} style={style} className={mergeClasses(s.chip, s.chipVar, def?.unavailable && s.chipUnavailable)} tabIndex={0}>
          {handle}
          <BracesVariable20Regular style={{ width: 16, height: 16, color: "var(--b23-brand)" }} />
          {def?.label ?? seg.name}
          {seg.formatters.map((f, i) => (
            <span key={i} className={s.fmt}>
              {FORMATTER_LABEL[f.kind]} {f.arg}
            </span>
          ))}
        </span>
      </PopoverTrigger>
      <PopoverSurface>
        <FormatterEditor seg={seg} onChange={onChange} onRemove={onRemove} />
      </PopoverSurface>
    </Popover>
  );
}

function ChipList({ segments, onChange }: { segments: Segment[]; onChange: (segs: Segment[]) => void }) {
  const s = useStyles();
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }));
  const onDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const from = segments.findIndex((x) => x.id === e.active.id);
    const to = segments.findIndex((x) => x.id === e.over!.id);
    onChange(arrayMove(segments, from, to));
  };
  return (
    <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
      <SortableContext items={segments.map((x) => x.id)} strategy={horizontalListSortingStrategy}>
        <span className={s.chips}>
          {segments.map((seg, i) => (
            <SortableChip
              key={seg.id}
              seg={seg}
              onChange={(n) => onChange(segments.map((x, j) => (j === i ? n : x)))}
              onRemove={() => onChange(segments.filter((_, j) => j !== i))}
            />
          ))}
        </span>
      </SortableContext>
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
    <div className={s.root}>
      <aside className={s.lib}>
        <Text weight="semibold" style={{ padding: "0 10px 8px" }}>
          规则库
        </Text>
        {rules.map((r) => (
          <button key={r.id} className={mergeClasses(s.libItem, r.id === rule.id && s.libOn)} onClick={() => setActive(r.id)}>
            <Text weight={r.id === rule.id ? "semibold" : "regular"}>{r.name}</Text>
            <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
              {r.appliesTo}
              {r.isDefault ? " · 默认" : ""}
            </Text>
          </button>
        ))}
        <Button appearance="subtle" icon={<Add20Regular />} style={{ justifyContent: "flex-start", marginTop: 6 }}>
          新建规则
        </Button>
        <Button appearance="subtle" style={{ justifyContent: "flex-start" }}>
          从 2.x 规则转换…
        </Button>
      </aside>
      <div className={s.main}>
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
            <AnimatePresence initial={false}>
              {rule.rows.map((row, i) => {
                const last = i === rule.rows.length - 1;
                return (
                  <motion.div key={row.id} layout initial={{ opacity: 0, y: -6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, height: 0 }} className={s.rowCard}>
                    <span className={s.rowLabel}>
                      {last ? <Document20Regular /> : <Folder20Regular />}
                      {last ? "文件名" : `第 ${i + 1} 层目录`}
                    </span>
                    <span style={{ display: "flex", alignItems: "center", gap: 4, flexWrap: "wrap" }}>
                      <ChipList segments={row.segments} onChange={(segs) => setRow(i, { ...row, segments: segs })} />
                      <InsertMenu onInsert={(seg) => setRow(i, { ...row, segments: [...row.segments, seg] })} />
                    </span>
                    <span style={{ display: "flex", alignItems: "center", gap: 4 }}>
                      {!last && (
                        <Tooltip content="这一层的变量都为空时，整层目录省略" relationship="description">
                          <Switch checked={row.optional} onChange={(_, d) => setRow(i, { ...row, optional: d.checked })} label="可选" />
                        </Tooltip>
                      )}
                      {!last && <Button size="small" appearance="subtle" icon={<Delete16Regular />} onClick={() => setRow(i, null)} aria-label="删除这一层" />}
                    </span>
                  </motion.div>
                );
              })}
            </AnimatePresence>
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
            <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
              相对于下载文件夹 · 样本来自"星海旅人"
            </Text>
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
          <Text size={200} style={{ color: tokens.colorNeutralForeground4 }}>
            demo 的预览是前端模拟；正式版由 core 渲染，结果与实际下载的文件名完全一致。
          </Text>
        </div>
      </div>
    </div>
  );
}
