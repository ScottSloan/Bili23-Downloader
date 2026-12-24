/**
 * 媒体库（草案 03）：作品列表与媒体库文件夹（根目录），来自 core 的 `library.works` / `library.roots`。
 * 归并、搜索、筛选、排序都在 core，前端按看到的位置一页一页取；之后跟着 `library.*` 事件重读。
 *
 * 检查文件、刷新元数据、收编、查找移走的文件是 core 的异步操作：进度来自 `operation.progress`，
 * 结果在 `operation.finished` 里。同一时间只在界面上显示一项。
 */
import { create } from "zustand";
import { library as libApi, parse as parseApi } from "../core/api";
import { onEvent, waitOperation } from "../core/events";
import type {
  AdoptReport,
  CheckScope,
  FindMovedReport,
  LibraryWork,
  LibraryWorksQuery,
  MediaItemId,
  RefreshReport,
  RootView,
  WorkCounts,
} from "../core/types.gen";
import { tr } from "../i18n";
import { useUi } from "./ui";

/** 每次向 core 取几部作品 */
export const PAGE = 120;

export type LibraryFilter = Pick<LibraryWorksQuery, "flat" | "content_kind" | "status" | "sort" | "reverse" | "text">;
export type LibraryOpKind = "check" | "refresh" | "adopt" | "find";

/** 正在进行的操作 */
export interface LibraryOp {
  kind: LibraryOpKind;
  id: string | null;
  done: number;
  total: number;
  cancelling: boolean;
}

/**
 * 勾选的作品。列表是一页一页取的，全选时前端不知道全部 ID，所以记成"全部，除了这些"。
 * `ids` 在 `all` 为假时是勾选的，为真时是去掉的。
 */
export interface Selection {
  all: boolean;
  ids: ReadonlySet<string>;
}

export const NO_SELECTION: Selection = { all: false, ids: new Set() };

export const isSelected = (sel: Selection, id: string) => sel.all !== sel.ids.has(id);
export const selectedCount = (sel: Selection, total: number) => (sel.all ? Math.max(0, total - sel.ids.size) : sel.ids.size);

interface LibraryState {
  query: LibraryFilter;
  /** 当前条件下的作品，还没有取到的位置是 undefined */
  works: (LibraryWork | undefined)[];
  counts: WorkCounts;
  /** 整个媒体库的条目数（不受筛选影响） */
  libraryItems: number;
  roots: RootView[];
  loaded: boolean;
  loadError: unknown;
  /** 刚换了条件、新结果还没有到：显示的仍是旧列表，这时不能勾选 */
  switching: boolean;
  op: LibraryOp | null;
  selection: Selection;
  /** 每次重读后加一：打开着的作品详情跟着重读 */
  revision: number;
  /** 进入媒体库页时调用：第一次读取列表，每次都看各文件夹是否接入 */
  enter: () => void;
  setQuery: (patch: Partial<LibraryFilter>) => void;
  /** 界面上看得到 from～to（含）这些位置：缺的取回来 */
  show: (from: number, to: number) => void;
  reload: () => Promise<void>;
  toggle: (ids: string[], on: boolean) => void;
  selectAll: () => void;
  clearSelection: () => void;
  /** 勾选的作品里的全部条目 */
  selectedItems: () => Promise<MediaItemId[]>;
  /** 检查文件是否还在（等到 core 的检查结束） */
  check: (scope: CheckScope) => Promise<void>;
  /** 更新标题、封面、简介等信息 */
  refresh: (scope: CheckScope) => Promise<RefreshReport>;
  /** 在 dir 里查找移走的文件 */
  findMoved: (scope: CheckScope, dir: string) => Promise<FindMovedReport>;
  /** 把一个文件夹里已有的下载收编进媒体库 */
  adopt: (dir: string) => Promise<AdoptReport>;
  cancelOp: () => Promise<void>;
}

const NO_COUNTS: WorkCounts = { all: 0, complete: 0, partial: 0, missing: 0, unreachable: 0 };

let started = false;
let reloadTimer: ReturnType<typeof setTimeout> | null = null;
/** 条件或数据每变一次加一；晚到的旧结果据此丢弃 */
let generation = 0;
/** 这一代里已经在取的页 */
let loading = new Set<number>();
/** 正在从头读取：这期间不单独取页，否则取回来的会被整个换掉，又以为已经取过 */
let restarting = false;
let visible: [number, number] = [0, PAGE - 1];

export const useLibrary = create<LibraryState>((set, get) => {
  /** 事件常常成批到达：合并成一次重读 */
  const scheduleReload = () => {
    reloadTimer ??= setTimeout(() => {
      reloadTimer = null;
      void get().reload();
    }, 300);
  };

  const fetchPage = async (page: number, gen: number) => {
    loading.add(page);
    const r = await libApi.works({ ...get().query, offset: page * PAGE, limit: PAGE });
    if (gen !== generation) return;
    set((s) => {
      const works = s.works.length === r.total ? [...s.works] : Array.from({ length: r.total }, (_, i) => s.works[i]);
      r.works.forEach((w, i) => (works[page * PAGE + i] = w));
      return { works, counts: r.counts, libraryItems: r.library_items };
    });
  };

  const pagesOf = ([from, to]: [number, number]) => {
    const out: number[] = [];
    for (let p = Math.floor(from / PAGE); p <= Math.floor(to / PAGE); p++) out.push(p);
    return out;
  };

  /** 从头取一遍看得到的部分。`keep`：数据刷新，新结果到来之前仍显示旧的；换条件时不保留 */
  const restart = async (keep: boolean) => {
    const gen = ++generation;
    loading = new Set();
    restarting = true;
    if (!keep) visible = [0, PAGE - 1];
    const { query } = get();
    const pages = pagesOf(visible);
    const roots = libApi.roots();
    // 列表先失败时不再等它，它自己的错误不另外报告
    roots.catch(() => undefined);
    try {
      const first = await Promise.all(pages.map((p) => libApi.works({ ...query, offset: p * PAGE, limit: PAGE })));
      // 勾选着的作品可能刚被移除，或者状态变了、不再符合筛选条件
      const asked = get().switching ? [] : [...get().selection.ids];
      const listed = new Set(asked.length ? await libApi.stillListed(query, asked) : []);
      if (gen !== generation) return;
      const gone = new Set(asked.filter((id) => !listed.has(id)));
      const head = first[0];
      const works = Array.from<LibraryWork | undefined>({ length: head.total });
      first.forEach((r, i) => r.works.forEach((w, k) => (works[pages[i] * PAGE + k] = w)));
      restarting = false;
      loading = new Set(pages);
      set((s) => ({
        works,
        counts: head.counts,
        libraryItems: head.library_items,
        loaded: true,
        loadError: null,
        switching: false,
        selection: gone.size ? { all: s.selection.all, ids: new Set([...s.selection.ids].filter((id) => !gone.has(id))) } : s.selection,
        revision: s.revision + 1,
      }));
      // 等结果的时候可能已经滚到别处
      get().show(...visible);
      const r = await roots;
      if (gen === generation) set({ roots: r });
    } catch (e) {
      if (gen !== generation) return;
      restarting = false;
      set({ loaded: true, loadError: e });
    }
  };

  /** 同一时间只有一项操作：入口在进行中时是禁用的；选文件夹、确认的时候别的操作开始了，就不再开始这一项 */
  const runOp = async <T>(kind: LibraryOpKind, start: () => Promise<string>): Promise<T> => {
    if (get().op) throw new Error(tr`另一项操作正在进行，请等它结束后再试`);
    const mine: LibraryOp = { kind, id: null, done: 0, total: 0, cancelling: false };
    set({ op: mine });
    try {
      const id = await start();
      set({ op: { ...mine, id } });
      return (await waitOperation(id)) as T;
    } finally {
      set({ op: null });
      void get().reload();
    }
  };

  return {
    query: { flat: false, content_kind: null, status: null, sort: "added", reverse: false, text: null },
    works: [],
    counts: NO_COUNTS,
    libraryItems: 0,
    roots: [],
    loaded: false,
    loadError: null,
    switching: false,
    op: null,
    selection: NO_SELECTION,
    revision: 0,
    enter: () => {
      // 接入情况有变化时由事件重读列表；磁盘只是接在了别的盘符时没有事件，这里重读文件夹
      void libApi
        .checkRoots()
        .then(() => libApi.roots())
        .then((roots) => set({ roots }))
        .catch(() => undefined);
      if (started) return;
      started = true;
      const { flat, sort, reverse } = useUi.getState().libraryView;
      set((s) => ({ query: { ...s.query, flat, sort, reverse } }));
      onEvent("library.item_changed", scheduleReload);
      onEvent("library.file_state_changed", scheduleReload);
      onEvent("library.root_reachability_changed", scheduleReload);
      // 任务完成后会登记到媒体库
      onEvent("task.queue_drained", scheduleReload);
      onEvent("system.resync", scheduleReload);
      onEvent("operation.progress", (p, e) => {
        const { op } = get();
        if (op?.id && e.scope.operation_id === op.id) set({ op: { ...op, done: p.done, total: p.total } });
      });
      void get().reload();
    },
    setQuery: (patch) => {
      set((s) => ({ query: { ...s.query, ...patch }, selection: NO_SELECTION, switching: true }));
      void restart(false);
    },
    show: (from, to) => {
      visible = [from, to];
      // 从头读取结束时会按这时看得到的位置再取一次
      if (restarting) return;
      const { works } = get();
      if (!works.length) return;
      const gen = generation;
      for (const p of pagesOf([from, Math.min(to, works.length - 1)])) {
        if (loading.has(p)) continue;
        void fetchPage(p, gen).catch((e: unknown) => {
          loading.delete(p);
          if (gen === generation) set({ loadError: e });
        });
      }
    },
    reload: () => restart(true),
    toggle: (ids, on) =>
      set((s) => {
        if (s.switching) return s;
        const next = new Set(s.selection.ids);
        for (const id of ids) {
          if (on === s.selection.all) next.delete(id);
          else next.add(id);
        }
        return { selection: { all: s.selection.all, ids: next } };
      }),
    selectAll: () => set((s) => (s.switching ? s : { selection: { all: true, ids: new Set() } })),
    clearSelection: () => set({ selection: NO_SELECTION }),
    selectedItems: async () => {
      const { selection, query } = get();
      const some = selection.ids.size ? await libApi.select({ select: "works", work_ids: [...selection.ids] }) : [];
      if (!selection.all) return some;
      const drop = new Set(some);
      return (await libApi.select({ select: "query", query })).filter((id) => !drop.has(id));
    },
    check: (scope) => runOp("check", () => libApi.check(scope, true)),
    refresh: (scope) => runOp("refresh", () => libApi.refresh(scope)),
    findMoved: (scope, dir) => runOp("find", () => libApi.findMoved(scope, dir)),
    adopt: (dir) => runOp("adopt", () => libApi.adopt(dir)),
    cancelOp: async () => {
      const { op } = get();
      if (!op?.id) return;
      set({ op: { ...op, cancelling: true } });
      await parseApi.cancelOperation(op.id);
    },
  };
});
