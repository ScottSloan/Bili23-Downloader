/**
 * 解析标签页（草案 01 多解析会话）：每个标签页是 core 中的一个解析会话。
 *
 * 数据流：`parse.open_session` → `parse.add_sources`（异步操作）→ core 发出 `parse.*` / `operation.*` 事件 →
 * 这里按会话合并成一次 `parse.session_snapshot`（树投影）→ `buildSession` 换算成视图模型。
 * 库内状态与任务状态由 core 随节点给出，变化时发 `parse.nodes_updated`；这里只补下载进度。
 *
 * 前端只持有视图状态：标签顺序、当前标签、视图方式、勾选、筛选词、排序、收起状态（ADR-008）。
 */
import { create } from "zustand";
import { parse as parseApi } from "../core/api";
import { onEvent, waitOperation, type CoreEvent } from "../core/events";
import { errorText } from "../core/errors";
import type { ExpandPolicy, SessionSnapshot } from "../core/types.gen";
import { buildSession, leaves, type Hints, type ParseSession } from "../model/parse";
import { useDownloads } from "./tasks";
import { useUi, type SortState, type ViewMode } from "./ui";
import { tr } from "../i18n";

/** "加载全部"一次最多加载的页数（与 CLI 的默认上限一致） */
export const LOAD_ALL_CAP = 50;

interface ParseState {
  sessions: ParseSession[];
  /** 当前标签页；空串表示正在看新标签页 */
  activeId: string;
  /** 打开新标签页之前看的标签页：关掉新标签页时回到它 */
  lastActiveId: string;
  view: Record<string, ViewMode>;
  selection: Record<string, Set<string>>;
  /** 各标签页的筛选词 */
  query: Record<string, string>;
  /** 各标签页的列表视图按哪一列排序 */
  sort: Record<string, SortState>;
  /** 收起的来源、分组、多P稿件（节点 ID 在所有会话里不重复） */
  collapsed: Set<string>;
  /**
   * 分页来源当前看的页（按来源 ID；来源 ID 在所有会话里不重复）。没有记录时看已加载的最小页码；
   * 0 表示把已加载的各页连在一起看（"加载全部"之后）。只影响显示，勾选跨页保留
   */
  page: Record<string, number>;
  /** 还没有任何结果、正在解析的标签页（显示骨架屏） */
  loadingIds: Set<string>;
  /** 新建会话失败等不属于某个来源的错误 */
  lastError: string | null;
  init: () => void;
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
  /** 解析链接：text 可以是多行，一行一个链接，放在同一个新标签页里；target_only 只要链接指向的稿件，不展开所在的合集 */
  openUrl: (text: string, policy?: ExpandPolicy) => Promise<{ sessionId: string; op: string } | undefined>;
  /** 等操作结束，并把结果读进视图；操作失败或被取消时抛出 core 的错误 */
  settle: (sessionId: string, op: string) => Promise<ParseSession | undefined>;
  /** 解析完成后要弹出下载选项的标签页（剪贴板识别用） */
  optionsFor: string | null;
  setOptionsFor: (sessionId: string | null) => void;
  /** 翻到分页来源的第 n 页（还没加载时让 core 加载它）；0 = 连起来看已加载的全部页 */
  goPage: (sessionId: string, sourceId: string, n: number) => Promise<void>;
  /** 加载分页来源的全部页（上限 LOAD_ALL_CAP 页） */
  loadAll: (sessionId: string, sourceId: string) => Promise<void>;
  /** 加载分页来源的第 from 到 to 页（一次最多 LOAD_ALL_CAP 页），已加载的页跳过；返回操作 ID */
  loadRange: (sessionId: string, sourceId: string, from: number, to: number) => Promise<string>;
  /** 正在连续加载的来源 → 操作 ID（取消用） */
  loadOps: Record<string, string>;
  /** 重新解析一个来源（失败或风控暂停后） */
  retrySource: (sessionId: string, sourceId: string) => Promise<void>;
  /** 读取互动视频的剧情分支，读完（或取消）才返回；读到的节点随时出现 */
  exploreInteractive: (sessionId: string, sourceId: string) => Promise<void>;
  /** 取消进行中的操作；已经结束的不算错误 */
  cancelOperation: (operationId: string) => Promise<void>;
  /**
   * 建任务前的准备：还没展开的条目（收藏夹里的稿件等）先让 core 二次解析（`parse.resolve_nodes`），
   * 展开成多P的换成它的分P。返回最终要建任务的节点（W21-c：展开由调用方编排）。
   */
  prepareDownload: (sessionId: string, ids: string[]) => Promise<string[]>;
  clearError: () => void;
}

// ---- 不放进 store 的内部状态 ----
const snaps = new Map<string, SessionSnapshot>();
/** 进行中的操作 → 所属会话 */
const pendingOps = new Map<string, string>();
/** 最近结束的操作：结束事件可能先于命令的返回到达，之后就不能再记成"进行中" */
const finishedOps = new Set<string>();
/** 本次新解析、还没记进"最近解析"的来源 */
const freshSources = new Set<string>();
/** 已经按 core 的建议设过默认勾选的来源；批量解析时各来源先后读完，分别勾选 */
const selInit = new Set<string>();
/** 重启后恢复的会话：不再改勾选 */
const restored = new Set<string>();
/** 正在读取剧情分支的来源：读完后按 core 的建议勾选读到的节点 */
const exploreInit = new Set<string>();
const refreshTimers = new Map<string, ReturnType<typeof setTimeout>>();
let progress = new Map<string, number>();
let started = false;

const hints = (): Hints => ({ progress });

function isLoading(snap: SessionSnapshot | undefined, sessionId: string): boolean {
  if (!snap) return true;
  if (snap.nodes.length) return false;
  const busy = snap.sources.some((s) => s.state === "pending" || s.state === "loading");
  return busy || [...pendingOps.values()].includes(sessionId);
}

/** 下载中、合并入库中任务的进度，取到 1%，避免每个进度事件都重建视图 */
function progressOf(): Map<string, number> {
  const m = new Map<string, number>();
  for (const t of useDownloads.getState().tasks) {
    if (t.status === "downloading") m.set(t.id, Math.round(t.progress * 100) / 100);
    else if (t.status === "merging") m.set(t.id, 1);
  }
  return m;
}

export const useParse = create<ParseState>((set, get) => {
  /** 用最新的快照与提示重建一个会话的视图模型 */
  const rebuild = (sessionId: string) => {
    const snap = snaps.get(sessionId);
    if (!snap) return;
    const view = buildSession(snap, hints());
    const s = get();
    const loadingIds = new Set(s.loadingIds);
    if (isLoading(snap, sessionId)) loadingIds.add(sessionId);
    else loadingIds.delete(sessionId);
    const patch: Partial<ParseState> = {
      sessions: s.sessions.map((x) => (x.id === sessionId ? view : x)),
      loadingIds,
    };
    // 来源第一次有结果时，按 core 的建议设默认勾选（目标条目；没有目标时是 core 的默认策略）
    // 剧情分支要等读完，否则只勾选到先出现的几个节点
    const ready = view.sources.filter((src) => src.suggested.length && src.interactive?.status !== "exploring");
    const fresh = restored.has(sessionId) ? [] : ready.filter((src) => !selInit.has(src.id));
    if (fresh.length) {
      fresh.forEach((src) => selInit.add(src.id));
      patch.selection = { ...s.selection, [sessionId]: new Set([...(s.selection[sessionId] ?? []), ...fresh.flatMap((src) => src.suggested)]) };
    }
    const explored = ready.filter((src) => exploreInit.delete(src.id));
    if (explored.length) {
      const cur = patch.selection?.[sessionId] ?? s.selection[sessionId] ?? [];
      patch.selection = { ...s.selection, [sessionId]: new Set([...cur, ...explored.flatMap((src) => src.suggested)]) };
    }
    set(patch);
  };

  const recordRecent = (snap: SessionSnapshot) => {
    for (const src of snap.sources) {
      if (!freshSources.has(src.source_id) || src.state !== "loaded") continue;
      freshSources.delete(src.source_id);
      useUi.getState().addRecentParse({ title: src.title || src.input, kind: src.link_kind ?? null, url: src.input, time: Date.now() });
    }
  };

  const refresh = async (sessionId: string) => {
    refreshTimers.delete(sessionId);
    if (!get().sessions.some((x) => x.id === sessionId)) return;
    try {
      const snap = await parseApi.snapshot(sessionId, "tree");
      snaps.set(sessionId, snap);
      recordRecent(snap);
      rebuild(sessionId);
    } catch (e) {
      console.warn("读取解析结果失败", e);
      set({ lastError: errorText(e) });
    }
  };

  /** 同一会话的多个事件合并成一次快照读取 */
  const scheduleRefresh = (sessionId: string, delay = 80) => {
    if (refreshTimers.has(sessionId)) return;
    refreshTimers.set(sessionId, setTimeout(() => void refresh(sessionId), delay));
  };

  const onSessionEvent = (_: unknown, ev: CoreEvent) => {
    const sid = ev.scope.session_id;
    if (sid && get().sessions.some((x) => x.id === sid)) scheduleRefresh(sid);
  };

  const addTab = (sessionId: string, activate: boolean) => {
    set((s) => ({
      sessions: s.sessions.some((x) => x.id === sessionId) ? s.sessions : [...s.sessions, { id: sessionId, title: tr`正在解析…`, dormant: false, sources: [] }],
      view: { ...s.view, [sessionId]: s.view[sessionId] ?? useUi.getState().defaultView },
      loadingIds: new Set(s.loadingIds).add(sessionId),
      ...(activate ? { activeId: sessionId, lastActiveId: s.activeId || s.lastActiveId } : {}),
    }));
  };

  /** 记下来源正在连续加载，翻页条据此显示进度与取消 */
  const trackLoad = (sessionId: string, sourceId: string, op: string) => {
    if (!finishedOps.has(op)) {
      pendingOps.set(op, sessionId);
      set((s) => ({ loadOps: { ...s.loadOps, [sourceId]: op } }));
    }
    scheduleRefresh(sessionId, 0);
  };

  const forget = (ids: string[]) => {
    for (const id of ids) {
      snaps.get(id)?.sources.forEach((src) => selInit.delete(src.source_id));
      snaps.delete(id);
      restored.delete(id);
      clearTimeout(refreshTimers.get(id));
      refreshTimers.delete(id);
      for (const [op, sid] of pendingOps) if (sid === id) pendingOps.delete(op);
      void parseApi.closeSession(id).catch((e) => console.warn("关闭会话失败", e));
    }
  };

  return {
    sessions: [],
    activeId: "",
    lastActiveId: "",
    view: {},
    selection: {},
    query: {},
    sort: {},
    collapsed: new Set(),
    page: {},
    loadOps: {},
    loadingIds: new Set(),
    lastError: null,
    optionsFor: null,
    setOptionsFor: (optionsFor) => set({ optionsFor }),
    settle: async (sessionId, op) => {
      // 结束事件可能已经到了
      if (!finishedOps.has(op)) await waitOperation(op);
      await refresh(sessionId);
      return get().sessions.find((x) => x.id === sessionId);
    },
    init: () => {
      if (started) return;
      started = true;
      for (const kind of [
        "parse.source_added",
        "parse.source_state_changed",
        "parse.nodes_appended",
        "parse.nodes_updated",
        "parse.pagination_changed",
        "parse.target_located",
        "parse.target_pending",
        "parse.target_unresolvable",
        "parse.session_dormant",
      ] as const)
        onEvent(kind, onSessionEvent);
      onEvent("operation.finished", ({ operation_id }, ev) => {
        const sid = pendingOps.get(operation_id) ?? ev.scope.session_id;
        pendingOps.delete(operation_id);
        finishedOps.add(operation_id);
        if (finishedOps.size > 50) finishedOps.delete(finishedOps.values().next().value!);
        set((s) => {
          const left = Object.entries(s.loadOps).filter(([, op]) => op !== operation_id);
          return left.length < Object.keys(s.loadOps).length ? { loadOps: Object.fromEntries(left) } : {};
        });
        if (sid && get().sessions.some((x) => x.id === sid)) scheduleRefresh(sid, 0);
      });
      onEvent("parse.session_closed", (_, ev) => {
        const sid = ev.scope.session_id;
        if (sid && get().sessions.some((x) => x.id === sid)) get().closeTabs([sid]);
      });
      onEvent("system.resync", () => get().sessions.forEach((x) => scheduleRefresh(x.id, 0)));

      // 下载进度变化：只重建有对应条目的标签页
      useDownloads.subscribe((st, prev) => {
        if (st.tasks === prev.tasks) return;
        const last = progress;
        progress = progressOf();
        const changed = (id?: string) => !!id && progress.get(id) !== last.get(id);
        for (const view of get().sessions) if ([...leaves(view)].some((it) => changed(it.taskId))) rebuild(view.id);
      });
      progress = progressOf();
      // 启动时 core 已按"恢复上次的解析会话"设置还原了会话（休眠状态），这里把它们列成标签页
      void parseApi
        .listSessions()
        .then((list) => {
          for (const s of list) {
            addTab(s.session_id, false);
            restored.add(s.session_id);
            void refresh(s.session_id);
          }
          if (list.length && !get().activeId) set({ activeId: list[0].session_id });
        })
        .catch((e) => console.warn("读取解析会话失败", e));
    },
    setActive: (activeId) => set((s) => ({ activeId, lastActiveId: s.activeId || s.lastActiveId })),
    closeNewTab: () =>
      set((s) => {
        const back = s.sessions.find((x) => x.id === s.lastActiveId) ?? s.sessions.at(-1);
        return back ? { activeId: back.id } : {};
      }),
    close: (id) => get().closeTabs([id]),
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
    closeTabs: (ids) => {
      const gone = new Set(ids);
      set((s) => {
        const sessions = s.sessions.filter((x) => !gone.has(x.id));
        let activeId = s.activeId;
        if (gone.has(activeId)) {
          const i = s.sessions.findIndex((x) => x.id === activeId);
          const before = s.sessions.slice(0, i).reverse().find((x) => !gone.has(x.id));
          activeId = (before ?? sessions[0])?.id ?? "";
        }
        const loadingIds = new Set([...s.loadingIds].filter((x) => !gone.has(x)));
        return { sessions, activeId, loadingIds };
      });
      forget(ids);
    },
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
    openUrl: async (text, policy = "natural") => {
      const inputs = text
        .split(/\r?\n/)
        .map((x) => x.trim())
        .filter(Boolean);
      if (!inputs.length) return undefined;
      try {
        const sid = await parseApi.openSession(null, policy);
        addTab(sid, true);
        const res = await parseApi.addSources(sid, inputs);
        pendingOps.set(res.operation_id, sid);
        res.source_ids.forEach((x) => freshSources.add(x));
        scheduleRefresh(sid, 0);
        return { sessionId: sid, op: res.operation_id };
      } catch (e) {
        set({ lastError: errorText(e) });
        throw e;
      }
    },
    goPage: async (sessionId, sourceId, n) => {
      const src = get().sessions.find((x) => x.id === sessionId)?.sources.find((x) => x.id === sourceId);
      if (!src) return;
      set((s) => ({ page: { ...s.page, [sourceId]: n } }));
      if (n <= 0 || src.loadedPages.includes(n)) return;
      const op = await parseApi.loadPage(sessionId, sourceId, n);
      pendingOps.set(op, sessionId);
      scheduleRefresh(sessionId, 0);
    },
    loadAll: async (sessionId, sourceId) => {
      set((s) => ({ page: { ...s.page, [sourceId]: 0 } }));
      trackLoad(sessionId, sourceId, await parseApi.loadAll(sessionId, sourceId, LOAD_ALL_CAP));
    },
    loadRange: async (sessionId, sourceId, from, to) => {
      // 加载的几页连在一起看
      set((s) => ({ page: { ...s.page, [sourceId]: 0 } }));
      const op = await parseApi.loadRange(sessionId, sourceId, from, Math.min(to, from + LOAD_ALL_CAP - 1));
      trackLoad(sessionId, sourceId, op);
      return op;
    },
    retrySource: async (sessionId, sourceId) => {
      const op = await parseApi.refresh(sessionId, sourceId);
      pendingOps.set(op, sessionId);
      scheduleRefresh(sessionId, 0);
    },
    exploreInteractive: async (sessionId, sourceId) => {
      const it = get().sessions.find((x) => x.id === sessionId)?.sources.find((x) => x.id === sourceId)?.interactive;
      if (!it) return;
      const op = await parseApi.exploreInteractive(sessionId, it.nodeId);
      exploreInit.add(sourceId);
      pendingOps.set(op, sessionId);
      scheduleRefresh(sessionId, 0);
      await waitOperation(op);
    },
    cancelOperation: async (operationId) => {
      await parseApi.cancelOperation(operationId);
    },
    prepareDownload: async (sessionId, ids) => {
      const view = get().sessions.find((x) => x.id === sessionId);
      if (!view) return ids;
      const pending = [...leaves(view)].filter((i) => i.unresolved && ids.includes(i.id)).map((i) => i.id);
      if (pending.length) {
        const op = await parseApi.resolveNodes(sessionId, pending);
        pendingOps.set(op, sessionId);
        await waitOperation(op);
        await refresh(sessionId);
      }
      // 展开后，原来的节点变成多P稿件（带分P）或仍是条目；之前已经展开过的（例如在下载选项里预览过）同样换成分P
      const after = get().sessions.find((x) => x.id === sessionId);
      if (!after) return ids;
      const parts = new Map<string, string[]>();
      for (const src of after.sources) for (const g of src.groups) for (const it of g.items) if (it.parts) parts.set(it.id, it.parts.map((p) => p.id));
      return ids.flatMap((id) => parts.get(id) ?? [id]);
    },
    clearError: () => set({ lastError: null }),
  };
});
