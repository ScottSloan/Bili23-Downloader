/**
 * 下载列表：1200 条模拟任务的虚拟列表，按状态分段（分段标题吸顶），顶部是总览与筛选。
 * 进度条用 CSS 过渡平滑推进；P5 中进度来自 core 的节流事件（ADR-006），按 selector 订阅。
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  Checkbox,
  CounterBadge,
  Input,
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
  Search20Regular,
  Filter20Regular,
  ArrowSortDown20Regular,
  ArrowSortUp20Regular,
  Dismiss12Regular,
  ArrowDownload24Regular,
  ArrowDownload16Regular,
  CheckmarkCircle20Filled,
  ErrorCircle20Filled,
  Info20Regular,
} from "@fluentui/react-icons";
import { useDownloads, useUi } from "../../store";
import { PAGE_PAD, PageTitle } from "../../components/PageTitle";
import { TASK_KINDS, type Task, type TaskStatus } from "../../mock/downloads";
import { fmtBytes, fmtDuration } from "../../mock/rand";
import { Cover } from "../../components/Cover";
import { VirtualRows } from "../../components/VirtualRows";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%" },
  // 顶部对齐：标题与其他页面的标题在同一高度，右侧的速度信息不会把标题挤下去
  head: { padding: `${PAGE_PAD.top}px 16px 8px ${PAGE_PAD.left}px`, display: "flex", alignItems: "flex-start", gap: "16px", flexWrap: "wrap" },
  // 当前速度：只显示一个速度值（不画曲线、不做卡片），悬停看下载中的任务数与预计完成时间
  speedInline: {
    marginLeft: "auto",
    alignSelf: "center",
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    fontSize: tokens.fontSizeBase300,
    color: tokens.colorNeutralForeground2,
    fontVariantNumeric: "tabular-nums",
    whiteSpace: "nowrap",
  },
  chips: { display: "flex", alignItems: "center", gap: "6px", padding: "6px 16px", borderBottom: "1px solid var(--b23-stroke)", flexWrap: "wrap" },
  bar: { display: "flex", alignItems: "center", gap: "8px", padding: "6px 16px 8px", borderBottom: "1px solid var(--b23-stroke)", flexWrap: "wrap" },
  list: { flex: 1, minHeight: 0 },
  section: {
    height: "100%",
    display: "flex",
    alignItems: "center",
    gap: "8px",
    background: "var(--b23-canvas)",
    fontWeight: tokens.fontWeightSemibold,
  },
  // 任务卡片（信息对齐 2.x）：封面（左上类型、右下时长）| 标题、UP 主、媒体信息标签 | 进度条与状态行 | 操作
  row: {
    height: "calc(100% - 8px)",
    display: "grid",
    gridTemplateColumns: "28px 136px minmax(0, 1fr) minmax(240px, 340px) 104px",
    alignItems: "center",
    gap: "14px",
    padding: "0 12px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid transparent",
    boxShadow: "var(--b23-shadow)",
    ":hover": { background: "var(--b23-card-hover)" },
    ":hover .b23-actions": { opacity: 1 },
  },
  rowSel: { border: "1px solid var(--b23-brand)", background: "var(--b23-brand-softer)" },
  thumb: { position: "relative", width: "136px", height: "76px", borderRadius: "var(--b23-r-m)", overflow: "hidden" },
  thumbPill: {
    position: "absolute",
    padding: "0 6px",
    borderRadius: "999px",
    background: "rgba(0,0,0,.55)",
    color: "#fff",
    fontSize: "11px",
    lineHeight: "18px",
    fontVariantNumeric: "tabular-nums",
  },
  mid: { minWidth: 0, display: "grid", gap: "4px", alignContent: "center" },
  title: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  taskTitle: { fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  sub: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  tags: { display: "flex", gap: "4px", flexWrap: "nowrap", overflow: "hidden", marginTop: "2px" },
  prog: { display: "grid", gap: "6px" },
  progTop: { display: "grid", gridTemplateColumns: "minmax(0,1fr) 40px", alignItems: "center", gap: "8px" },
  pct: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground2, textAlign: "right", fontVariantNumeric: "tabular-nums" },
  statusLine: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  actions: { display: "flex", justifyContent: "flex-end", gap: "2px", opacity: 0.55, transitionProperty: "opacity", transitionDuration: tokens.durationFast },
  empty: { display: "grid", placeItems: "center", height: "100%", color: tokens.colorNeutralForeground3, gap: "8px", alignContent: "center" },
});

type Filter = "all" | "active" | "failed" | "done";
const SECTIONS: { key: string; title: string; match: (t: Task) => boolean }[] = [
  { key: "active", title: "进行中", match: (t) => ["downloading", "merging", "queued", "paused"].includes(t.status) },
  { key: "failed", title: "需要处理", match: (t) => t.status === "failed" },
  { key: "done", title: "已完成", match: (t) => t.status === "completed" || t.status === "skipped" },
];

type SortKey = "created" | "title" | "size" | "progress";
const SORT_LABEL: Record<SortKey, string> = { created: "加入时间", title: "标题", size: "文件大小", progress: "下载进度" };

type Row = { kind: "section"; key: string; title: string; count: number } | { kind: "task"; key: string; t: Task };

function fmtEta(sec: number): string {
  if (sec < 60) return `${Math.max(1, Math.round(sec))} 秒`;
  if (sec < 3600) return `${Math.floor(sec / 60)} 分 ${Math.round(sec % 60)} 秒`;
  return `${Math.floor(sec / 3600)} 小时 ${Math.round((sec % 3600) / 60)} 分`;
}

function fmtTime(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** 媒体信息标签（2.x 的 getTagList + getAdditionalTagList）：画质、编码、音质、格式，以及附加内容 */
function TaskTags({ t }: { t: Task }) {
  const s = useStyles();
  const [vq, codec] = t.quality.split(" · ");
  const media = [vq, codec, t.audio, t.container].filter(Boolean) as string[];
  return (
    <div className={s.tags}>
      {media.map((m) => (
        <Badge key={m} appearance="outline" color="informative" size="small" shape="rounded">
          {m}
        </Badge>
      ))}
      {(t.extras ?? []).map((m) => (
        <Badge key={m} appearance="tint" color="subtle" size="small" shape="rounded">
          {m}
        </Badge>
      ))}
    </div>
  );
}

/**
 * 右侧状态区（2.x 的 getStatusText）：进行中的任务是"进度条 + 百分比"，下面一行是
 * "阶段 · 已下载 / 总大小 · 速度 · 剩余时间"；完成后是"大小 · 完成于 时间"；失败显示原因。
 */
function StatusCell({ t }: { t: Task }) {
  const s = useStyles();
  if (t.status === "downloading" || t.status === "paused" || t.status === "queued" || t.status === "merging") {
    const pct = Math.round(t.progress * 100);
    const done = `${fmtBytes(t.progress * t.size)} / ${fmtBytes(t.size)}`;
    const line =
      t.status === "downloading"
        ? [t.stage, done, `${fmtBytes(t.speed)}/s`, t.speed ? `剩余 ${fmtEta(((1 - t.progress) * t.size) / t.speed)}` : ""]
        : t.status === "merging"
          ? [fmtBytes(t.size), "正在合并音视频"]
          : t.status === "paused"
            ? [done, "已暂停"]
            : [fmtBytes(t.size), "排队中"];
    return (
      <div className={s.prog}>
        <div className={s.progTop}>
          <ProgressBar
            value={t.status === "merging" ? undefined : t.progress}
            thickness="large"
            color={t.status === "paused" ? "warning" : "brand"}
            shape="rounded"
            style={{ transition: "none" }}
          />
          <span className={s.pct}>{t.status === "merging" ? "" : `${pct}%`}</span>
        </div>
        <span className={s.statusLine}>{line.filter(Boolean).join(" · ")}</span>
      </div>
    );
  }
  if (t.status === "failed")
    return (
      <Tooltip content={t.error ?? ""} relationship="description">
        <span style={{ display: "grid", gap: 4, minWidth: 0 }}>
          <span style={{ display: "flex", gap: 6, alignItems: "center", color: tokens.colorStatusDangerForeground1, fontSize: 12, minWidth: 0 }}>
            <ErrorCircle20Filled style={{ flexShrink: 0 }} />
            <span className={s.title}>{t.error}</span>
          </span>
          <span className={s.statusLine}>
            {fmtBytes(t.progress * t.size)} / {fmtBytes(t.size)} · 已下载的部分会保留，重试时继续
          </span>
        </span>
      </Tooltip>
    );
  if (t.status === "skipped")
    return (
      <span style={{ display: "flex", gap: 6, alignItems: "center", fontSize: 12, color: tokens.colorNeutralForeground3 }}>
        <Info20Regular /> 已存在，已跳过 · <a style={{ color: "var(--b23-brand)", cursor: "pointer" }}>在媒体库中查看</a>
      </span>
    );
  return (
    <span style={{ display: "flex", gap: 6, alignItems: "center", fontSize: 12, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums" }}>
      <CheckmarkCircle20Filled color={tokens.colorPaletteGreenForeground1} style={{ flexShrink: 0 }} />
      {fmtBytes(t.size)} · 完成于 {fmtTime(t.completedAt ?? t.createdAt)} · 已入库
    </span>
  );
}

export function DownloadsPage() {
  const s = useStyles();
  const tasks = useDownloads((x) => x.tasks);
  const setStatus = useDownloads((x) => x.setStatus);
  const remove = useDownloads((x) => x.remove);
  const setPage = useUi((x) => x.setPage);
  const [filter, setFilter] = useState<Filter>("all");
  const [q, setQ] = useState("");
  // 2.x 的筛选与排序（top_widget.py）：类型、画质；加入时间 / 标题 / 文件大小 / 进度，升序或降序
  const [kinds, setKinds] = useState<string[]>([]);
  const [quals, setQuals] = useState<string[]>([]);
  const [sortKey, setSortKey] = useState<SortKey>("created");
  const [sortDir, setSortDir] = useState<"asc" | "desc">("desc");
  const filterCount = kinds.length + quals.length;
  const [sel, setSel] = useState<Set<string>>(new Set());
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  // 全局搜索选中某个任务：切到"全部"并按标题筛选
  useEffect(() => {
    if (searchFocus?.kind !== "task") return;
    setFilter("all");
    setQ(searchFocus.title);
    setSearchFocus(null);
  }, [searchFocus, setSearchFocus]);

  const counts = useMemo(() => {
    const c = { active: 0, failed: 0, done: 0, downloading: 0, speed: 0, remaining: 0 };
    for (const t of tasks) {
      if (SECTIONS[0].match(t)) c.active++;
      if (SECTIONS[1].match(t)) c.failed++;
      if (SECTIONS[2].match(t)) c.done++;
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
    const ql = q.toLowerCase();
    for (const sec of SECTIONS) {
      if (filter !== "all" && filter !== sec.key) continue;
      const items = tasks
        .filter(
          (t) =>
            sec.match(t) &&
            (!ql || t.title.toLowerCase().includes(ql)) &&
            (!kinds.length || kinds.includes(t.kind)) &&
            (!quals.length || quals.some((qq) => t.quality.startsWith(qq))),
        )
        .sort((a, b) => {
          const d =
            sortKey === "title"
              ? a.title.localeCompare(b.title, "zh-CN")
              : sortKey === "size"
                ? a.size - b.size
                : sortKey === "progress"
                  ? a.progress - b.progress
                  : a.createdAt - b.createdAt;
          return sortDir === "asc" ? d : -d;
        });
      if (!items.length) continue;
      out.push({ kind: "section", key: `sec-${sec.key}`, title: sec.title, count: items.length });
      items.forEach((t) => out.push({ kind: "task", key: t.id, t }));
    }
    return out;
  }, [tasks, filter, q, kinds, quals, sortKey, sortDir]);

  const etaSec = counts.speed ? counts.remaining / counts.speed : 0;
  const eta = etaSec < 60 ? "不到 1 分钟" : etaSec < 3600 ? `约 ${Math.round(etaSec / 60)} 分钟` : `约 ${(etaSec / 3600).toFixed(1)} 小时`;

  const toggle = (id: string) =>
    setSel((x) => {
      const n = new Set(x);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const estimate = useCallback((r: Row) => (r.kind === "section" ? 40 : 100), []);
  const isSticky = useCallback((r: Row) => r.kind === "section", []);
  const ids = [...sel];

  return (
    <div className={s.root}>
      <div className={s.head}>
        <PageTitle>下载</PageTitle>
        <Tooltip
          content={counts.downloading ? `${counts.downloading} 个任务下载中 · ${eta}完成` : counts.active ? `${counts.active} 个任务排队或暂停` : "当前没有下载任务"}
          relationship="description"
        >
          <span className={s.speedInline} aria-live="polite" aria-label="当前下载速度">
            <ArrowDownload16Regular />
            {counts.downloading ? `${fmtBytes(counts.speed)}/s` : "空闲"}
          </span>
        </Tooltip>
      </div>
      <div className={s.bar}>
        <TabList size="small" selectedValue={filter} onTabSelect={(_, d) => setFilter(d.value as Filter)}>
          <Tab value="all">全部 {tasks.length}</Tab>
          <Tab value="active">进行中 {counts.active}</Tab>
          <Tab value="failed">
            需要处理{" "}
            {counts.failed > 0 && <CounterBadge count={counts.failed} color="danger" size="small" style={{ marginLeft: 2 }} />}
          </Tab>
          <Tab value="done">已完成 {counts.done}</Tab>
        </TabList>
        <div style={{ flex: 1 }} />
        {sel.size > 0 ? (
          <>
            <Text size={200}>已选 {sel.size} 项</Text>
            <Button size="small" icon={<Play20Regular />} onClick={() => setStatus(ids, "queued")}>
              开始
            </Button>
            <Button size="small" icon={<Pause20Regular />} onClick={() => setStatus(ids, "paused")}>
              暂停
            </Button>
            <Button size="small" icon={<Delete20Regular />} onClick={() => (remove(ids), setSel(new Set()))}>
              删除
            </Button>
            <Button size="small" appearance="subtle" onClick={() => setSel(new Set())}>
              取消选择
            </Button>
          </>
        ) : (
          <>
            <Button size="small" appearance="subtle" icon={<Play20Regular />}>
              全部开始
            </Button>
            <Button size="small" appearance="subtle" icon={<Pause20Regular />}>
              全部暂停
            </Button>
            <Button size="small" appearance="subtle" icon={<FolderOpen20Regular />}>
              打开下载文件夹
            </Button>
          </>
        )}
        <Menu
          checkedValues={{ kind: kinds, quality: quals }}
          onCheckedValueChange={(_, d) => (d.name === "kind" ? setKinds(d.checkedItems) : setQuals(d.checkedItems))}
        >
          <MenuTrigger disableButtonEnhancement>
            <Button size="small" appearance={filterCount ? "secondary" : "subtle"} icon={<Filter20Regular />}>
              筛选{filterCount ? ` · ${filterCount}` : ""}
            </Button>
          </MenuTrigger>
          <MenuPopover>
            <MenuList>
              <MenuGroup>
                <MenuGroupHeader>内容类型</MenuGroupHeader>
                {TASK_KINDS.map((k) => (
                  <MenuItemCheckbox key={k} name="kind" value={k}>
                    {k}
                  </MenuItemCheckbox>
                ))}
              </MenuGroup>
              <MenuDivider />
              <MenuGroup>
                <MenuGroupHeader>画质</MenuGroupHeader>
                {["4K", "1080P", "720P"].map((k) => (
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
          onCheckedValueChange={(_, d) => (d.name === "sort" ? setSortKey(d.checkedItems[0] as SortKey) : setSortDir(d.checkedItems[0] as "asc" | "desc"))}
        >
          <MenuTrigger disableButtonEnhancement>
            <Button size="small" appearance="subtle" icon={sortDir === "asc" ? <ArrowSortUp20Regular /> : <ArrowSortDown20Regular />}>
              {SORT_LABEL[sortKey]}
            </Button>
          </MenuTrigger>
          <MenuPopover>
            <MenuList>
              <MenuGroup>
                <MenuGroupHeader>排序依据</MenuGroupHeader>
                {(Object.keys(SORT_LABEL) as SortKey[]).map((k) => (
                  <MenuItemRadio key={k} name="sort" value={k}>
                    {SORT_LABEL[k]}
                  </MenuItemRadio>
                ))}
              </MenuGroup>
              <MenuDivider />
              <MenuItemRadio name="dir" value="desc">
                降序
              </MenuItemRadio>
              <MenuItemRadio name="dir" value="asc">
                升序
              </MenuItemRadio>
            </MenuList>
          </MenuPopover>
        </Menu>
        <Input size="small" style={{ width: 180 }} value={q} onChange={(_, d) => setQ(d.value)} contentBefore={<Search20Regular />} placeholder="搜索任务" />
      </div>
      {filterCount > 0 && (
        <div className={s.chips}>
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
            筛选：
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
          <Button size="small" appearance="transparent" onClick={() => (setKinds([]), setQuals([]))}>
            清除筛选
          </Button>
        </div>
      )}
      <div className={s.list}>
        {rows.length === 0 ? (
          <div className={s.empty}>
            <ArrowDownload24Regular style={{ width: 40, height: 40 }} />
            <Text>没有符合条件的任务</Text>
            <Button appearance="primary" onClick={() => setPage("parse")}>
              去解析
            </Button>
          </div>
        ) : (
          <VirtualRows
            rows={rows}
            rowKey={(r) => r.key}
            estimate={estimate}
            isSticky={isSticky}
            measureKey={filter + q}
            render={(r) =>
              r.kind === "section" ? (
                <div className={s.section}>
                  {r.title}
                  <Badge appearance="tint" color="informative" size="small">
                    {r.count}
                  </Badge>
                </div>
              ) : (
                <div className={mergeClasses(s.row, sel.has(r.t.id) && s.rowSel)} onClick={(e) => (e.ctrlKey || e.metaKey) && toggle(r.t.id)}>
                  <Checkbox checked={sel.has(r.t.id)} onChange={() => toggle(r.t.id)} aria-label="选择任务" />
                  <div className={s.thumb}>
                    <Cover seed={r.t.coverSeed} dim={r.t.status === "failed"} />
                    <span className={s.thumbPill} style={{ top: 4, left: 4 }}>
                      {r.t.kind}
                    </span>
                    {r.t.duration ? (
                      <span className={s.thumbPill} style={{ bottom: 4, right: 4 }}>
                        {fmtDuration(r.t.duration)}
                      </span>
                    ) : null}
                  </div>
                  <div className={s.mid}>
                    <div className={s.taskTitle} title={r.t.title}>
                      {r.t.title}
                    </div>
                    <div className={s.sub}>
                      {r.t.up ?? r.t.sub} · 加入于 {fmtTime(r.t.createdAt)}
                    </div>
                    <TaskTags t={r.t} />
                  </div>
                  <StatusCell t={r.t} />
                  <div className={mergeClasses("b23-actions", s.actions)}>
                    {r.t.status === "downloading" && (
                      <Tooltip content="暂停" relationship="label">
                        <Button size="small" appearance="subtle" icon={<Pause20Regular />} onClick={() => setStatus([r.t.id], "paused")} />
                      </Tooltip>
                    )}
                    {(r.t.status === "paused" || r.t.status === "queued") && (
                      <Tooltip content="立即开始" relationship="label">
                        <Button size="small" appearance="subtle" icon={<Play20Regular />} onClick={() => setStatus([r.t.id], "downloading")} />
                      </Tooltip>
                    )}
                    {r.t.status === "failed" && (
                      <Tooltip content="重试" relationship="label">
                        <Button size="small" appearance="subtle" icon={<ArrowClockwise20Regular />} onClick={() => setStatus([r.t.id], "queued")} />
                      </Tooltip>
                    )}
                    {(r.t.status === "completed" || r.t.status === "skipped") && (
                      <Tooltip content="打开所在文件夹" relationship="label">
                        <Button size="small" appearance="subtle" icon={<FolderOpen20Regular />} />
                      </Tooltip>
                    )}
                    <Menu>
                      <MenuTrigger disableButtonEnhancement>
                        <Button size="small" appearance="subtle" icon={<MoreHorizontal20Regular />} aria-label="更多" />
                      </MenuTrigger>
                      <MenuPopover>
                        <MenuList>
                          <MenuItem>复制链接</MenuItem>
                          <MenuItem>查看详情与日志</MenuItem>
                          <MenuItem onClick={() => remove([r.t.id])}>删除任务</MenuItem>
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

export type { TaskStatus };
