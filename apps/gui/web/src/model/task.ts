/**
 * 下载页的任务视图模型：由 core 的 `TaskSummary`（`task.list` / `task.get`）与进度事件换算而来。
 *
 * core 的任务摘要还没有封面、UP 主、时长、来源标题这几项（见 docs/phases/P5-backend-gaps.md），
 * 卡片上对应的位置暂时留空或显示占位封面。
 */
import type { CoreError, TaskProgress, TaskState, TaskSummary } from "../core/types.gen";
import { describeError } from "../core/errors";
import { tr } from "../i18n";

/** 界面上的状态：把 core 的 12 种状态归并成卡片能区分的几种 */
export type TaskStatus =
  | "downloading"
  | "queued"
  | "paused"
  /** 合并、入库：没有可报的进度 */
  | "merging"
  /** 等待查重决定 */
  | "awaiting"
  | "failed"
  | "cancelled"
  | "skipped"
  | "completed";

const STATUS_OF: Record<TaskState, TaskStatus> = {
  queued: "queued",
  resolving: "queued",
  awaiting_decision: "awaiting",
  downloading: "downloading",
  paused: "paused",
  post_processing: "merging",
  registering: "merging",
  completed: "completed",
  completed_with_warnings: "completed",
  failed: "failed",
  cancelled: "cancelled",
  skipped: "skipped",
};

const CONTENT_LABEL: Record<TaskSummary["content_kind"], string> = {
  ugc: tr`视频`,
  pgc: tr`番剧`,
  cheese: tr`课程`,
  lesson: tr`课程`,
  audio: tr`音频`,
};

/** 查重问题（`outcome.question`，crates/app/src/pipeline.rs） */
export interface DedupQuestion {
  case: string;
  profile?: unknown;
  existing?: unknown;
}

export interface Task {
  id: string;
  state: TaskState;
  status: TaskStatus;
  title: string;
  /** 内容类型（下载页的筛选条件） */
  kind: string;
  sourceKey: string;
  /** 画质 · 编码（取流之后才有） */
  quality: string;
  audio?: string;
  container?: string;
  /** 总字节数（取流后知道；之前是估计值或 0） */
  size: number;
  done: number;
  /** 0～1 */
  progress: number;
  /** 字节/秒（只在下载中有） */
  speed: number;
  /** 当前阶段的说明，例如"正在取流""正在合并" */
  stage?: string;
  error?: string;
  /** 失败后会自动重试：重试的时刻与第几次（2.x 的重试倒计时） */
  autoRetry?: { at: number; attempt: number };
  /** 完成但有警告时的说明 */
  warning?: string;
  /** 跳过的原因 */
  skipReason?: string;
  question?: DedupQuestion;
  /** 上次运行被中断（启动时恢复为排队） */
  interrupted?: boolean;
  /** 合并失败，但视频和音频都已下载好：可以不合并，直接保留 */
  canKeepStreams?: boolean;
  finalPath?: string;
  /** 封面地址（B 站图床，建任务时的快照） */
  cover?: string;
  /** UP 主（建任务时的快照） */
  uploader?: string;
  /** 时长（秒） */
  duration?: number;
  /** 页面地址（含 BV 号） */
  url?: string;
  createdAt: number;
  completedAt?: number;
}

const STAGE_OF: Partial<Record<TaskState, string>> = {
  resolving: tr`正在取流`,
  post_processing: tr`正在合并音视频`,
  registering: tr`正在登记到媒体库`,
};

function obj(v: unknown): Record<string, unknown> | undefined {
  return v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined;
}

function str(v: unknown): string | undefined {
  return typeof v === "string" && v ? v : undefined;
}

function warningText(v: unknown): string | undefined {
  if (!Array.isArray(v) || !v.length) return undefined;
  const texts = [...new Set(v.flatMap((w) => (str(obj(w)?.code) ? [describeError(w as CoreError)] : [])))];
  return texts.length ? tr`完成，但有 ${v.length} 条警告：${texts.join(tr`；`)}` : tr`完成，但有 ${v.length} 条警告`;
}

const SKIP_TEXT: Record<string, string> = {
  exists: tr`媒体库中已有，已跳过`,
};

export function taskOf(t: TaskSummary): Task {
  const o = obj(t.outcome) ?? {};
  const sel = obj(o.selected);
  const total = t.total_bytes ?? (typeof sel?.estimated_bytes === "number" ? sel.estimated_bytes : 0);
  const quality = [str(sel?.video_quality), str(sel?.video_codec)].filter(Boolean).join(" · ");
  const err = obj(o.error) as CoreError | undefined;
  const reason = obj(o.reason);
  return {
    id: t.id,
    state: t.state,
    status: STATUS_OF[t.state],
    title: t.title,
    kind: CONTENT_LABEL[t.content_kind],
    sourceKey: t.source_key,
    quality,
    audio: str(sel?.audio_quality),
    container: str(sel?.container)?.toUpperCase(),
    size: total,
    done: t.done_bytes,
    progress: total ? Math.min(1, t.done_bytes / total) : 0,
    speed: 0,
    stage: STAGE_OF[t.state],
    error: err?.code ? describeError(err) : undefined,
    // 时刻已过说明是上次运行留下的，不会再自动重试
    autoRetry:
      t.state === "failed" && typeof o.auto_retry_at_ms === "number" && o.auto_retry_at_ms > Date.now()
        ? { at: o.auto_retry_at_ms, attempt: Number(o.attempt ?? 1) }
        : undefined,
    warning: warningText(o.warnings),
    skipReason: reason ? (SKIP_TEXT[str(reason.kind) ?? ""] ?? tr`已跳过`) : t.state === "skipped" ? tr`已跳过` : undefined,
    question: t.state === "awaiting_decision" ? (obj(o.question) as DedupQuestion | undefined) : undefined,
    interrupted: o.interrupted === true || undefined,
    canKeepStreams: (t.state === "failed" && err?.context?.can_keep_streams === true) || undefined,
    finalPath: t.final_path ?? undefined,
    cover: t.cover ?? undefined,
    uploader: t.uploader ?? undefined,
    duration: t.duration ?? undefined,
    url: t.url?.replace(/^http:/, "https:"),
    createdAt: t.created_at_ms,
    completedAt: t.completed_at_ms ?? undefined,
  };
}

/** 进度事件：只改字节数与速度 */
export function withProgress(t: Task, p: TaskProgress): Task {
  const size = p.total || t.size;
  return { ...t, done: p.done, size, speed: p.speed_bps, progress: size ? Math.min(1, p.done / size) : 0 };
}

/** 各状态分到下载页的哪一段 */
export const ACTIVE_STATUSES: TaskStatus[] = ["downloading", "merging", "queued", "paused"];
export const ATTENTION_STATUSES: TaskStatus[] = ["failed", "awaiting"];
export const DONE_STATUSES: TaskStatus[] = ["completed", "skipped", "cancelled"];
