/**
 * 列表视图的列（对齐 2.x 的解析列表：序号、标题、备注、时长、发布 / 收藏 / 观看时间，见 2.x
 * `gui/component/parse_list/model.py` 与 `config.py` 的 parse_list_column）。
 *
 * - 显示哪些列、按什么顺序，存在界面偏好里（useUi.treeColumns；P5 写进 ui.json）；标题列不能隐藏；
 * - 表头可以拖动调整顺序，点表头排序（升序 → 降序 → 恢复原顺序）；
 * - "列"按钮和"设置 → 解析"里是同一个编辑器：勾选显示，拖动排序，可以恢复默认。
 * 卡片视图不受影响（有意让两种视图拉开差距：卡片看封面，列表看信息）。
 */
import { Button, Checkbox, Popover, PopoverSurface, PopoverTrigger, Text, Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { ArrowSortDown16Regular, ArrowSortUp16Regular, ColumnTriple20Regular, ReOrderDotsVertical16Regular, ArrowReset20Regular } from "@fluentui/react-icons";
import { DndContext, KeyboardCode, KeyboardSensor, PointerSensor, closestCenter, useSensor, useSensors, type DragEndEvent } from "@dnd-kit/core";
import { SortableContext, arrayMove, horizontalListSortingStrategy, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { DEFAULT_TREE_COLUMNS, useUi, type SortState, type TreeColumnKey, type TreeColumnPref } from "../../store";
import type { ParseItem } from "../../model/parse";
import { zhDndA11y } from "../../components/dndA11y";
import { PAGE_PAD } from "../../components/PageTitle";
import { currentLang } from "../../i18n";
import { tr } from "../../i18n";

export interface ColumnDef {
  key: TreeColumnKey;
  label: string;
  /** CSS grid 轨道宽度 */
  width: string;
  align?: "left" | "right";
  /** 排序用的取值；没有就不能按它排序 */
  sortValue?: (it: ParseItem) => number | string;
}

/** 多P稿件的时长是各分P之和（显示与排序都用它） */
export const durationOf = (i: ParseItem) => (i.parts ? i.parts.reduce((n, p) => n + p.duration, 0) : i.duration);

// 各列按内容取最小够用的宽度，多出的空间都给标题；默认的列（再加上 UP 主）在 860px 宽的窗口里放得下
export const COLUMNS: Record<TreeColumnKey, ColumnDef> = {
  order: { key: "order", label: tr`序号`, width: "48px", align: "right", sortValue: (i) => i.order },
  title: { key: "title", label: tr`标题`, width: "minmax(140px, 1fr)", sortValue: (i) => i.title },
  flags: { key: "flags", label: tr`备注`, width: "96px" },
  lib: { key: "lib", label: tr`下载状态`, width: "88px" },
  duration: { key: "duration", label: tr`时长`, width: "64px", align: "right", sortValue: durationOf },
  time: { key: "time", label: tr`时间`, width: "112px", align: "right", sortValue: (i) => i.time ?? 0 },
  up: { key: "up", label: tr`UP 主`, width: "minmax(64px, 120px)", sortValue: (i) => i.up ?? "" },
};

/** 列与列的间距（表头与各行一致） */
export const COLUMN_GAP = "10px";

/** 行的网格模板：最前面是勾选框（不算列） */
export function gridTemplate(cols: TreeColumnKey[]): string {
  return ["32px", ...cols.map((k) => COLUMNS[k].width)].join(" ");
}

const useStyles = makeStyles({
  header: {
    display: "grid",
    alignItems: "center",
    columnGap: COLUMN_GAP,
    height: "34px",
    // 左右与下面的行对齐
    padding: "0 10px",
    margin: `0 ${PAGE_PAD.x}px`,
    borderBottom: "1px solid var(--b23-stroke)",
    fontSize: tokens.fontSizeBase200,
    color: tokens.colorNeutralForeground3,
    userSelect: "none",
    flexShrink: 0,
  },
  hcell: {
    display: "flex",
    alignItems: "center",
    gap: "4px",
    height: "26px",
    padding: "0 6px",
    margin: "0 -6px",
    borderRadius: "var(--b23-r-s)",
    cursor: "grab",
    whiteSpace: "nowrap",
    overflow: "hidden",
    touchAction: "none",
    ":hover": { background: tokens.colorSubtleBackgroundHover, color: tokens.colorNeutralForeground1 },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "-2px" },
  },
  hcellOn: { color: tokens.colorNeutralForeground1, fontWeight: tokens.fontWeightSemibold },
  editor: { width: "260px", display: "grid", gap: "6px" },
  editRow: {
    display: "flex",
    alignItems: "center",
    gap: "4px",
    padding: "2px 4px",
    borderRadius: "var(--b23-r-m)",
    // 拖动时叠在别的行上面，平时与悬停都要用不透明的底色
    background: tokens.colorNeutralBackground1,
    ":hover": { background: tokens.colorNeutralBackground1Hover },
  },
  handle: { display: "grid", placeItems: "center", width: "20px", color: tokens.colorNeutralForeground3, cursor: "grab", touchAction: "none" },
});

const zhA11y = zhDndA11y(tr`这一列`, (id) => tr`“${COLUMNS[id as TreeColumnKey]?.label ?? String(id)}”列`);

// ---------------- 表头 ----------------

function HeaderCell({ col, label, inset, sort, onSort }: { col: ColumnDef; label: string; inset?: number; sort: SortState; onSort: (k: TreeColumnKey) => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: col.key });
  const on = sort?.key === col.key;
  return (
    <div
      ref={setNodeRef}
      className={mergeClasses(s.hcell, on && s.hcellOn)}
      style={{
        transform: CSS.Translate.toString(transform),
        transition,
        zIndex: isDragging ? 2 : undefined,
        background: isDragging ? "var(--b23-card)" : undefined,
        boxShadow: isDragging ? tokens.shadow16 : undefined,
        justifyContent: col.align === "right" ? "flex-end" : "flex-start",
        paddingLeft: inset ? inset + 6 : undefined,
      }}
      {...attributes}
      aria-roledescription={tr`可拖动的列`}
      {...listeners}
      onClick={() => col.sortValue && onSort(col.key)}
      onKeyDown={(e) => {
        listeners?.onKeyDown?.(e);
        // 回车 = 排序；拿起列之后的回车是放下，不排序
        if (e.key === "Enter" && !isDragging && col.sortValue) onSort(col.key);
      }}
      title={col.sortValue ? tr`点击排序，拖动调整列的顺序` : tr`拖动调整列的顺序`}
    >
      {label}
      {on && (sort!.dir === "asc" ? <ArrowSortUp16Regular /> : <ArrowSortDown16Regular />)}
    </div>
  );
}

/** 键盘：空格拿起、放下，回车留给排序（拿起之后回车也能放下） */
const HEADER_KEYS = { start: [KeyboardCode.Space], cancel: [KeyboardCode.Esc], end: [KeyboardCode.Space, KeyboardCode.Enter] };

interface TreeHeaderProps {
  timeLabel: string;
  /** "标题"两字的左缩进：与各行的标题文字对齐（它前面有缩略图，可能还有展开箭头） */
  titleInset: number;
  sort: SortState;
  onSort: (k: TreeColumnKey) => void;
}

export function TreeHeader({ timeLabel, titleInset, sort, onSort }: TreeHeaderProps) {
  const s = useStyles();
  const prefs = useUi((x) => x.treeColumns);
  const setPrefs = useUi((x) => x.setTreeColumns);
  const visible = prefs.filter((p) => p.show).map((p) => p.key);
  // 按下后移动 6px 才算拖动，单击仍是排序
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates, keyboardCodes: HEADER_KEYS }));
  const onDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const from = prefs.findIndex((p) => p.key === e.active.id);
    const to = prefs.findIndex((p) => p.key === e.over!.id);
    setPrefs(arrayMove(prefs, from, to));
  };
  return (
    <div className={s.header} style={{ gridTemplateColumns: gridTemplate(visible) }} role="row" aria-label={tr`列表的列`}>
      <ColumnButton />
      <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd} accessibility={zhA11y}>
        <SortableContext items={visible} strategy={horizontalListSortingStrategy}>
          {visible.map((k) => (
            <HeaderCell
              key={k}
              col={COLUMNS[k]}
              label={k === "time" ? timeLabel : COLUMNS[k].label}
              inset={k === "title" ? titleInset : undefined}
              sort={sort}
              onSort={onSort}
            />
          ))}
        </SortableContext>
      </DndContext>
    </div>
  );
}

// ---------------- 列编辑器（"列"按钮 / 设置 → 解析） ----------------

function EditRow({ pref, onToggle }: { pref: TreeColumnPref; onToggle: () => void }) {
  const s = useStyles();
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: pref.key });
  const fixed = pref.key === "title";
  return (
    <div
      ref={setNodeRef}
      className={s.editRow}
      style={{ transform: CSS.Translate.toString(transform), transition, zIndex: isDragging ? 2 : undefined, boxShadow: isDragging ? tokens.shadow16 : undefined }}
    >
      <span className={s.handle} {...attributes} aria-roledescription={tr`拖动手柄`} {...listeners} aria-label={tr`拖动调整“${COLUMNS[pref.key].label}”的位置`}>
        <ReOrderDotsVertical16Regular />
      </span>
      <Checkbox checked={pref.show} disabled={fixed} onChange={onToggle} label={COLUMNS[pref.key].label + (pref.key === "time" ? tr`（发布 / 收藏 / 观看）` : "")} />
      {fixed && (
        <Text size={200} style={{ color: tokens.colorNeutralForeground3, marginLeft: "auto", paddingRight: 6 }}>
          {tr`始终显示`}
        </Text>
      )}
    </div>
  );
}

export function ColumnEditor() {
  const s = useStyles();
  const prefs = useUi((x) => x.treeColumns);
  const setPrefs = useUi((x) => x.setTreeColumns);
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 4 } }), useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }));
  const onDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const from = prefs.findIndex((p) => p.key === e.active.id);
    const to = prefs.findIndex((p) => p.key === e.over!.id);
    setPrefs(arrayMove(prefs, from, to));
  };
  return (
    <div className={s.editor}>
      <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
        {tr`勾选要显示的列，拖动调整顺序`}
      </Text>
      <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd} accessibility={zhA11y}>
        <SortableContext items={prefs.map((p) => p.key)} strategy={verticalListSortingStrategy}>
          {prefs.map((p) => (
            <EditRow key={p.key} pref={p} onToggle={() => setPrefs(prefs.map((x) => (x.key === p.key ? { ...x, show: !x.show } : x)))} />
          ))}
        </SortableContext>
      </DndContext>
      <Button size="small" appearance="subtle" icon={<ArrowReset20Regular />} style={{ justifySelf: "start" }} onClick={() => setPrefs(DEFAULT_TREE_COLUMNS)}>
        {tr`恢复默认`}
      </Button>
    </div>
  );
}

/** 表头最左侧的"列"按钮（占勾选框那一格） */
function ColumnButton() {
  return (
    <Popover withArrow positioning="below-start">
      <PopoverTrigger disableButtonEnhancement>
        <Tooltip content={tr`显示哪些列、列的顺序`} relationship="label">
          <Button size="small" appearance="subtle" icon={<ColumnTriple20Regular />} style={{ minWidth: 0, padding: 0, width: 26, height: 26, justifySelf: "center" }} />
        </Tooltip>
      </PopoverTrigger>
      <PopoverSurface>
        <ColumnEditor />
      </PopoverSurface>
    </Popover>
  );
}

// ---------------- 工具 ----------------

/** 按列排序：只排同一分组内的条目（分P 跟着所属的稿件走），不打乱分组 */
export function sortItems(items: ParseItem[], sort: SortState): ParseItem[] {
  if (!sort) return items;
  const get = COLUMNS[sort.key].sortValue;
  if (!get) return items;
  const out = [...items].sort((a, b) => {
    const x = get(a);
    const y = get(b);
    const d = typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), currentLang());
    return sort.dir === "asc" ? d : -d;
  });
  return out;
}
