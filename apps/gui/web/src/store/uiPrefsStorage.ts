/**
 * zustand `persist` 的存储：纯界面偏好写进数据目录下的 `ui.json`（ADR-008），经宿主的 `ui_prefs_*` 命令读写。
 * 不在 Tauri 窗口中（纯浏览器打开 dev server）时退回 localStorage，便于只调样式。
 *
 * `ui.json` 是一个 JSON 对象，每个持久化的 store 占一个键。写入做了合并与节流：拖动滑块等连续修改只写一次盘。
 */
import type { StateStorage } from "zustand/middleware";
import { uiPrefs } from "../core/api";
import { inTauri } from "../core/invoke";

let cache: Record<string, unknown> | null = null;
let loading: Promise<Record<string, unknown>> | null = null;
/** 已经读出来、交给 store 的键。读完之前 store 里是默认值，这时写回去会盖掉用户的偏好 */
const loaded = new Set<string>();
let timer: ReturnType<typeof setTimeout> | undefined;

async function all(): Promise<Record<string, unknown>> {
  if (cache) return cache;
  loading ??= uiPrefs
    .load()
    .then((v) => (cache = v ?? {}))
    .catch((e) => {
      console.warn("读取 ui.json 失败，使用默认界面偏好", e);
      return (cache = {});
    });
  return loading;
}

function scheduleWrite() {
  clearTimeout(timer);
  timer = setTimeout(() => {
    if (cache) uiPrefs.save(cache).catch((e) => console.warn("保存 ui.json 失败", e));
  }, 300);
}

/** 立即写盘（程序马上要退出时） */
export async function flushUiPrefs(): Promise<void> {
  if (!inTauri) return;
  const data = await all();
  clearTimeout(timer);
  await uiPrefs.save(data).catch((e) => console.warn("保存 ui.json 失败", e));
}

const tauriStorage: StateStorage = {
  getItem: async (name) => {
    const v = (await all())[name];
    loaded.add(name);
    return v === undefined ? null : JSON.stringify(v);
  },
  setItem: async (name, value) => {
    if (!loaded.has(name)) return;
    const data = await all();
    data[name] = JSON.parse(value) as unknown;
    scheduleWrite();
  },
  removeItem: async (name) => {
    const data = await all();
    delete data[name];
    scheduleWrite();
  },
};

export const uiPrefsStorage: StateStorage = inTauri ? tauriStorage : localStorage;
