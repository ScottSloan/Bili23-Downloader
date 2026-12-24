/**
 * core 事件（ADR-006 §4）：宿主把 core 的全部事件原样经 `core://event` 转发过来，这里按 `kind` 分发给订阅者。
 *
 * 事件封套（`EventEnvelope`）有 schema，但各事件的 `payload` 在 core 中是 `serde_json::Value`，没有导出 schema，
 * 所以下面的载荷类型是对照 core 源码（crates/app/src 中各 `publish` 调用）写的；core 补上载荷 schema 后应改为生成
 * （见 docs/phases/P5-backend-gaps.md）。
 */
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { CoreFailure, inTauri } from "./invoke";
import type {
  AuthStatus,
  CoreError,
  EventKind,
  NodeId,
  Notice,
  NoticeId,
  NodeView,
  OperationId,
  Scope,
  SourceId,
  SourceState,
  SourceSummary,
  TargetState,
  TaskProgress,
  TaskState,
  TaskTransition,
} from "./types.gen";

/** 事件封套。 */
export interface CoreEvent<P = unknown> {
  schema_version: number;
  seq: number;
  ts: string;
  scope: Scope;
  kind: EventKind;
  payload: P;
}

/** 扫码登录的状态（crates/api/src/auth.rs `QrState`）。 */
export type QrState = "waiting_scan" | "waiting_confirm" | "succeeded" | "expired" | "failed" | "cancelled";

/** 各事件的载荷（对照 crates/app/src）。 */
export interface EventPayloads {
  "parse.source_added": { source_id: SourceId; input: string };
  "parse.source_state_changed": { source_id: SourceId; state: SourceState; summary: SourceSummary; hints?: unknown };
  "parse.nodes_appended": { source_id: SourceId; page: number; nodes: NodeView[] };
  "parse.nodes_updated": { source_id: SourceId; node_ids: NodeId[]; nodes: NodeView[] };
  "parse.pagination_changed": {
    source_id: SourceId;
    loaded_pages: number[];
    total_pages: number | null;
    loaded_items: number;
    exhausted: boolean;
  };
  "parse.target_located": { source_id: SourceId; target: TargetState };
  "parse.target_pending": { source_id: SourceId; target: TargetState };
  "parse.target_unresolvable": { source_id: SourceId; target: TargetState };
  "parse.session_dormant": Record<string, never>;
  "parse.session_closed": Record<string, never>;
  "operation.progress": { done: number; total: number; unit: string; current?: string; stage?: string };
  "operation.finished": { operation_id: OperationId; ok: boolean; error?: CoreError; result?: unknown };
  "task.created": { items: TaskTransition[] };
  "task.state_changed": { items: TaskTransition[] };
  "task.progress": { items: TaskProgress[] };
  "task.removed": { ids: string[] };
  "task.counts_changed": { counts: Partial<Record<TaskState, number>> };
  "task.queue_drained": Record<string, never>;
  "auth.state_changed": { status: AuthStatus };
  "login.qr_state_changed": { login_id: string; state: QrState };
  notice: Notice;
  "notice.dismissed": { notice_ids: NoticeId[] };
  "system.update_available": Record<string, unknown>;
  "config.changed": { key?: string; value?: unknown; restart_required?: boolean };
  "system.resync": null;
  "library.item_changed": { item_ids: string[] };
  "library.file_state_changed": { file_ids: number[]; state: string };
  "library.root_reachability_changed": { root_id: number; reachable: boolean };
}

type Handler<K extends EventKind> = (payload: EventPayloads[K], event: CoreEvent<EventPayloads[K]>) => void;

const handlers = new Map<EventKind, Set<Handler<EventKind>>>();
let started: Promise<UnlistenFn> | null = null;

type Finished = EventPayloads["operation.finished"];
/** 最近结束的操作：很快做完的操作，结束事件可能比命令的返回先到，`waitOperation` 据此补上 */
const recentlyFinished = new Map<string, Finished>();
const KEEP_FINISHED = 64;

function ensureListening() {
  if (started || !inTauri) return;
  started = listen<CoreEvent>("core://event", ({ payload: event }) => {
    if (event.kind === "operation.finished") {
      const p = event.payload as Finished;
      recentlyFinished.set(p.operation_id, p);
      const oldest = recentlyFinished.keys().next();
      if (recentlyFinished.size > KEEP_FINISHED && !oldest.done) recentlyFinished.delete(oldest.value);
    }
    const set = handlers.get(event.kind);
    if (!set) return;
    for (const h of set) {
      try {
        h(event.payload as never, event as never);
      } catch (e) {
        console.error(`事件 ${event.kind} 的处理出错`, e);
      }
    }
  });
}

/**
 * 等一个异步操作（`OperationId`）结束：`operation.finished` 的 `ok` 为假时以 core 的错误拒绝。
 * 拿到 ID 之前就已经结束的也等得到，前提是发起之前已经开始监听事件（订阅过任何一种事件）。
 */
export function waitOperation(operationId: string): Promise<unknown> {
  return new Promise((resolve, reject) => {
    const settle = (p: Finished) => {
      if (p.ok) resolve(p.result);
      else reject(new CoreFailure(p.error ?? ({ code: "INTERNAL", message: "operation failed" } as unknown as CoreError)));
    };
    const past = recentlyFinished.get(operationId);
    if (past) return settle(past);
    const off = onEvent("operation.finished", (p) => {
      if (p.operation_id !== operationId) return;
      off();
      settle(p);
    });
  });
}

/** 订阅一种事件；返回取消订阅的函数。 */
export function onEvent<K extends EventKind>(kind: K, handler: Handler<K>): () => void {
  ensureListening();
  let set = handlers.get(kind);
  if (!set) {
    set = new Set();
    handlers.set(kind, set);
  }
  set.add(handler as unknown as Handler<EventKind>);
  return () => {
    set.delete(handler as unknown as Handler<EventKind>);
  };
}

/** MCP 端点的状态变了（宿主的事件，不经 core）；返回取消订阅的函数。 */
export function onMcpState(handler: () => void): () => void {
  if (!inTauri) return () => undefined;
  const off = listen("mcp://state", handler);
  return () => void off.then((f) => f());
}
