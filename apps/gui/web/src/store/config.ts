/**
 * core 的配置（`config.*`）：设置页与下载选项读它、改它。写入一律经 core 校验（ADR-008），
 * 失败时恢复原值并把错误交给调用方提示；需要重启才生效的修改记下来，在设置页顶部提示。
 *
 * 配置的结构由 core 的 `config.schema` 描述，但 `bili23-store::Config` 不在 domain 的 DTO 里，前端拿不到生成的类型，
 * 所以下面只按点分键读写（见 docs/phases/P5-backend-gaps.md）。
 */
import { useEffect, useState } from "react";
import { create } from "zustand";
import { config, system, task } from "../core/api";
import { currentLang } from "../i18n";
import { onEvent } from "../core/events";
import type { ConfigImport } from "../core/types.gen";

type Json = unknown;

interface ConfigState {
  values: Record<string, Json> | null;
  /** 有修改需要重启程序才生效 */
  restartRequired: boolean;
  load: () => Promise<void>;
  /** 写一个点分键；失败时抛出 core 的错误，界面上的值恢复原样 */
  set: (key: string, value: Json) => Promise<void>;
  reset: (key?: string) => Promise<void>;
  /** 用导出的 TOML 文本替换整份配置；失败时抛出 core 的错误，现有配置不变 */
  import: (text: string) => Promise<ConfigImport>;
  /** 存或清除（null）代理密码 */
  setProxyPassword: (password: string | null) => Promise<void>;
}

/** 整份配置换掉之后，界面语言可能也变了：重新载入界面 */
async function languageChanged(): Promise<boolean> {
  if ((await system.status()).language === currentLang()) return false;
  location.reload();
  return true;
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
    if (!key && (await languageChanged())) return;
    set({ restartRequired: get().restartRequired || change.restart_required });
    await get().load();
  },
  import: async (text) => {
    const result = await config.import(text);
    await languageChanged();
    set({ restartRequired: get().restartRequired || result.restart_required });
    await get().load();
    return result;
  },
  setProxyPassword: async (password) => {
    await config.setProxyPassword(password);
    // 代理密码在启动时读取
    set({ restartRequired: true });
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

/**
 * 实际使用的默认保存位置：配置 `download.default_dir`，没有设置时是系统的"下载"文件夹
 * （由 core 的 `task.default_output_dir` 决定）。配置改了之后重新取；还没取到或取不到时为 null。
 */
export function useDefaultOutputDir(): string | null {
  const configured = useConfigOptional<string>("download.default_dir");
  const [dir, setDir] = useState<string | null>(configured);
  useEffect(() => {
    let alive = true;
    task
      .defaultOutputDir()
      .then((d) => alive && setDir(d))
      .catch(() => alive && setDir(configured));
    return () => {
      alive = false;
    };
  }, [configured]);
  return dir;
}
