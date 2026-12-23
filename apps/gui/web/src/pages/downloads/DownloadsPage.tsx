/**
 * 下载列表：core 任务队列的虚拟列表，按状态分段（分段标题吸顶），顶部是当前速度、状态页签与工具条。
 * 任务与进度来自 `useDownloads`（`task.list` + 节流的 `task.*` 事件，ADR-006）；进度条用 CSS 过渡平滑推进。
 * 操作（暂停、继续、重试、删除、回答查重问题）都交给 core，结果以事件回来。
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Badge,
  Button,
  Checkbox,
  CounterBadge,
  Link,
  Menu,
  MenuItem,
  MenuItemCheckbox,
  MenuItemRadio,
  MenuGroup,
  MenuGroupHeader,
  MenuDivider,
  MenuList,
  MenuPopover,
  MenuTrigger,
  ProgressBar,
  SearchBox,
  Tab,
  TabList,
  Text,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import {
  ArrowClockwise20Regular,
  Delete20Regular,
  FolderOpen20Regular,
  MoreHorizontal20Regular,
  Pause20Regular,
  Play20Regular,
  Search24Regular,
  Filter20Regular,
  ArrowSortDown20Regular,
  ArrowSortUp20Regular,
  Dismiss12Regular,
  Dismiss20Regular,
  ArrowDownload24Regular,
  ArrowDownload16Regular,
  CheckmarkCircle20Filled,
  CheckmarkCircle24Regular,
  ErrorCircle20Filled,
  Info20Regular,
} from "@fluentui/react-icons";
import { useDefaultOutputDir, useDownloads, useParse, useUi, type DownloadSort } from "../../store";
import { openUrl as openInBrowser } from "@tauri-apps/plugin-opener";
import { library, system } from "../../core/api";
import { useNotify } from "../../components/notify";
import { ConflictDialog } from "./ConflictDialog";
import { errorText } from "../../core/errors";
import { dedupLabelOf } from "../../model/dedup";
import { PAGE_PAD, PageTitle } from "../../components/PageTitle";
import { ACTIVE_STATUSES, ATTENTION_STATUSES, DONE_STATUSES, type Task } from "../../model/task";
import type { TaskRejection } from "../../core/types.gen";
import { fmtBytes, fmtDuration, fmtTime, fmtWhen } from "../../util/format";
import { Cover, CoverPill } from "../../components/Cover";
import { EmptyHint } from "../../components/EmptyHint";
import { VirtualRows } from "../../components/VirtualRows";
import { useEffective, useSidebarLayout } from "../../theme/context";
import { triState } from "../parse/rows";
import { currentLang } from "../../i18n";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%", containerType: "inline-size" },
  // 顶部对齐：标题与其他页面的标题在同一高度，右侧的速度信息不会把标题挤下去
  head: { padding: `${PAGE_PAD.top}px ${PAGE_PAD.x}px 8px`, display: "flex", alignItems: "flex-start", gap: "16px", flexWrap: "wrap" },
  // 当前速度：只显示一个速度值（不画曲线、不做卡片），悬停看下载中的任务数与预计完成时间
  speedInline: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    fontSize: tokens.fontSizeBase300,
    color: tokens.colorNeutralForeground2,
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
  },
  speedHead: { marginLeft: "auto", alignSelf: "center" },
  // 速度与批量操作同在工具条上、宽度又不够时，先让出速度，避免勾选后工具条换行、列表跳动
  speedYield: { "@container (max-width: 880px)": { display: "none" } },
  chips: { display: "flex", alignItems: "center", gap: "6px", padding: `6px ${PAGE_PAD.x}px`, borderBottom: "1px solid var(--b23-stroke)", flexWrap: "wrap" },
  bar: { display: "flex", alignItems: "center", gap: "8px", padding: `6px ${PAGE_PAD.x}px 8px`, borderBottom: "1px solid var(--b23-stroke)", flexWrap: "wrap" },
  // 侧栏贯通布局没有页头，工具条就是第一行
  barTop: { paddingTop: "12px" },
  // 抵消页签自己的内边距，文字与页面标题对齐
  tabs: { marginLeft: "-8px" },
  tools: { display: "flex", alignItems: "center", gap: "2px", flexShrink: 0 },
  picked: { marginRight: "6px", whiteSpace: "nowrap", fontVariantNumeric: "tabular-nums" },
  filterOn: {
    backgroundColor: "var(--b23-brand-soft)",
    color: "var(--b23-brand-fg)",
    ":hover": { backgroundColor: "var(--b23-brand-soft)", color: "var(--b23-brand-fg)" },
  },
  search: { width: "clamp(120px, 16vw, 200px)" },
  list: { flex: 1, minHeight: 0 },
  // 左内边距 = 卡片的描边 + 内边距，复选框与卡片里的对齐
  section: { height: "100%", display: "flex", alignItems: "center", paddingLeft: "13px", background: "var(--b23-canvas)" },
  sectionLabel: { fontWeight: tokens.fontWeightSemibold },
  // 任务卡片（信息对齐 2.x）：封面（左上类型、右下时长）| 标题、UP 主、媒体信息标签 | 进度条与状态行 | 操作
  row: {
    height: "calc(100% - 8px)",
    display: "grid",
    // 进度列至少放得下"视频流 · 已下载 / 总大小 · 速度 · 剩余时间"
    gridTemplateColumns: "28px auto minmax(0, 1fr) clamp(272px, 30vw, 340px) 64px",
    alignItems: "center",
    columnGap: "14px",
    "@container (max-width: 840px)": { columnGap: "10px" },
    padding: "0 12px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid transparent",
    boxShadow: "var(--b23-shadow)",
    ":hover": { background: "var(--b23-card-hover)" },
    ":hover .b23-actions": { opacity: 1 },
    ":focus-within .b23-actions": { opacity: 1 },
  },
  rowSel: { border: "1px solid var(--b23-brand)", background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  thumb: {
    position: "relative",
    width: "136px",
    height: "76px",
    borderRadius: "var(--b23-r-m)",
    overflow: "hidden",
    "@container (max-width: 840px)": { width: "120px", height: "68px" },
  },
  // 列宽写死为 minmax(0, 1fr)：默认的 auto 会被 UP 主那一行撑开，名字截不断，压到进度列上
  mid: { minWidth: 0, display: "grid", gridTemplateColumns: "minmax(0, 1fr)", gap: "4px", alignContent: "center" },
  title: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  taskTitle: { fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  // UP 主名放不下时截断，时间保持完整
  sub: { display: "flex", fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums" },
  when: { flexShrink: 0, whiteSpace: "pre" },
  up: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "pre" },
  // 只显示一行：放不下的标签整个换到第二行并被裁掉，不会压扁或只露出半个；完整内容见悬停提示
  tags: { display: "flex", gap: "4px", flexWrap: "wrap", height: "16px", overflow: "hidden", marginTop: "2px" },
  tag: { flexShrink: 0, whiteSpace: "nowrap" },
  prog: { display: "grid", gap: "6px", minWidth: 0 },
  progTop: { display: "grid", gridTemplateColumns: "minmax(0,1fr) 40px", alignItems: "center", gap: "8px" },
  pct: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground2, textAlign: "right", fontVariantNumeric: "tabular-nums" },
  statusLine: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  // 失败、跳过、完成：图标 + 一行文字
  result: { display: "flex", alignItems: "center", gap: "6px", minWidth: 0, fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums", "& > svg": { flexShrink: 0 } },
  failed: { color: tokens.colorStatusDangerForeground1 },
  link: { fontSize: "inherit", whiteSpace: "nowrap" },
  actions: { display: "flex", justifyContent: "flex-end", gap: "2px", opacity: 0.55, transitionProperty: "opacity", transitionDuration: tokens.durationFast },
  // 失败的任务要有人处理，"重试"始终清楚可见
  actionsOn: { opacity: 1 },
});

type Filter = "all" | "active" | "failed" | "done";
const SECTIONS: { key: string; title: string; match: (t: Task) => boolean }[] = [
  { key: "active", title: tr`进行中`, match: (t) => ACTIVE_STATUSES.includes(t.status) || !!t.autoRetry },
  { key: "failed", title: tr`需要处理`, match: (t) => ATTENTION_STATUSES.includes(t.status) && !t.autoRetry },
  { key: "done", title: tr`已结束`, match: (t) => DONE_STATUSES.includes(t.status) },
];

/** 常见的内容类型固定列出（core 的 `content_kind`），其他的有任务时才出现 */
const TASK_KINDS = [tr`视频`, tr`番剧`, tr`课程`, tr`音频`];

const EMPTY_TEXT: Record<Filter, string> = {
  all: tr`还没有下载任务`,
  active: tr`没有进行中的任务`,
  failed: tr`没有需要处理的任务`,
  done: tr`还没有结束的任务`,
};

type SortKey = DownloadSort["key"];
const SORT_LABEL: Record<SortKey, string> = { created: tr`加入时间`, title: tr`标题`, size: tr`文件大小`, progress: tr`下载进度` };

type Row = { kind: "section"; key: string; title: string; ids: string[] } | { kind: "task"; key: string; t: Task };

/** 可以搜的有：标题、保存路径（含文件名与合集文件夹）、UP 主、页面地址（含 BV 号）与来源键（av 号、cid） */
const hasWords = (t: Task, words: string[]) => {
  if (!words.length) return true;
  const text = `${t.title}\n${t.finalPath ?? ""}\n${t.uploader ?? ""}\n${t.url ?? ""}\n${t.sourceKey}`.toLowerCase();
  return words.every((w) => text.includes(w));
};

/** 剩余时间：一分钟以上只精确到分钟，数字不会随速度波动一直跳，窄窗口里也放得下 */
function fmtEta(sec: number): string {
  if (sec < 59.5) return tr`${Math.max(1, Math.round(sec))} 秒`;
  const min = Math.round(sec / 60);
  if (min < 60) return tr`${min} 分钟`;
  return min % 60 ? tr`${Math.floor(min / 60)} 小时 ${min % 60} 分` : tr`${min / 60} 小时`;
}

const KEEP_STREAMS_HINT = tr`存成两个单独的文件，不重新下载`;

/** 一项操作的结果：core 拒绝的任务（状态不允许等）汇总成一条提示 */
type Act = (ids: string[]) => Promise<TaskRejection[]>;

/**
 * 卡片上的主要操作，随状态变化；正在合并时没有。各种状态用的是同一个按钮，点过之后焦点还在上面。
 */
function TaskAction({ t, run, onResolve, onReveal }: { t: Task; run: (act: Act, ids: string[]) => void; onResolve: () => void; onReveal: (t: Task) => void }) {
  const { pause, resume, retry } = useDownloads.getState();
  if (t.status === "merging") return null;
  const a =
    t.status === "downloading" || t.status === "queued"
      ? { label: tr`暂停`, icon: <Pause20Regular />, go: () => run(pause, [t.id]) }
      : t.status === "paused"
        ? { label: tr`继续`, icon: <Play20Regular />, go: () => run(resume, [t.id]) }
        : t.status === "failed" || t.status === "cancelled"
          ? { label: tr`重试`, icon: <ArrowClockwise20Regular />, go: () => run(retry, [t.id]) }
          : t.status === "awaiting"
            ? { label: tr`处理`, icon: <Info20Regular />, go: onResolve }
            : t.status === "completed"
              ? { label: tr`打开所在文件夹`, icon: <FolderOpen20Regular />, go: () => onReveal(t) }
              : null;
  if (!a) return null;
  return (
    <Tooltip content={a.label} relationship="label">
      <Button size="small" appearance="subtle" icon={a.icon} onClick={a.go} />
    </Tooltip>
  );
}

/** 工具条上只有图标的按钮，名称在悬停提示里；不可用时仍能聚焦、看到名称 */
function ToolButton({ label, icon, disabled, onClick }: { label: string; icon: React.ReactElement; disabled?: boolean; onClick?: () => void }) {
  return (
    <Tooltip content={label} relationship="label">
      <Button size="small" appearance="subtle" icon={icon} disabledFocusable={disabled} onClick={onClick} />
    </Tooltip>
  );
}

/** 媒体信息标签（2.x 的 getTagList + getAdditionalTagList）：画质、编码、音质、格式，以及附加内容 */
function TaskTags({ t }: { t: Task }) {
  const s = useStyles();
  const [vq, codec] = t.quality.split(" · ");
  const tags = [t.kind, vq, codec, t.audio, t.container].filter(Boolean) as string[];
  return (
    <div className={s.tags} title={tags.join(" · ")}>
      {tags.map((m) => (
        <Badge key={m} className={s.tag} appearance="outline" color="informative" size="small" shape="rounded">
          {m}
        </Badge>
      ))}
    </div>
  );
}

/** 自动重试的倒计时，每秒更新一次 */
function RetryCountdown({ at, attempt }: { at: number; attempt: number }) {
  const s = useStyles();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, []);
  const left = Math.max(0, Math.ceil((at - now) / 1000));
  return <span className={s.statusLine}>{left ? tr`${left} 秒后自动重试（第 ${attempt} 次）` : tr`正在重试`}</span>;
}

/**
 * 右侧状态区（2.x 的 getStatusText）：进行中的任务是"进度条 + 百分比"，下面一行是
 * "阶段 · 已下载 / 总大小 · 速度 · 剩余时间"，状态词总在最前；完成后是"大小 · 完成时间"；失败显示原因。
 */
function StatusCell({ t, run, onResolve }: { t: Task; run: (act: Act, ids: string[]) => void; onResolve: () => void }) {
  const s = useStyles();
  const setPage = useUi((x) => x.setPage);
  const reduce = useEffective().reduceMotion;
  if (t.status === "downloading" || t.status === "paused" || t.status === "queued" || t.status === "merging") {
    const pct = Math.round(t.progress * 100);
    const done = t.size ? `${fmtBytes(t.done)} / ${fmtBytes(t.size)}` : fmtBytes(t.done);
    const line = (
      t.status === "downloading"
        ? [tr`正在下载`, done, `${fmtBytes(t.speed)}/s`, t.speed && t.size ? tr`剩余 ${fmtEta((t.size - t.done) / t.speed)}` : ""]
        : t.status === "merging"
          ? [t.stage ?? tr`正在处理`, t.size ? fmtBytes(t.size) : ""]
          : t.status === "paused"
            ? [tr`已暂停`, done]
            : [t.stage ?? (t.interrupted ? tr`上次运行被中断，排队等待继续` : tr`排队中`), t.size ? fmtBytes(t.size) : ""]
    )
      .filter(Boolean)
      .join(" · ");
    // 取流中、合并中没有进度可报：来回滑动的进度条；减少动态效果时改成静止的满条（Fluent 只看系统偏好）
    const indeterminate = t.status === "merging" || t.state === "resolving";
    return (
      <div className={s.prog}>
        <div className={s.progTop}>
          <ProgressBar
            value={indeterminate ? (reduce ? 1 : undefined) : t.progress}
            thickness="large"
            color={t.status === "paused" ? "warning" : "brand"}
            shape="rounded"
            aria-label={tr`${t.title} 的下载进度`}
          />
          <span className={s.pct}>{indeterminate ? "" : `${pct}%`}</span>
        </div>
        <span className={s.statusLine} title={line}>
          {line}
        </span>
      </div>
    );
  }
  if (t.status === "failed") {
    const kept = t.done ? tr`已下载 ${fmtBytes(t.done)}${t.size ? ` / ${fmtBytes(t.size)}` : ""} · 重试时从这里继续` : "";
    return (
      <span className={s.prog}>
        <span className={mergeClasses(s.result, s.failed)}>
          <ErrorCircle20Filled />
          <span className={s.title} title={t.error}>
            {t.error ?? tr`下载失败`}
          </span>
        </span>
        {t.canKeepStreams ? (
          <Link as="button" inline className={mergeClasses(s.link, s.statusLine)} title={KEEP_STREAMS_HINT} onClick={() => run(useDownloads.getState().keepStreams, [t.id])}>
            {tr`不合并，保留视频和音频`}
          </Link>
        ) : t.autoRetry ? (
          <RetryCountdown {...t.autoRetry} />
        ) : (
          kept && (
            <span className={s.statusLine} title={kept}>
              {kept}
            </span>
          )
        )}
      </span>
    );
  }
  if (t.status === "awaiting") {
    const label = dedupLabelOf(t.question?.case);
    return (
      <span className={s.result}>
        <Info20Regular color={tokens.colorStatusWarningForeground1} />
        <span className={s.title}>{label ? tr`${label}，等待你的决定` : tr`等待你的决定`}</span>
        <Link as="button" inline className={s.link} onClick={onResolve}>
          {tr`处理`}
        </Link>
      </span>
    );
  }
  if (t.status === "cancelled")
    return (
      <span className={s.result}>
        <Info20Regular />
        <span className={s.title}>{tr`已取消`}</span>
      </span>
    );
  if (t.status === "skipped")
    return (
      <span className={s.result}>
        <Info20Regular />
        <span className={s.title}>{t.skipReason ?? tr`已跳过`}</span>
        <Link as="button" inline className={s.link} onClick={() => setPage("library")}>
          {tr`在媒体库中查看`}
        </Link>
      </span>
    );
  const doneAt = t.completedAt ?? t.createdAt;
  return (
    <span className={s.result}>
      {t.warning ? <Info20Regular color={tokens.colorStatusWarningForeground1} /> : <CheckmarkCircle20Filled color={tokens.colorPaletteGreenForeground1} />}
      <span className={s.title} title={t.warning ?? tr`完成于 ${fmtTime(doneAt)}`}>
        {tr`${t.size ? `${fmtBytes(t.size)} · ` : ""}${fmtWhen(doneAt)} 完成${t.warning ? tr`（有警告）` : ""}`}</span>
    </span>
  );
}

export function DownloadsPage() {
  const s = useStyles();
  const tasks = useDownloads((x) => x.tasks);
  const loadError = useDownloads((x) => x.loadError);
  const { pause, resume, retry, remove, resolveConflicts } = useDownloads.getState();
  const setPage = useUi((x) => x.setPage);
  const defaultDir = useDefaultOutputDir();
  const notify = useNotify();
  /** 打开着的查重对话框要处理的任务 */
  const [conflicts, setConflicts] = useState<Task[] | null>(null);
  /** 执行一项操作；core 拒绝的任务（状态已经变了等）汇总成一条提示 */
  const run = useCallback(
    (act: Act, ids: string[]) => {
      if (!ids.length) return;
      void act(ids)
        .then((rej) => {
          if (rej.length) notify.error(new Error(tr`${rej.length} 个任务没有执行：${errorText(rej[0].error)}`));
        })
        .catch((e: unknown) => notify.error(e, tr`操作失败`));
    },
    [notify],
  );
  /** 打开完成任务所在的文件夹：按来源键在媒体库中找到条目，由 core 定位文件 */
  const reveal = useCallback(
    (t: Task) => {
      void library
        .item(t.sourceKey)
        .then((it) => library.reveal({ target: "item", item_id: it.item_id }))
        .catch((e: unknown) => notify.error(e, tr`无法打开所在文件夹`));
    },
    [notify],
  );
  const awaiting = useMemo(() => tasks.filter((t) => t.status === "awaiting"), [tasks]);
  const sidebar = useSidebarLayout();
  const [filter, setFilter] = useState<Filter>("all");
  const [q, setQ] = useState("");
  // 2.x 的筛选与排序（top_widget.py）：类型、画质；加入时间 / 标题 / 文件大小 / 进度，升序或降序
  const [kinds, setKinds] = useState<string[]>([]);
  const [quals, setQuals] = useState<string[]>([]);
  const { key: sortKey, dir: sortDir } = useUi((x) => x.downloadSort);
  const setSort = useUi((x) => x.setDownloadSort);
  const filterCount = kinds.length + quals.length;
  // 常见的几种固定列出，其他来源（UP 主投稿、稍后再看等）有任务时才出现
  const taskKinds = useMemo(() => [...new Set<string>([...TASK_KINDS, ...tasks.map((t) => t.kind)])], [tasks]);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const tabs = useRef<HTMLDivElement>(null);
  const searchBox = useRef<HTMLInputElement>(null);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  // 全局搜索选中某个任务：切到"全部"并按标题筛选，原有的筛选条件会挡住它，一并清掉
  useEffect(() => {
    if (searchFocus?.kind !== "task") return;
    setFilter("all");
    setQ(useDownloads.getState().tasks.find((t) => t.id === searchFocus.id)?.title ?? "");
    setKinds([]);
    setQuals([]);
    setSearchFocus(null);
  }, [searchFocus, setSearchFocus]);

  const counts = useMemo(() => {
    const c = { active: 0, failed: 0, done: 0, downloading: 0, queued: 0, paused: 0, speed: 0, remaining: 0 };
    for (const t of tasks) {
      if (SECTIONS[0].match(t)) c.active++;
      if (SECTIONS[1].match(t)) c.failed++;
      if (SECTIONS[2].match(t)) c.done++;
      if (t.status === "queued") c.queued++;
      if (t.status === "paused" || t.status === "failed") c.paused++;
      if (t.status === "downloading") {
        c.downloading++;
        c.speed += t.speed;
        c.remaining += (1 - t.progress) * t.size;
      }
    }
    return c;
  }, [tasks]);

  const rows = useMemo(() => {
    const out: Row[] = [];
    // 空格分开的几个词要同时命中，和 2.x 一样
    const words = q.toLowerCase().split(/\s+/).filter(Boolean);
    for (const sec of SECTIONS) {
      if (filter !== "all" && filter !== sec.key) continue;
      const items = tasks
        .filter(
          (t) =>
            sec.match(t) &&
            hasWords(t, words) &&
            (!kinds.length || kinds.includes(t.kind)) &&
            (!quals.length || quals.some((qq) => t.quality.startsWith(qq))),
        )
        .sort((a, b) => {
          const d =
            sortKey === "title"
              ? a.title.localeCompare(b.title, currentLang())
              : sortKey === "size"
                ? a.size - b.size
                : sortKey === "progress"
                  ? a.progress - b.progress
                  : a.createdAt - b.createdAt;
          return sortDir === "asc" ? d : -d;
        });
      if (!items.length) continue;
      // 只看一类时页签已经写明是哪一类，这一行只用来全选
      out.push({ kind: "section", key: `sec-${sec.key}`, title: filter === "all" ? sec.title : tr`全选`, ids: items.map((t) => t.id) });
      items.forEach((t) => out.push({ kind: "task", key: t.id, t }));
    }
    return out;
  }, [tasks, filter, q, kinds, quals, sortKey, sortDir]);

  const etaSec = counts.speed ? counts.remaining / counts.speed : 0;
  const eta = etaSec < 60 ? tr`不到 1 分钟` : etaSec < 3600 ? tr`约 ${Math.round(etaSec / 60)} 分钟` : tr`约 ${(etaSec / 3600).toFixed(1)} 小时`;

  // 批量操作只针对当前列表里看得到的任务；被页签、搜索或筛选藏起来的勾选保留着，但不计数、不参与操作
  const picked = useMemo(() => rows.flatMap((r) => (r.kind === "task" && sel.has(r.t.id) ? [r.t] : [])), [rows, sel]);
  const resumable = picked.filter((t) => t.status === "paused").map((t) => t.id);
  const retryable = picked.filter((t) => t.status === "failed" || t.status === "cancelled").map((t) => t.id);
  const pausable = picked.filter((t) => t.status === "downloading" || t.status === "queued").map((t) => t.id);

  const mark = (ids: string[], on: boolean) =>
    setSel((x) => {
      const n = new Set(x);
      ids.forEach((id) => (on ? n.add(id) : n.delete(id)));
      return n;
    });
  const reparse = (url: string) => {
    setPage("parse");
    void useParse
      .getState()
      .openUrl(url, "target_only")
      .catch((e: unknown) => notify.error(e, tr`解析失败`));
  };
  const removeTasks = (ids: string[]) => {
    run(remove, ids);
    mark(ids, false);
  };
  const startAll = () => run(() => useDownloads.getState().startAll(), ["*"]);
  const pauseAll = () => run(() => useDownloads.getState().pauseAll(), ["*"]);
  // 批量操作做完后所选任务可能都离开了这一类，工具条换回针对全部任务的按钮，焦点放到当前页签上
  const batch = (act: () => void) => () => {
    act();
    setTimeout(() => {
      if (document.activeElement === document.body) tabs.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
    }, 0);
  };
  const clearFilters = () => {
    setKinds([]);
    setQuals([]);
  };
  const estimate = useCallback((r: Row) => (r.kind === "section" ? 40 : 100), []);
  const isSticky = useCallback((r: Row) => r.kind === "section", []);

  const speedText = counts.downloading ? `${fmtBytes(counts.speed)}/s` : tr`空闲`;
  const speed = (
    <Tooltip
      content={counts.downloading ? tr`${counts.downloading} 个任务正在下载 · ${eta}完成` : counts.active ? tr`${counts.active} 个任务排队或暂停` : EMPTY_TEXT.active}
      relationship="description"
    >
      <span className={mergeClasses(s.speedInline, !sidebar && s.speedHead, sidebar && picked.length > 0 && s.speedYield)} role="img" aria-label={tr`当前下载速度 ${speedText}`}>
        <ArrowDownload16Regular />
        {speedText}
      </span>
    </Tooltip>
  );

  return (
    <div className={s.root}>
      {!sidebar && (
        <div className={s.head}>
          <PageTitle>{tr`下载`}</PageTitle>
          {speed}
        </div>
      )}
      <div className={mergeClasses(s.bar, sidebar && s.barTop)}>
        <TabList ref={tabs} size="small" className={s.tabs} selectedValue={filter} onTabSelect={(_, d) => setFilter(d.value as Filter)}>
          <Tab value="all">{tr`全部 ${tasks.length}`}</Tab>
          <Tab value="active">{tr`进行中 ${counts.active}`}</Tab>
          <Tab value="failed">
            {tr`需要处理 `}{counts.failed > 0 && <CounterBadge count={counts.failed} color="danger" size="small" style={{ marginLeft: 2, color: tokens.colorNeutralForegroundStaticInverted }} />}
          </Tab>
          <Tab value="done">{tr`已完成 ${counts.done}`}</Tab>
        </TabList>
        <div style={{ flex: 1 }} />
        {sidebar && speed}
        {/* 两组按钮的 key 不同：切换时不会把"开始所选"原地变成"全部暂停"，连按两下回车也不会误暂停 */}
        {picked.length > 0 ? (
          <div key="picked" className={s.tools}>
            <Text size={200} className={s.picked}>
              {tr`已选 ${picked.length} 项`}
            </Text>
            <ToolButton
              label={tr`开始所选`}
              icon={<Play20Regular />}
              disabled={!resumable.length && !retryable.length}
              onClick={batch(() => {
                run(resume, resumable);
                run(retry, retryable);
              })}
            />
            <ToolButton label={tr`暂停所选`} icon={<Pause20Regular />} disabled={!pausable.length} onClick={batch(() => run(pause, pausable))} />
            <ToolButton label={tr`删除任务（不删除已下载的文件）`} icon={<Delete20Regular />} onClick={batch(() => removeTasks(picked.map((t) => t.id)))} />
            <ToolButton label={tr`取消选择`} icon={<Dismiss20Regular />} onClick={batch(() => setSel(new Set()))} />
          </div>
        ) : (
          <div key="all" className={s.tools}>
            <ToolButton label={tr`全部开始`} icon={<Play20Regular />} disabled={!counts.paused} onClick={startAll} />
            <ToolButton label={tr`全部暂停`} icon={<Pause20Regular />} disabled={!counts.downloading && !counts.queued} onClick={pauseAll} />
            <ToolButton
              label={tr`打开下载文件夹`}
              icon={<FolderOpen20Regular />}
              disabled={!defaultDir}
              onClick={() => void system.openFolder("downloads").catch((e: unknown) => notify.error(e, tr`无法打开下载文件夹`))}
            />
          </div>
        )}
        <div className={s.tools}>
          <Menu
            checkedValues={{ kind: kinds, quality: quals }}
            onCheckedValueChange={(_, d) => (d.name === "kind" ? setKinds(d.checkedItems) : setQuals(d.checkedItems))}
          >
            <MenuTrigger disableButtonEnhancement>
              <Tooltip content={filterCount ? tr`筛选：${[...kinds, ...quals].join(tr`、`)}` : tr`筛选`} relationship="label">
                <Button size="small" appearance="subtle" className={filterCount ? s.filterOn : undefined} icon={<Filter20Regular />} />
              </Tooltip>
            </MenuTrigger>
            <MenuPopover>
              <MenuList>
                <MenuGroup>
                  <MenuGroupHeader>{tr`内容类型`}</MenuGroupHeader>
                  {taskKinds.map((k) => (
                    <MenuItemCheckbox key={k} name="kind" value={k}>
                      {k}
                    </MenuItemCheckbox>
                  ))}
                </MenuGroup>
                <MenuDivider />
                <MenuGroup>
                  <MenuGroupHeader>{tr`画质`}</MenuGroupHeader>
                  {["8K", "4K", "1080P", "720P", "480P"].map((k) => (
                    <MenuItemCheckbox key={k} name="quality" value={k}>
                      {k}
                    </MenuItemCheckbox>
                  ))}
                </MenuGroup>
              </MenuList>
            </MenuPopover>
          </Menu>
          <Menu
            checkedValues={{ sort: [sortKey], dir: [sortDir] }}
            onCheckedValueChange={(_, d) => setSort(d.name === "sort" ? { key: d.checkedItems[0] as SortKey } : { dir: d.checkedItems[0] as DownloadSort["dir"] })}
          >
            <MenuTrigger disableButtonEnhancement>
              <Tooltip content={tr`排序：${SORT_LABEL[sortKey]}，${sortDir === "asc" ? tr`升序` : tr`降序`}`} relationship="label">
                <Button size="small" appearance="subtle" icon={sortDir === "asc" ? <ArrowSortUp20Regular /> : <ArrowSortDown20Regular />} />
              </Tooltip>
            </MenuTrigger>
            <MenuPopover>
              <MenuList>
                <MenuGroup>
                  <MenuGroupHeader>{tr`排序依据`}</MenuGroupHeader>
                  {(Object.keys(SORT_LABEL) as SortKey[]).map((k) => (
                    <MenuItemRadio key={k} name="sort" value={k}>
                      {SORT_LABEL[k]}
                    </MenuItemRadio>
                  ))}
                </MenuGroup>
                <MenuDivider />
                <MenuItemRadio name="dir" value="desc">
                  {tr`降序`}
                </MenuItemRadio>
                <MenuItemRadio name="dir" value="asc">
                  {tr`升序`}
                </MenuItemRadio>
              </MenuList>
            </MenuPopover>
          </Menu>
        </div>
        <SearchBox
          ref={searchBox}
          size="small"
          className={s.search}
          value={q}
          onChange={(_, d) => setQ(d.value)}
          placeholder={tr`搜索标题、UP 主、文件名、BV 号`}
          aria-label={tr`搜索任务`}
          dismiss={{ "aria-label": tr`清空` }}
        />
      </div>
      {filterCount > 0 && (
        <div className={s.chips}>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
            {tr`筛选：`}
          </Text>
          {[...kinds.map((k) => ({ k, t: "kind" })), ...quals.map((k) => ({ k, t: "quality" }))].map(({ k, t }) => (
            <Button
              key={t + k}
              size="small"
              shape="circular"
              icon={<Dismiss12Regular />}
              iconPosition="after"
              onClick={() => (t === "kind" ? setKinds(kinds.filter((x) => x !== k)) : setQuals(quals.filter((x) => x !== k)))}
            >
              {k}
            </Button>
          ))}
          <Button size="small" appearance="transparent" onClick={clearFilters}>
            {tr`清除筛选`}
          </Button>
        </div>
      )}
      {conflicts && <ConflictDialog tasks={conflicts} onClose={() => setConflicts(null)} onResolve={resolveConflicts} />}
      {awaiting.length > 0 && !conflicts && (
        <div className={s.chips}>
          <Info20Regular color={tokens.colorStatusWarningForeground1} />
          <Text size={200}>{tr`有 ${awaiting.length} 个任务可能已经下载过，等待你的决定`}</Text>
          <Button size="small" appearance="primary" onClick={() => setConflicts(awaiting)}>
            {tr`处理`}
          </Button>
        </div>
      )}
      {loadError ? (
        <div className={s.chips}>
          <ErrorCircle20Filled color={tokens.colorStatusDangerForeground1} />
          <Text size={200}>{tr`读取任务列表失败：${errorText(loadError)}`}</Text>
          <Button size="small" onClick={() => void useDownloads.getState().reload()}>
            {tr`重试`}
          </Button>
        </div>
      ) : null}
      <div className={s.list}>
        {rows.length === 0 ? (
          q.trim() || filterCount ? (
            <EmptyHint
              icon={<Search24Regular />}
              text={tr`没有找到匹配的任务`}
              action={
                <Button
                  onClick={() => {
                    setQ("");
                    clearFilters();
                    // 这个按钮随提示一起消失，焦点放到搜索框上
                    searchBox.current?.focus();
                  }}
                >
                  {tr`清除搜索和筛选`}
                </Button>
              }
            />
          ) : (
            <EmptyHint
              icon={filter === "failed" && tasks.length ? <CheckmarkCircle24Regular /> : <ArrowDownload24Regular />}
              text={tasks.length ? EMPTY_TEXT[filter] : EMPTY_TEXT.all}
              action={
                tasks.length ? undefined : (
                  <Button appearance="primary" onClick={() => setPage("parse")}>
                    {tr`去解析`}
                  </Button>
                )
              }
            />
          )
        ) : (
          <VirtualRows
            rows={rows}
            rowKey={(r) => r.key}
            estimate={estimate}
            isSticky={isSticky}
            measureKey={filter + q}
            scrollKey={`downloads-${filter}`}
            condition={[q.trim(), ...kinds, ...quals, sortKey, sortDir].join("|")}
            render={(r) =>
              r.kind === "section" ? (
                <div className={s.section}>
                  <Checkbox
                    checked={triState(r.ids, sel)}
                    onChange={() => mark(r.ids, triState(r.ids, sel) !== true)}
                    label={{ className: s.sectionLabel, children: r.title }}
                    aria-label={filter === "all" ? tr`全选：${r.title}` : undefined}
                  />
                </div>
              ) : (
                <div
                  className={mergeClasses(s.row, sel.has(r.t.id) && s.rowSel)}
                  onClick={(e) => {
                    // Ctrl + 点击卡片切换勾选；点在按钮、复选框上，或点的是从卡片弹出的菜单时，只做它们自己的事
                    const el = e.target as HTMLElement;
                    if (!(e.ctrlKey || e.metaKey) || !e.currentTarget.contains(el) || el.closest("button, input, a, label")) return;
                    mark([r.t.id], !sel.has(r.t.id));
                  }}
                >
                  <Checkbox checked={sel.has(r.t.id)} onChange={(_, d) => mark([r.t.id], !!d.checked)} aria-label={tr`选择：${r.t.title}`} />
                  <div className={s.thumb}>
                    <Cover url={r.t.cover} size="small" dim={r.t.status === "failed"} />
                    <CoverPill style={{ top: 4, left: 4 }}>{r.t.kind}</CoverPill>
                    {r.t.duration && <CoverPill style={{ bottom: 4, right: 4 }}>{fmtDuration(r.t.duration)}</CoverPill>}
                  </div>
                  <div className={s.mid}>
                    <div className={s.taskTitle} title={r.t.title}>
                      {r.t.title}
                    </div>
                    <div className={s.sub} title={tr`加入于 ${fmtTime(r.t.createdAt)}`}>
                      {r.t.uploader && <span className={s.up}>{r.t.uploader} · </span>}
                      <span className={s.when}>{tr`${fmtWhen(r.t.createdAt)} 加入`}</span>
                    </div>
                    <TaskTags t={r.t} />
                  </div>
                  <StatusCell t={r.t} run={run} onResolve={() => setConflicts(awaiting)} />
                  <div className={mergeClasses("b23-actions", s.actions, r.t.status === "failed" && s.actionsOn)}>
                    <TaskAction t={r.t} run={run} onResolve={() => setConflicts(awaiting)} onReveal={reveal} />
                    <Menu>
                      <MenuTrigger disableButtonEnhancement>
                        <Button size="small" appearance="subtle" icon={<MoreHorizontal20Regular />} aria-label={tr`更多`} />
                      </MenuTrigger>
                      <MenuPopover>
                        <MenuList>
                          {(r.t.status === "downloading" || r.t.status === "queued" || r.t.status === "paused" || r.t.status === "awaiting") && (
                            <MenuItem onClick={() => run(useDownloads.getState().cancel, [r.t.id])}>{tr`取消下载`}</MenuItem>
                          )}
                          {r.t.canKeepStreams && (
                            <MenuItem subText={KEEP_STREAMS_HINT} onClick={() => run(useDownloads.getState().keepStreams, [r.t.id])}>
                              {tr`不合并，保留视频和音频`}
                            </MenuItem>
                          )}
                          {r.t.url && (
                            <>
                              <MenuItem subText={tr`在解析页打开，可以换个设置再下载`} onClick={() => reparse(r.t.url!)}>
                                {tr`重新解析`}
                              </MenuItem>
                              <MenuItem onClick={() => void openInBrowser(r.t.url!).catch((e: unknown) => notify.error(e, tr`没有打开浏览器`))}>
                                {tr`在浏览器中打开`}
                              </MenuItem>
                            </>
                          )}
                          <MenuItem onClick={() => void navigator.clipboard.writeText(r.t.title)}>{tr`复制标题`}</MenuItem>
                          <MenuDivider />
                          <MenuItem subText={tr`不删除已下载的文件`} onClick={() => removeTasks([r.t.id])}>
                            {tr`删除任务`}
                          </MenuItem>
                        </MenuList>
                      </MenuPopover>
                    </Menu>
                  </div>
                </div>
              )
            }
          />
        )}
      </div>
    </div>
  );
}
