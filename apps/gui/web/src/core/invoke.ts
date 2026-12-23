/**
 * 调用 Tauri 宿主的命令（apps/gui/src-tauri/src/commands）。
 *
 * 宿主的命令失败时一律返回 core 的 `CoreError`；这里把它包成 `CoreFailure` 抛出，界面按错误码给出文案（errors.ts）。
 */
import { invoke } from "@tauri-apps/api/core";
import type { CoreError } from "./types.gen";
import { tr } from "../i18n";

/** core 返回的错误。`error.code` 是稳定的错误码（ADR-006 §6）。 */
export class CoreFailure extends Error {
  readonly error: CoreError;
  constructor(error: CoreError) {
    super(`${error.code}: ${error.dev_message}`);
    this.name = "CoreFailure";
    this.error = error;
  }
}

/** 是否是 core 的错误对象（命令失败时的返回值，或结果里带的 `error` 字段）。 */
export function isCoreError(v: unknown): v is CoreError {
  return typeof v === "object" && v !== null && "code" in v && "category" in v;
}

/** 当前是否运行在 Tauri 窗口中（纯浏览器打开 dev server 时为 false）。 */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** 调用一个命令；参数名与 DTO 一样用 snake_case。 */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) {
    throw new CoreFailure({
      code: "INTERNAL",
      category: "INTERNAL",
      retryable: false,
      context: {},
      dev_message: tr`请在 Tauri 窗口中运行（pnpm tauri dev），浏览器中没有 core`,
    });
  }
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    if (isCoreError(e)) throw new CoreFailure(e);
    throw new CoreFailure({
      code: "INTERNAL",
      category: "INTERNAL",
      retryable: false,
      context: {},
      dev_message: e instanceof Error ? e.message : String(e),
    });
  }
}
