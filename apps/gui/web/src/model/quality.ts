/**
 * 画质、音质、编码的稳定代码（crates/domain/src/quality.rs）与界面上的名称。
 * 代码由 core 定义，这里只负责显示；选择“默认画质”时生成的优先级列表交给 core 校验。
 */
import type { AudioQuality, VideoCodec, VideoQuality } from "../core/types.gen";
import { tr } from "../i18n";

export const VIDEO_QUALITY_LABEL: Record<VideoQuality, string> = {
  "8K": tr`8K 超高清`,
  DOLBY_VISION: tr`杜比视界`,
  HDR: tr`HDR 真彩`,
  "4K_SDR": tr`4K 超清（SDR）`,
  "4K": tr`4K 超清`,
  "1080P60": tr`1080P 60 帧`,
  "1080P+": tr`1080P 高码率`,
  AI: tr`智能修复`,
  "1080P": tr`1080P 高清`,
  "720P": tr`720P 准高清`,
  "480P": tr`480P 标清`,
  "360P": tr`360P 流畅`,
};

export const AUDIO_QUALITY_LABEL: Record<AudioQuality, string> = {
  HI_RES: tr`Hi-Res 无损`,
  DOLBY_ATMOS: tr`杜比全景声`,
  "192K": "192K",
  "132K": "132K",
  "64K": "64K",
};

export const VIDEO_CODEC_LABEL: Record<VideoCodec, string> = {
  AVC: tr`AVC（H.264）`,
  HEVC: tr`HEVC（H.265）`,
  AV1: "AV1",
};

/** 从高到低（与 core 的 `ALL` 顺序一致） */
export const VIDEO_QUALITIES = Object.keys(VIDEO_QUALITY_LABEL) as VideoQuality[];
export const AUDIO_QUALITIES = Object.keys(AUDIO_QUALITY_LABEL) as AudioQuality[];
export const VIDEO_CODECS = Object.keys(VIDEO_CODEC_LABEL) as VideoCodec[];

/**
 * “默认画质 X”对应的优先级：先 X，再依次更低的，最后才是更高的（没有 X 时用最接近的较低档）。
 * `null` 表示“最高可用”，即完整的从高到低列表。
 */
export function priorityFrom<T extends string>(all: readonly T[], first: T | null): T[] {
  if (!first) return [...all];
  const i = all.indexOf(first);
  if (i < 0) return [...all];
  return [...all.slice(i), ...all.slice(0, i).reverse()];
}

/** 优先级列表的第一项若不是最高档，就是用户选的“默认档位”；否则视为“最高可用”。 */
export function firstChoice<T extends string>(all: readonly T[], priority: readonly string[] | undefined): T | null {
  const first = priority?.[0] as T | undefined;
  if (!first || first === all[0]) return null;
  return all.includes(first) ? first : null;
}
