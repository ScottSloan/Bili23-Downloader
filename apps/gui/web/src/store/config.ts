/**
 * core 的配置（`config.*`）：设置页与下载选项读它、改它。写入一律经 core 校验（ADR-008），
 * 失败时恢复原值并把错误交给调用方提示；需要重启才生效的修改记下来，在设置页顶部提示。
 *
 * 配置的结构由 core 的 `config.schema` 描述，但 `bili23-store::Config` 不在 domain 的 DTO 里，前端拿不到生成的类型，
 * 所以下面只按点分键读写（见 docs/phases/P5-backend-gaps.md）。
 */
import { create } from "zustand";
import { config } from "../core/api";
import { onEvent } from "../core/events";

type Json = unknown;

interface ConfigState {
  values: Record<string, Json> | null;
  /** 有修改需要重启程序才生效 */
  restartRequired: boolean;
  load: () => Promise<void>;
  /** 写一个点分键；失败时抛出 core 的错误，界面上的值恢复原样 */
  set: (key: string, value: Json) => Promise<void>;
  reset: (key?: string) => Promise<void>;
}

function getPath(obj: Json, key: string): Json {
  return key.split(".").reduce<Json>((n, seg) => (n && typeof n === "object" ? (n as Record<string, Json>)[seg] : undefined), obj);
}

function setPath(obj: Record<string, Json>, key: string, value: Json): Record<string, Json> {
  const [head, ...rest] = key.split(".");
  const copy = { ...obj };
  copy[head] = rest.length ? setPath((obj[head] as Record<string, Json>) ?? {}, rest.join("."), value) : value;
  return copy;
}

let subscribed = false;

export const useConfig = create<ConfigState>((set, get) => ({
  values: null,
  restartRequired: false,
  load: async () => {
    if (!subscribed) {
      subscribed = true;
      onEvent("config.changed", () => void get().load());
    }
    set({ values: await config.get<Record<string, Json>>() });
  },
  set: async (key, value) => {
    const before = get().values;
    if (before) set({ values: setPath(before, key, value) });
    try {
      const change = await config.set(key, value);
      const current = get().values;
      set({
        values: current ? setPath(current, change.key, change.value) : current,
        restartRequired: get().restartRequired || change.restart_required,
      });
    } catch (e) {
      set({ values: before });
      throw e;
    }
  },
  reset: async (key) => {
    const change = await config.reset(key);
    set({ restartRequired: get().restartRequired || change.restart_required });
    await get().load();
  },
}));

/** 读一个点分键（配置还没读进来时为 fallback）。 */
export function useConfigValue<T>(key: string, fallback: T): T {
  return useConfig((s) => {
    const v = s.values ? getPath(s.values, key) : undefined;
    return (v === undefined || v === null ? fallback : v) as T;
  });
}

/** 读一个可选的点分键（`null` 与缺省都视为未设置）。 */
export function useConfigOptional<T>(key: string): T | null {
  return useConfig((s) => {
    const v = s.values ? getPath(s.values, key) : undefined;
    return (v ?? null) as T | null;
  });
}
