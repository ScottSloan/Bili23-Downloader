/**
 * 宿主与账号的状态：core 是否启动成功、任务服务是否在运行（引擎锁）、是否风控暂停、登录状态、版本。
 * 启动时取一次，之后由 `auth.state_changed`、`notice` 事件与定时刷新（宿主状态没有事件）更新。
 */
import { create } from "zustand";
import { login, system, task } from "../core/api";
import { onEvent } from "../core/events";
import type { AppStatus, AuthStatus, VersionInfo } from "../core/types.gen";
import { errorText } from "../core/errors";
import { useDownloads } from "./tasks";

interface AppState {
  ready: boolean;
  status: AppStatus | null;
  auth: AuthStatus | null;
  version: VersionInfo | null;
  init: () => Promise<void>;
  refreshStatus: () => Promise<void>;
  refreshAuth: () => Promise<void>;
  /** 任务服务启动失败后重试；成功时重读任务列表 */
  retryTaskService: () => Promise<void>;
  /** 风控暂停后用户点“继续”：`task.run` 放开派发并清除暂停 */
  resume: () => Promise<void>;
  logout: () => Promise<void>;
}

const STATUS_POLL_MS = 3000;
let started = false;

export const useApp = create<AppState>((set, get) => ({
  ready: false,
  status: null,
  auth: null,
  version: null,
  init: async () => {
    if (started) return;
    started = true;
    onEvent("auth.state_changed", ({ status }) => set({ auth: status }));
    onEvent("notice", () => void get().refreshStatus());
    await get().refreshStatus();
    if (!get().status?.start_error) {
      const [auth, version] = await Promise.allSettled([login.status(), system.version()]);
      set({
        auth: auth.status === "fulfilled" ? auth.value : null,
        version: version.status === "fulfilled" ? version.value : null,
      });
      if (auth.status === "rejected") console.warn("读取登录状态失败", errorText(auth.reason));
    }
    set({ ready: true });
    // 任务服务启动、风控暂停没有专门的事件：启动阶段与暂停期间定时刷新
    setInterval(() => {
      const s = get().status;
      if (s && (s.engine === "starting" || s.risk_paused)) void get().refreshStatus();
    }, STATUS_POLL_MS);
  },
  refreshStatus: async () => {
    try {
      const starting = get().status?.engine === "starting";
      const status = await system.status();
      set({ status });
      // 可能刚从 `bili23 mcp` 手里接过下载，启动阶段读到的任务已经过时
      if (starting && status.engine === "running") await useDownloads.getState().reload();
    } catch (e) {
      console.warn("读取宿主状态失败", errorText(e));
    }
  },
  refreshAuth: async () => set({ auth: await login.status() }),
  retryTaskService: async () => {
    const status = await system.startTaskService();
    set({ status });
    if (status.engine === "running") await useDownloads.getState().reload();
  },
  resume: async () => {
    await task.run();
    await get().refreshStatus();
  },
  logout: async () => {
    await login.logout();
    await get().refreshAuth();
  },
}));

/** 是否已登录。 */
export const useLoggedIn = () => useApp((s) => s.auth?.logged_in ?? false);
