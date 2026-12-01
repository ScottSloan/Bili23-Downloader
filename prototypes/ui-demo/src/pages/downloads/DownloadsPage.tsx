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
  ArrowDownload20Filled,
  CheckmarkCircle20Filled,
  ErrorCircle20Filled,
  Info20Regular,
} from "@fluentui/react-icons";
import { useDownloads, useUi } from "../../store";
import { useSidebarLayout } from "../../theme/context";
import { STATUS_LABEL, TASK_KINDS, type Task, type TaskStatus } from "../../mock/downloads";
import { fmtBytes } from "../../mock/rand";
import { Cover } from "../../components/Cover";
import { VirtualRows } from "../../components/VirtualRows";

const useStyles = makeStyles({
  root: { display: "flex", flexDirection: "column", height: "100%" },
  head: { padding: "14px 16px 8px 20px", display: "flex", alignItems: "center", gap: "16px", flexWrap: "wrap" },
  // 当前速度：一块紧凑的卡片（速度 + 最近一分钟的速度折线 + 一行说明），不再平铺大号数字
  speedBox: {
    marginLeft: "auto",
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: "6px 8px 6px 12px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid var(--b23-stroke)",
    boxShadow: "var(--b23-shadow)",
  },
  chips: { display: "flex", alignItems: "center", gap: "6px", padding: "6px 16px", borderBottom: "1px solid var(--b23-stroke)", flexWrap: "wrap" },
  speedText: { display: "grid", lineHeight: "18px" },
  speedNum: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold, fontVariantNumeric: "tabular-nums" },
  speedSub: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, whiteSpace: "nowrap" },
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
  row: {
    height: "calc(100% - 6px)",
    display: "grid",
    gridTemplateColumns: "28px 72px minmax(0, 1fr) minmax(200px, 300px) 104px",
    alignItems: "center",
    gap: "12px",
    padding: "0 10px",
    borderRadius: "var(--b23-r-l)",
    background: "var(--b23-card)",
    border: "1px solid transparent",
    ":hover": { background: "var(--b23-card-hover)" },
    ":hover .b23-actions": { opacity: 1 },
  },
  rowSel: { border: "1px solid var(--b23-brand)", background: "var(--b23-brand-softer)" },
  thumb: { width: "72px", height: "40px", borderRadius: "var(--b23-r-s)", overflow: "hidden" },
  title: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  sub: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  prog: { display: "grid", gap: "4px" },
  progMeta: { display: "flex", justifyContent: "space-between", fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums" },
  actions: { display: "flex", justifyContent: "flex-end", gap: "2px", opacity: 0.55, transitionProperty: "opacity", transitionDuration: tokens.durationFast },
  empty: { display: "grid", placeItems: "center", height: "100%", color: tokens.colorNeutralForeground3, gap: "8px", alignContent: "center" },
});

type Filter = "all" | "active" | "failed" | "done";
const SECTIONS: { key: string; title: string; match: (t: Task) => boolean }[] = [
  { key: "active", title: "进行中", match: (t) => ["downloading", "merging", "queued", "paused"].includes(t.status) },
  { key: "failed", title: "需要处理", match: (t) => t.status === "failed" },
  { key: "done", title: "已完成", match: (t) => t.status === "completed" || t.status === "skipped" },
];

/** 速度折线：面积 + 线，纵轴按最近的最大值归一 */
function Sparkline({ values }: { values: number[] }) {
  const w = 120;
  const h = 32;
  // 纵轴上限留 30% 余量，折线落在中部；横轴按已有采样铺开（至少按 12 个算，刚打开时不会只有一个点）
  const max = Math.max(1, ...values) * 1.3;
  const n = Math.max(12, values.length);
  const pts = values.map((v, i) => [w - (values.length - 1 - i) * (w / (n - 1)), h - 2 - (v / max) * (h - 4)] as const);
  if (pts.length < 2) return <svg width={w} height={h} aria-hidden />;
  const line = pts.map(([x, y], i) => `${i ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join(" ");
  const area = `${line} L${w},${h} L${pts[0][0].toFixed(1)},${h} Z`;
  return (
    <svg width={w} height={h} aria-hidden style={{ display: "block" }}>
      <path d={area} fill="var(--b23-brand)" opacity={0.14} />
      <path d={line} fill="none" stroke="var(--b23-brand)" strokeWidth={1.6} strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}

type SortKey = "created" | "title" | "size" | "progress";
const SORT_LABEL: Record<SortKey, string> = { created: "加入时间", title: "标题", size: "文件大小", progress: "下载进度" };

type Row = { kind: "section"; key: string; title: string; count: number } | { kind: "task"; key: string; t: Task };

function StatusCell({ t }: { t: Task }) {
  const s = useStyles();
  if (t.status === "downloading" || t.status === "paused" || t.status === "queued" || t.status === "merging") {
    const pct = Math.round(t.progress * 100);
    const eta = t.speed ? Math.round(((1 - t.progress) * t.size) / t.speed) : 0;
    return (
      <div className={s.prog}>
        <div className={s.progMeta}>
          <span>
            {t.status === "downloading" ? `${t.stage} · ${pct}%` : t.status === "merging" ? "合并音视频…" : STATUS_LABEL[t.status]}
          </span>
          <span>{t.status === "downloading" ? `${fmtBytes(t.speed)}/s · 剩 ${eta}s` : fmtBytes(t.size)}</span>
        </div>
        <ProgressBar
          value={t.status === "merging" ? undefined : t.progress}
          thickness="large"
          color={t.status === "paused" ? "warning" : "brand"}
          shape="rounded"
          style={{ transition: "none" }}
        />
      </div>
    );
  }
  if (t.status === "failed")
    return (
      <Tooltip content={t.error ?? ""} relationship="description">
        <span style={{ display: "flex", gap: 6, alignItems: "center", color: tokens.colorStatusDangerForeground1, fontSize: 12, minWidth: 0 }}>
          <ErrorCircle20Filled style={{ flexShrink: 0 }} />
          <span className={s.title}>{t.error}</span>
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
    <span style={{ display: "flex", gap: 6, alignItems: "center", fontSize: 12, color: tokens.colorNeutralForeground3 }}>
      <CheckmarkCircle20Filled color={tokens.colorPaletteGreenForeground1} /> {fmtBytes(t.size)} · 已入库
    </span>
  );
}

export function DownloadsPage() {
  const s = useStyles();
  const tasks = useDownloads((x) => x.tasks);
  const setStatus = useDownloads((x) => x.setStatus);
  const remove = useDownloads((x) => x.remove);
  const setPage = useUi((x) => x.setPage);
  const sidebarLayout = useSidebarLayout();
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

  // 最近 60 个采样（约 36 秒）的总速度，用于折线
  const [history, setHistory] = useState<number[]>([]);
  useEffect(() => {
    setHistory((h) => [...h.slice(-59), counts.speed]);
  }, [counts.speed]);
  const etaSec = counts.speed ? counts.remaining / counts.speed : 0;
  const eta = etaSec < 60 ? "不到 1 分钟" : etaSec < 3600 ? `约 ${Math.round(etaSec / 60)} 分钟` : `约 ${(etaSec / 3600).toFixed(1)} 小时`;

  const toggle = (id: string) =>
    setSel((x) => {
      const n = new Set(x);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const estimate = useCallback((r: Row) => (r.kind === "section" ? 40 : 62), []);
  const isSticky = useCallback((r: Row) => r.kind === "section", []);
  const ids = [...sel];

  return (
    <div className={s.root}>
      <div className={s.head}>
        {!sidebarLayout && (
          <Text size={500} weight="semibold">
            下载
          </Text>
        )}
        <div className={s.speedBox} aria-live="polite">
          <ArrowDownload20Filled color="var(--b23-brand)" />
          <div className={s.speedText}>
            <span className={s.speedNum}>{counts.downloading ? `${fmtBytes(counts.speed)}/s` : "空闲"}</span>
            <span className={s.speedSub}>
              {counts.downloading ? `${counts.downloading} 个任务下载中 · ${eta}完成` : counts.active ? `${counts.active} 个任务排队或暂停` : "当前没有下载任务"}
            </span>
          </div>
          <Sparkline values={history} />
        </div>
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
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div className={s.title}>{r.t.title}</div>
                    <div className={s.sub}>
                      {r.t.sub} · {r.t.quality}
                    </div>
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
