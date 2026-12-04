/**
 * 前端状态（Zustand）。按 ADR-008，前端只持有视图状态、选中状态、表单草稿和动画状态；
 * demo 里的"业务结果"（解析、建任务、查重、命名渲染）全是模拟，P5 中改为调用 core。
 */
import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { CardStyle, ColorMode, DirectionId } from "../theme/directions";
import {
  RECENT_PARSES,
  initialSessions,
  morePages,
  sessionFromCollections,
  sessionFromUrl,
  suggestedSelection,
  type MyCollection,
  type ParseSession,
  type ParseSource,
  type RecentParse,
} from "../mock/parse";
import { AUDIO_FROM, makeTasks, type Task } from "../mock/downloads";
import { initialRules, type NamingRule } from "../mock/naming";

export type Page = "parse" | "downloads" | "library" | "naming" | "settings";
export type ViewMode = "cards" | "tree";
export type MotionPref = "system" | "reduce" | "full";
/** 全局搜索选中某一项后，目标页面要定位的对象（页面挂载后读取并清空） */
export type SearchFocus =
  | { kind: "setting"; section: string; label: string }
  | { kind: "library"; id: string }
  | { kind: "task"; title: string }
  | { kind: "parseItem"; sessionId: string; itemId: string };
/** auto = 跟随主题风格（晴空展开、放映厅窄栏） */
export type NavStyle = "auto" | "rail" | "expanded";

export type TreeColumnKey = "order" | "title" | "flags" | "lib" | "duration" | "time" | "up";
export interface TreeColumnPref {
  key: TreeColumnKey;
  show: boolean;
}
export const DEFAULT_TREE_COLUMNS: TreeColumnPref[] = [
  { key: "order", show: true },
  { key: "title", show: true },
  { key: "flags", show: true },
  { key: "lib", show: true },
  { key: "duration", show: true },
  { key: "time", show: true },
  { key: "up", show: false },
];
/** 列表视图按哪一列排序；null 是原来的顺序 */
export type SortState = { key: TreeColumnKey; dir: "asc" | "desc" } | null;
/** 标题栏窗口按钮：auto = 按系统（macOS 红绿灯，其他系统用 Windows 式按钮）；外观抽屉里可以强制切换 */
export type WindowControls = "auto" | "windows" | "mac";

interface UiState {
  page: Page;
  direction: DirectionId;
  mode: ColorMode | "system";
  motion: MotionPref;
  /** 自定义强调色（#RRGGBB）；null 表示用主题风格的默认色 */
  accent: string | null;
  /** auto = 跟随主题风格 */
  cardStyle: CardStyle | "auto";
  navStyle: NavStyle;
  windowControls: WindowControls;
  /** 解析结果的默认视图（设置 → 解析）；新开的标签用它，页面上临时切换不影响默认值 */
  defaultView: ViewMode;
  /** 列表视图显示哪些列、按什么顺序（2.x 的 parse_list_column）；标题列不能隐藏 */
  treeColumns: TreeColumnPref[];
  loggedIn: boolean;
  loginOpen: boolean;
  firstRunOpen: boolean;
  demoPanelOpen: boolean;
  /** 下载按钮的"飞入"提示计数（每次建任务 +1，导航上的下载入口会弹跳一下） */
  downloadPulse: number;
  searchFocus: SearchFocus | null;
  setSearchFocus: (f: SearchFocus | null) => void;
  setPage: (p: Page) => void;
  setDirection: (d: DirectionId) => void;
  setMode: (m: ColorMode | "system") => void;
  setMotion: (m: MotionPref) => void;
  setAccent: (a: string | null) => void;
  setCardStyle: (c: CardStyle | "auto") => void;
  setNavStyle: (n: NavStyle) => void;
  setWindowControls: (w: WindowControls) => void;
  setDefaultView: (v: ViewMode) => void;
  setTreeColumns: (c: TreeColumnPref[]) => void;
  setLoginOpen: (v: boolean) => void;
  setLoggedIn: (v: boolean) => void;
  setFirstRunOpen: (v: boolean) => void;
  setDemoPanelOpen: (v: boolean) => void;
  pulseDownload: () => void;
}

const params = new URLSearchParams(location.search);

/**
 * 纯界面偏好（主题风格、明暗、强调色、卡片样式、导航栏样式、动效）持久化到本地。
 * demo 用 localStorage；P5 按 ADR-008 写入数据目录下 GUI 专用的 `ui.json`（Tauri store 插件），不进 core 配置。
 */
export const useUi = create<UiState>()(
  persist(
    (set) => ({
      page: "parse",
      direction: "cinema",
      mode: "system",
      motion: "system",
      accent: null,
      cardStyle: "auto",
      navStyle: "auto",
      windowControls: "auto",
      defaultView: "cards",
      treeColumns: DEFAULT_TREE_COLUMNS,
      loggedIn: true,
      loginOpen: false,
      firstRunOpen: false,
      demoPanelOpen: false,
      downloadPulse: 0,
      searchFocus: null,
      setSearchFocus: (searchFocus) => set({ searchFocus }),
      setPage: (page) => set({ page }),
      setDirection: (direction) => set({ direction }),
      setMode: (mode) => set({ mode }),
      setMotion: (motion) => set({ motion }),
      setAccent: (accent) => set({ accent }),
      setCardStyle: (cardStyle) => set({ cardStyle }),
      setNavStyle: (navStyle) => set({ navStyle }),
      setWindowControls: (windowControls) => set({ windowControls }),
      setDefaultView: (defaultView) => set({ defaultView }),
      setTreeColumns: (treeColumns) => set({ treeColumns }),
      setLoginOpen: (loginOpen) => set({ loginOpen }),
      setLoggedIn: (loggedIn) => set({ loggedIn }),
      setFirstRunOpen: (firstRunOpen) => set({ firstRunOpen }),
      setDemoPanelOpen: (demoPanelOpen) => set({ demoPanelOpen }),
      pulseDownload: () => set((s) => ({ downloadPulse: s.downloadPulse + 1 })),
    }),
    {
      name: "b23-ui-demo",
      version: 5,
      partialize: (s) => ({ direction: s.direction, mode: s.mode, motion: s.motion, accent: s.accent, cardStyle: s.cardStyle, navStyle: s.navStyle, defaultView: s.defaultView, windowControls: s.windowControls, treeColumns: s.treeColumns }),
      // 旧版本的偏好（含已淘汰的"樱桃汽水"、没有"跟随主题风格"的导航栏）直接丢弃
      migrate: () => ({}),
    },
  ),
);

// 链接参数优先（用于截图与分享特定界面），例如 ?dir=fluent&mode=dark&page=library&card=below
{
  const p = Object.fromEntries(params.entries());
  const patch: Partial<UiState> = {};
  if (p.page) patch.page = p.page as Page;
  if (p.dir === "fluent" || p.dir === "cinema" || p.dir === "minimal") patch.direction = p.dir;
  if (p.mode === "light" || p.mode === "dark" || p.mode === "system") patch.mode = p.mode;
  if (p.card === "auto" || p.card === "overlay" || p.card === "below") patch.cardStyle = p.card;
  if (p.nav === "auto" || p.nav === "rail" || p.nav === "expanded") patch.navStyle = p.nav;
  if (p.os === "auto" || p.os === "windows" || p.os === "mac") patch.windowControls = p.os;
  if (p.accent) patch.accent = `#${p.accent.replace(/^#/, "")}`;
  if (p.login === "0") patch.loggedIn = false;
  if (p.dialog === "login") patch.loginOpen = true;
  if (p.dialog === "firstrun") patch.firstRunOpen = true;
  useUi.setState(patch);
}

interface ParseState {
  sessions: ParseSession[];
  /** 当前标签页；空串表示正在看新标签页 */
  activeId: string;
  /** 打开新标签页之前看的标签页：关掉新标签页时回到它 */
  lastActiveId: string;
  /** 最近解析（新标签页里显示，可以清除） */
  recent: RecentParse[];
  view: Record<string, ViewMode>;
  selection: Record<string, Set<string>>;
  /** 各标签页的筛选词 */
  query: Record<string, string>;
  /** 各标签页的列表视图按哪一列排序 */
  sort: Record<string, SortState>;
  /** 收起的来源、分组、多P稿件（id 在所有标签页里不重复） */
  collapsed: Set<string>;
  /** 正在"解析中"的新标签（演示骨架屏） */
  loadingIds: Set<string>;
  setActive: (id: string) => void;
  close: (id: string) => void;
  /** 一次关闭多个标签（关闭其他 / 右侧 / 全部）；当前标签被关掉时切到剩下的最近一个 */
  closeTabs: (ids: string[]) => void;
  /** 拖动标签调整顺序：把 id 移到 toId 所在的位置 */
  moveTab: (id: string, toId: string) => void;
  setView: (id: string, v: ViewMode) => void;
  setSelection: (id: string, sel: Set<string>) => void;
  setQuery: (id: string, q: string) => void;
  setSort: (id: string, sort: SortState) => void;
  setCollapsed: (ids: string[], on: boolean) => void;
  toggle: (id: string, itemIds: string[], on: boolean) => void;
  /** 关掉新标签页，回到之前看的标签页 */
  closeNewTab: () => void;
  /** url 可以是多行，一行一个链接；known 是从"最近解析"再次打开时已知的标题与类型 */
  openUrl: (url: string, known?: { title: string; kind: string }) => void;
  openCollections: (list: MyCollection[]) => void;
  clearRecent: () => void;
  /** 分页来源再加载 n 页（demo：约 0.8 秒后追加模拟数据） */
  loadPages: (sessionId: string, sourceId: string, n: number) => void;
  /** 重新解析失败的来源（demo：示例链接确实不存在，约 0.8 秒后仍然失败） */
  retrySource: (sessionId: string, sourceId: string) => void;
  /** 把条目标记为"排队中"（点下载、加入下载队列后） */
  queueItems: (sessionId: string, itemIds: string[]) => void;
  /** 模拟下载推进：正在下载的条目进度增加，完成后变为已下载；每个标签同时最多 PER_TAB 个在下载，排队的依次补上 */
  tickItems: () => void;
}

/** 每个解析标签同时"正在下载"的条目数（demo 取 1，便于看到排队状态） */
const PER_TAB = 1;

type Item = ParseSession["sources"][number]["groups"][number]["items"][number];

/** 分P有变化时，多P稿件自己的状态跟着重算：全部下载完是"已下载"，只有一部分时写明几个 */
function withParts(it: Item, parts: Item[]): Item {
  const done = parts.filter((p) => p.lib === "complete").length;
  if (!done) return { ...it, parts };
  if (done < parts.length) return { ...it, parts, lib: "partial", libNote: `已下载 ${done}/${parts.length} 个分P` };
  return { ...it, parts, lib: "complete", libNote: "已下载", quality: parts[0].quality };
}

/** 只替换有变化的条目（其余对象保持不变，卡片的 memo 不会无谓重绘） */
function mapItems(sess: ParseSession, fn: (it: Item) => Item): ParseSession {
  let changed = false;
  const sources = sess.sources.map((src) => {
    let sc = false;
    const groups = src.groups.map((g) => {
      let gc = false;
      const items = g.items.map((it) => {
        let next = fn(it);
        if (it.parts) {
          let pc = false;
          const parts = it.parts.map((p) => {
            const q = fn(p);
            if (q !== p) pc = true;
            return q;
          });
          if (pc) next = withParts(next, parts);
        }
        if (next !== it) gc = true;
        return next;
      });
      if (!gc) return g;
      sc = true;
      return { ...g, items };
    });
    if (!sc) return src;
    changed = true;
    return { ...src, groups };
  });
  return changed ? { ...sess, sources } : sess;
}

/** 只改某个会话里的某个来源 */
function patchSource(sessions: ParseSession[], sessionId: string, sourceId: string, fn: (src: ParseSource) => ParseSource): ParseSession[] {
  return sessions.map((x) => (x.id !== sessionId ? x : { ...x, sources: x.sources.map((src) => (src.id === sourceId ? fn(src) : src)) }));
}

const firstSessions = initialSessions();

export const useParse = create<ParseState>((set, get) => ({
  sessions: firstSessions,
  activeId: params.get("tab") ?? firstSessions[0].id,
  lastActiveId: "",
  recent: RECENT_PARSES,
  view: Object.fromEntries(firstSessions.map((s) => [s.id, (params.get("view") as ViewMode) ?? useUi.getState().defaultView])),
  selection: Object.fromEntries(firstSessions.map((s) => [s.id, suggestedSelection(s)])),
  query: {},
  sort: {},
  collapsed: new Set(),
  loadingIds: new Set(),
  setActive: (activeId) => set((s) => ({ activeId, lastActiveId: s.activeId || s.lastActiveId })),
  closeNewTab: () =>
    set((s) => {
      const back = s.sessions.find((x) => x.id === s.lastActiveId) ?? s.sessions.at(-1);
      return back ? { activeId: back.id } : {};
    }),
  close: (id) =>
    set((s) => {
      const i = s.sessions.findIndex((x) => x.id === id);
      const sessions = s.sessions.filter((x) => x.id !== id);
      const activeId =
        s.activeId === id ? (sessions[Math.min(i, sessions.length - 1)]?.id ?? "") : s.activeId;
      return { sessions, activeId };
    }),
  moveTab: (id, toId) =>
    set((s) => {
      const from = s.sessions.findIndex((x) => x.id === id);
      const to = s.sessions.findIndex((x) => x.id === toId);
      if (from < 0 || to < 0 || from === to) return {};
      const sessions = [...s.sessions];
      const [x] = sessions.splice(from, 1);
      sessions.splice(to, 0, x);
      return { sessions };
    }),
  closeTabs: (ids) =>
    set((s) => {
      const gone = new Set(ids);
      const sessions = s.sessions.filter((x) => !gone.has(x.id));
      let activeId = s.activeId;
      if (gone.has(activeId)) {
        const i = s.sessions.findIndex((x) => x.id === activeId);
        const before = s.sessions.slice(0, i).reverse().find((x) => !gone.has(x.id));
        activeId = (before ?? sessions[0])?.id ?? "";
      }
      return { sessions, activeId };
    }),
  setView: (id, v) => set((s) => ({ view: { ...s.view, [id]: v } })),
  setSelection: (id, sel) => set((s) => ({ selection: { ...s.selection, [id]: sel } })),
  setQuery: (id, q) => set((s) => ({ query: { ...s.query, [id]: q } })),
  setSort: (id, sort) => set((s) => ({ sort: { ...s.sort, [id]: sort } })),
  setCollapsed: (ids, on) =>
    set((s) => {
      if (ids.every((id) => s.collapsed.has(id) === on)) return {};
      const collapsed = new Set(s.collapsed);
      ids.forEach((id) => (on ? collapsed.add(id) : collapsed.delete(id)));
      return { collapsed };
    }),
  toggle: (id, itemIds, on) =>
    set((s) => {
      const next = new Set(s.selection[id]);
      itemIds.forEach((x) => (on ? next.add(x) : next.delete(x)));
      return { selection: { ...s.selection, [id]: next } };
    }),
  loadPages: (sessionId, sourceId, n) => {
    const patch = (fn: (src: ParseSource) => ParseSource) => set((s) => ({ sessions: patchSource(s.sessions, sessionId, sourceId, fn) }));
    patch((src) => ({ ...src, state: "loading" }));
    setTimeout(
      () =>
        patch((src) => {
          const left = (src.pagesTotal ?? 0) - (src.pagesLoaded ?? 0);
          const k = Math.max(0, Math.min(n, left));
          const loaded = (src.pagesLoaded ?? 0) + k;
          return { ...src, groups: [...src.groups, ...morePages(src, k)], pagesLoaded: loaded, state: loaded >= (src.pagesTotal ?? 0) ? "loaded" : "partial" };
        }),
      800,
    );
  },
  retrySource: (sessionId, sourceId) => {
    const patch = (state: ParseSource["state"]) => set((s) => ({ sessions: patchSource(s.sessions, sessionId, sourceId, (src) => ({ ...src, state })) }));
    patch("loading");
    setTimeout(() => patch("failed"), 800);
  },
  clearRecent: () => set({ recent: [] }),
  queueItems: (sessionId, itemIds) => {
    const ids = new Set(itemIds);
    set((s) => ({
      sessions: s.sessions.map((x) =>
        x.id !== sessionId ? x : mapItems(x, (it) => (ids.has(it.id) && it.lib !== "downloading" ? { ...it, lib: "queued", progress: undefined, libNote: undefined } : it)),
      ),
    }));
  },
  tickItems: () =>
    set((s) => {
      const sessions = s.sessions.map((sess) => {
        let active = 0;
        // 先推进正在下载的
        let next = mapItems(sess, (it) => {
          if (it.lib !== "downloading") return it;
          const p = Math.min(1, (it.progress ?? 0) + 0.01 + Math.random() * 0.025);
          if (p >= 1) return { ...it, lib: "complete", libNote: "已下载", quality: "1080P", progress: undefined };
          active++;
          return { ...it, progress: p };
        });
        // 再让排队的依次开始
        if (active < PER_TAB) {
          let slots = PER_TAB - active;
          next = mapItems(next, (it) => (slots > 0 && it.lib === "queued" ? (slots--, { ...it, lib: "downloading", progress: 0 }) : it));
        }
        return next;
      });
      // 没有任何变化时不更新状态，避免整页每隔 0.6 秒重绘
      return sessions.every((x, i) => x === s.sessions[i]) ? {} : { sessions };
    }),
  openCollections: (list) => {
    if (!list.length) return;
    const sess = sessionFromCollections(list);
    set((s) => ({
      sessions: [...s.sessions, sess],
      activeId: sess.id,
      view: { ...s.view, [sess.id]: useUi.getState().defaultView },
      selection: { ...s.selection, [sess.id]: suggestedSelection(sess) },
    }));
  },
  openUrl: (url, known) => {
    const n = get().sessions.length;
    const sess = sessionFromUrl(url, n, known);
    const opened = sess.sources.map((src): RecentParse => ({ title: src.title, kind: src.kindLabel, url: src.url, time: Date.now() }));
    set((s) => ({
      recent: [...opened, ...s.recent.filter((r) => !opened.some((o) => o.url === r.url))].slice(0, 8),
      sessions: [...s.sessions, sess],
      activeId: sess.id,
      view: { ...s.view, [sess.id]: useUi.getState().defaultView },
      selection: { ...s.selection, [sess.id]: suggestedSelection(sess) },
      loadingIds: new Set([...s.loadingIds, sess.id]),
    }));
    // 模拟解析耗时
    setTimeout(() => {
      set((s) => {
        const loadingIds = new Set(s.loadingIds);
        loadingIds.delete(sess.id);
        return { loadingIds };
      });
    }, 1100);
  },
}));

/** 新建任务时由解析页给出的信息；状态、进度等由下载模块填写 */
type NewTask = Omit<Task, "id" | "progress" | "speed" | "status" | "error" | "createdAt" | "completedAt">;

interface DownloadState {
  tasks: Task[];
  add: (items: NewTask[]) => void;
  setStatus: (ids: string[], status: Task["status"]) => void;
  /** 全部暂停：正在下载和排队中的任务 */
  pauseAll: () => void;
  /** 全部开始：已暂停的任务回到队列 */
  startAll: () => void;
  remove: (ids: string[]) => void;
  tick: () => void;
}

export const useDownloads = create<DownloadState>((set) => ({
  tasks: makeTasks(),
  add: (items) =>
    set((s) => ({
      tasks: [
        ...items.map((it, i) => ({ ...it, id: `new${Date.now()}-${i}`, progress: 0, speed: 0, status: "queued" as const, createdAt: Date.now() })),
        ...s.tasks,
      ],
    })),
  setStatus: (ids, status) =>
    set((s) => {
      const idSet = new Set(ids);
      return { tasks: s.tasks.map((t) => (idSet.has(t.id) ? { ...t, status, speed: 0 } : t)) };
    }),
  pauseAll: () => set((s) => ({ tasks: s.tasks.map((t) => (t.status === "downloading" || t.status === "queued" ? { ...t, status: "paused" as const, speed: 0 } : t)) })),
  startAll: () => set((s) => ({ tasks: s.tasks.map((t) => (t.status === "paused" ? { ...t, status: "queued" as const } : t)) })),
  remove: (ids) =>
    set((s) => {
      const idSet = new Set(ids);
      return { tasks: s.tasks.filter((t) => !idSet.has(t.id)) };
    }),
  /** 模拟进度推进：同时最多 4 个下载中，完成后自动从排队中补位（排队约 150 个，够 demo 长时间演示） */
  tick: () =>
    set((s) => {
      let active = 0;
      const tasks = s.tasks.map((t) => {
        if (t.status === "downloading") {
          // 每个任务约 2～4 分钟下完，demo 能长时间保持有任务在下载
          const p = Math.min(1, t.progress + (0.002 + Math.random() * 0.006));
          active++;
          if (p >= 1) {
            const done = { ...t, progress: 1, speed: 0, stage: undefined };
            return t.merge ? { ...done, status: "merging" as const } : { ...done, status: "completed" as const, completedAt: Date.now() };
          }
          const stage = t.stage === "视频流" && t.audio && p >= AUDIO_FROM ? "音频流" : t.stage;
          return { ...t, stage, progress: p, speed: (4 + Math.random() * 12) * 1024 * 1024 };
        }
        if (t.status === "merging" && Math.random() < 0.08) return { ...t, status: "completed" as const, completedAt: Date.now() };
        return t;
      });
      if (active < 4) {
        const q = tasks.findIndex((t) => t.status === "queued");
        if (q >= 0) tasks[q] = { ...tasks[q], status: "downloading", stage: tasks[q].stage ?? "视频流" };
      }
      return { tasks };
    }),
}));

interface NamingState {
  rules: NamingRule[];
  activeId: string;
  setActive: (id: string) => void;
  update: (rule: NamingRule) => void;
  /** 加到末尾并设为当前规则 */
  add: (rule: NamingRule) => void;
  /** 删的是当前规则时，切到它前面的一条 */
  remove: (id: string) => void;
}

/** 有规则的类型总有一条默认规则（"全部类型"不算）：原来的默认改作他用或删掉后，由同类型的第一条接替 */
function fillDefaults(rules: NamingRule[]): NamingRule[] {
  const typed = rules.filter((r) => r.appliesTo !== "全部类型");
  const heirs = typed.filter((r) => !typed.some((x) => x.isDefault && x.appliesTo === r.appliesTo) && typed.find((x) => x.appliesTo === r.appliesTo) === r);
  return heirs.length ? rules.map((r) => (heirs.includes(r) ? { ...r, isDefault: true } : r)) : rules;
}

export const useNaming = create<NamingState>((set) => {
  const rules = initialRules();
  return {
    rules,
    activeId: rules[0].id,
    setActive: (activeId) => set({ activeId }),
    update: (rule) => set((s) => ({ rules: fillDefaults(s.rules.map((r) => (r.id === rule.id ? rule : r))) })),
    add: (rule) => set((s) => ({ rules: [...s.rules, rule], activeId: rule.id })),
    remove: (id) =>
      set((s) => {
        const i = s.rules.findIndex((r) => r.id === id);
        const rules = fillDefaults(s.rules.filter((r) => r.id !== id));
        return { rules, activeId: s.activeId === id ? (rules[Math.max(0, i - 1)]?.id ?? "") : s.activeId };
      }),
  };
});
