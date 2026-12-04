/** 下载任务的模拟数据：1200 条，用来演示虚拟列表与状态筛选 */
import { WORDS, int, pick, rng } from "./rand";

export type TaskStatus =
  | "downloading"
  | "queued"
  | "paused"
  | "merging"
  | "failed"
  | "skipped"
  | "completed";

export interface Task {
  id: string;
  title: string;
  sub: string;
  /** 内容类型（下载页的筛选条件） */
  kind: string;
  quality: string;
  size: number;
  progress: number; // 0..1
  speed: number; // B/s
  status: TaskStatus;
  coverSeed: number;
  error?: string;
  /** 当前阶段，例如"视频流""音频流"；还没开始时是最先要下载的那一部分 */
  stage?: string;
  /** 下载完后要把视频流和音频流合并成一个文件 */
  merge: boolean;
  createdAt: number;
  // ---- 与 2.x 任务卡片对齐的信息（gui/component/download_list/item_delegate.py）----
  /** UP 主 / 出品方 */
  up?: string;
  /** 时长（秒），显示在封面右下角 */
  duration?: number;
  /** 音质，例如 192K */
  audio?: string;
  /** 产物格式，例如 MP4；不合并时是 MP4 + M4A */
  container?: string;
  /** 附加内容：弹幕、字幕、封面、元数据 */
  extras?: string[];
  /** 完成时间（毫秒） */
  completedAt?: number;
}

/** 先下视频流，再下音频流：下到总大小的这个比例时轮到音频流（它只占几个百分点） */
export const AUDIO_FROM = 0.94;

export const TASK_KINDS = ["番剧", "合集", "多P视频", "收藏夹", "单个视频"] as const;

const QUALITIES = ["1080P 高码率 · AVC", "1080P · HEVC", "4K · HEVC", "720P · AVC", "1080P60 · AV1"];
const ERRORS = [
  "网络连接中断，自动重试 3 次仍未成功",
  "磁盘空间不足，保存位置只剩 120 MB",
  "需要登录后才能下载",
  "没有权限写入保存位置，请换一个文件夹",
];

export function makeTasks(n = 1200): Task[] {
  const r = rng(2026);
  const now = Date.UTC(2026, 11, 1, 12, 0, 0);
  const tasks: Task[] = [];
  for (let i = 0; i < n; i++) {
    let status: TaskStatus = "completed";
    if (i < 4) status = "downloading";
    else if (i < 5) status = "merging";
    else if (i < 160) status = "queued";
    else if (i < 166) status = "paused";
    else if (i < 171) status = "failed";
    else if (i < 174) status = "skipped";
    const size = int(r, 40, 2400) * 1024 * 1024;
    const progress =
      status === "completed" || status === "skipped" || status === "merging"
        ? 1
        : status === "queued"
          ? 0
          : r() * 0.9;
    tasks.push({
      id: `t${i}`,
      title: `${pick(r, WORDS.places)}${pick(r, WORDS.acts)}${i % 7 === 0 ? `（P${int(r, 1, 12)}）` : ""}`,
      ...(() => {
        const kind = pick(r, TASK_KINDS);
        const up = pick(r, WORDS.ups);
        return { sub: `${up} · ${kind}`, kind, up };
      })(),
      duration: int(r, 90, 1500),
      audio: pick(r, ["192K", "132K", "192K", "Hi-Res 无损"]),
      container: "MP4",
      extras: ["弹幕", "字幕", "封面", "元数据"].filter(() => r() < 0.55),
      completedAt: status === "completed" || status === "skipped" ? now - i * 97_000 + 600_000 : undefined,
      quality: pick(r, QUALITIES),
      size,
      progress,
      speed: status === "downloading" ? int(r, 2, 18) * 1024 * 1024 : 0,
      status,
      coverSeed: int(r, 1, 99999),
      error: status === "failed" ? ERRORS[i % ERRORS.length] : undefined,
      stage: status === "downloading" ? pick(r, ["视频流", "音频流"]) : undefined,
      merge: true,
      createdAt: now - i * 97_000,
    });
  }
  // 已经在下音频流的任务，视频流早就下完了
  for (const t of tasks) if (t.stage === "音频流") t.progress = AUDIO_FROM + t.progress * (1 - AUDIO_FROM);
  return tasks;
}
