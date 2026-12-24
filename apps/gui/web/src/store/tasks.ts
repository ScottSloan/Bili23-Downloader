/**
 * 下载任务（core 的任务队列，ADR-006）：启动时分页读出全部任务，之后跟着 `task.*` 事件增量更新。
 * 进度事件已由 core 节流成批（每批一个事件），这里直接合并。
 */
import { create } from "zustand";
import { task as taskApi } from "../core/api";
import { onEvent } from "../core/events";
import type { ConflictDecision, TaskRejection, TaskState } from "../core/types.gen";
import { taskOf, withProgress, type Task } from "../model/task";

/** 一次读多少条；全部读完为止（任务通常在几千条以内） */
const PAGE = 500;

interface TasksState {
  /** 按加入时间倒序 */
  tasks: Task[];
  counts: Partial<Record<TaskState, number>>;
  loaded: boolean;
  /** 读任务列表失败时的错误（显示在下载页上） */
  loadError: unknown;
  init: () => void;
  reload: () => Promise<void>;
  pause: (ids: string[]) => Promise<TaskRejection[]>;
  resume: (ids: string[]) => Promise<TaskRejection[]>;
  retry: (ids: string[]) => Promise<TaskRejection[]>;
  cancel: (ids: string[]) => Promise<TaskRejection[]>;
  /** 合并失败的任务：不合并，直接保留已下载的视频和音频 */
  keepStreams: (ids: string[]) => Promise<TaskRejection[]>;
  remove: (ids: string[]) => Promise<TaskRejection[]>;
  resolveConflicts: (decisions: ConflictDecision[]) => Promise<TaskRejection[]>;
  /** 暂停全部正在下载、排队的任务 */
  pauseAll: () => Promise<TaskRejection[]>;
  /** 继续全部暂停的任务，重试失败的任务 */
  startAll: () => Promise<TaskRejection[]>;
}

let started = false;
/** 事件里提到、需要重新读的任务（合并到下一帧一起读） */
const dirty = new Set<string>();
let flushTimer: ReturnType<typeof setTimeout> | null = null;

function sortTasks(list: Task[]) {
  return list.sort((a, b) => b.createdAt - a.createdAt);
}

export const useDownloads = create<TasksState>((set, get) => {
  const upsert = (items: Task[]) => {
    if (!items.length) return;
    const map = new Map(get().tasks.map((t) => [t.id, t]));
    for (const t of items) {
      // 进度事件比摘要新：保留已知的速度
      const old = map.get(t.id);
      map.set(t.id, old && t.status === "downloading" ? { ...t, speed: old.speed } : t);
    }
    set({ tasks: sortTasks([...map.values()]) });
  };

  const flush = async () => {
    flushTimer = null;
    const ids = [...dirty];
    dirty.clear();
    const got = await Promise.all(ids.map((id) => taskApi.get(id).catch(() => null)));
    const gone = ids.filter((_, i) => !got[i]);
    upsert(got.flatMap((t) => (t ? [taskOf(t)] : [])));
    if (gone.length) set({ tasks: get().tasks.filter((t) => !gone.includes(t.id)) });
  };

  const markDirty = (ids: string[]) => {
    ids.forEach((id) => dirty.add(id));
    flushTimer ??= setTimeout(() => void flush(), 50);
  };

  return {
    tasks: [],
    counts: {},
    loaded: false,
    loadError: null,
    init: () => {
      if (started) return;
      started = true;
      onEvent("task.created", ({ items }) => markDirty(items.map((x) => x.id)));
      onEvent("task.state_changed", ({ items }) => markDirty(items.map((x) => x.id)));
      onEvent("task.progress", ({ items }) => {
        const byId = new Map(items.map((p) => [p.id, p]));
        set({ tasks: get().tasks.map((t) => (byId.has(t.id) ? withProgress(t, byId.get(t.id)!) : t)) });
      });
      onEvent("task.removed", ({ ids }) => {
        const gone = new Set(ids);
        set({ tasks: get().tasks.filter((t) => !gone.has(t.id)) });
      });
      onEvent("task.counts_changed", ({ counts }) => set({ counts }));
      // 事件流断开过：全部重读
      onEvent("system.resync", () => void get().reload());
      void get().reload();
    },
    reload: async () => {
      try {
        const all: Task[] = [];
        let after: string | null = null;
        do {
          const page = await taskApi.list({ limit: PAGE, after, sort: "created", descending: true });
          all.push(...page.items.map(taskOf));
          after = page.next ?? null;
        } while (after);
        const counts = await taskApi.counts();
        set({ tasks: sortTasks(all), counts, loaded: true, loadError: null });
      } catch (e) {
        set({ loaded: true, loadError: e });
      }
    },
    pause: (ids) => taskApi.pause(ids),
    resume: (ids) => taskApi.resume(ids),
    retry: (ids) => taskApi.retry(ids),
    cancel: (ids) => taskApi.cancel(ids),
    keepStreams: (ids) => taskApi.keepStreams(ids),
    remove: (ids) => taskApi.remove(ids),
    resolveConflicts: (decisions) => taskApi.resolveConflicts(decisions),
    pauseAll: () => {
      const ids = get().tasks.filter((t) => t.status === "downloading" || t.status === "queued").map((t) => t.id);
      return ids.length ? taskApi.pause(ids) : Promise.resolve([]);
    },
    startAll: async () => {
      const ts = get().tasks;
      const paused = ts.filter((t) => t.status === "paused").map((t) => t.id);
      const failed = ts.filter((t) => t.status === "failed").map((t) => t.id);
      const [a, b] = await Promise.all([paused.length ? taskApi.resume(paused) : [], failed.length ? taskApi.retry(failed) : []]);
      return [...a, ...b];
    },
  };
});
