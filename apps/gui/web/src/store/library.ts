/**
 * 媒体库（草案 03，L1）：条目列表与媒体库文件夹（根目录），来自 core 的 `library.list` / `library.roots`，
 * 之后跟着 `library.*` 事件刷新。文件检查、查找移走的文件、收编已有文件都是 core 的异步操作，结束时以
 * `operation.finished` 通知。
 *
 * L1 的条目是"一个来源键"（一集、一个分P），还没有作品层级、封面与 UP 主（L2 在 P6），见 docs/phases/P5-backend-gaps.md。
 */
import { create } from "zustand";
import { library as libApi } from "../core/api";
import { onEvent, waitOperation } from "../core/events";
import type { CheckScope, LibraryListItem, RootView } from "../core/types.gen";

const PAGE = 500;

interface LibraryState {
  items: LibraryListItem[];
  roots: RootView[];
  /** 事件报告为不可达的根目录（RootView 里没有可达性，P5 缺口） */
  unreachableRoots: Set<number>;
  loaded: boolean;
  loadError: unknown;
  /** 正在进行的文件检查 */
  checking: boolean;
  init: () => void;
  reload: () => Promise<void>;
  /** 检查文件是否还在（等到 core 的检查结束） */
  check: (scope: CheckScope) => Promise<void>;
  /** 在 dir 里查找移走的文件 */
  findMoved: (scope: CheckScope, dir: string) => Promise<void>;
  /** 把一个文件夹里已有的下载收编进媒体库 */
  adopt: (dir: string) => Promise<void>;
}

let started = false;
let reloadTimer: ReturnType<typeof setTimeout> | null = null;

export const useLibrary = create<LibraryState>((set, get) => {
  /** 事件常常成批到达：合并成一次重读 */
  const scheduleReload = () => {
    reloadTimer ??= setTimeout(() => {
      reloadTimer = null;
      void get().reload();
    }, 300);
  };
  const runOp = async (op: Promise<string>) => {
    await waitOperation(await op);
    await get().reload();
  };

  return {
    items: [],
    roots: [],
    unreachableRoots: new Set(),
    loaded: false,
    loadError: null,
    checking: false,
    init: () => {
      if (started) return;
      started = true;
      onEvent("library.item_changed", scheduleReload);
      onEvent("library.file_state_changed", scheduleReload);
      onEvent("library.root_reachability_changed", ({ root_id, reachable }) => {
        const next = new Set(get().unreachableRoots);
        if (reachable) next.delete(root_id);
        else next.add(root_id);
        set({ unreachableRoots: next });
        scheduleReload();
      });
      // 任务完成后会登记到媒体库
      onEvent("task.queue_drained", scheduleReload);
      onEvent("system.resync", scheduleReload);
      void get().reload();
    },
    reload: async () => {
      try {
        const items: LibraryListItem[] = [];
        let after: string | null = null;
        do {
          const page = await libApi.list({ limit: PAGE, after });
          items.push(...page.items);
          after = page.next ?? null;
        } while (after);
        const roots = await libApi.roots();
        set({ items, roots, loaded: true, loadError: null });
      } catch (e) {
        set({ loaded: true, loadError: e });
      }
    },
    check: async (scope) => {
      if (get().checking) return;
      set({ checking: true });
      try {
        await runOp(libApi.check(scope, true));
      } finally {
        set({ checking: false });
      }
    },
    findMoved: (scope, dir) => runOp(libApi.findMoved(scope, dir)),
    adopt: (dir) => runOp(libApi.adopt(dir)),
  };
});
