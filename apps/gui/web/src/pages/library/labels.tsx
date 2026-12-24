/** 媒体库里共用的文字与徽标：状态、种类、版本、媒体信息。 */
import { Badge, makeStyles } from "@fluentui/react-components";
import { DocumentDismiss16Regular, PlugDisconnected16Regular } from "@fluentui/react-icons";
import type { ContentKind, FileState, ItemStatus, LibraryWork, MediaInfo, VariantView, WorkKind, WorkSort } from "../../core/types.gen";
import { AUDIO_QUALITY_LABEL, VIDEO_QUALITY_LABEL } from "../../model/quality";
import { fmtDuration } from "../../util/format";
import { tr } from "../../i18n";

const useStyles = makeStyles({ badge: { flexShrink: 0, whiteSpace: "nowrap" } });

export type BadState = Exclude<ItemStatus, "complete">;
export const BAD_STATES: BadState[] = ["partial", "missing", "unreachable"];

export const STATE_LABEL: Record<ItemStatus, string> = {
  complete: tr`完整`,
  partial: tr`部分下载`,
  missing: tr`文件缺失`,
  unreachable: tr`未接入`,
};
export const FILE_STATE_LABEL: Record<FileState, string> = {
  present: tr`存在`,
  changed: tr`已改动`,
  missing: tr`文件缺失`,
  unreachable: tr`未接入`,
  unknown: tr`未检查`,
};
export const CONTENT_LABEL: Record<ContentKind, string> = { ugc: tr`视频`, pgc: tr`番剧`, cheese: tr`课程`, lesson: tr`课程`, audio: tr`音频` };
export const SORT_LABEL: Record<WorkSort, string> = { added: tr`加入时间`, title: tr`标题`, uploader: tr`UP 主`, pubtime: tr`发布时间` };
const WORK_LABEL: Record<Exclude<WorkKind, "single">, string> = { season: tr`番剧`, collection: tr`合集`, archive: tr`多P视频`, course: tr`课程` };

export const workLabel = (w: LibraryWork) => (w.kind === "single" ? CONTENT_LABEL[w.content_kind] : WORK_LABEL[w.kind]);

/** "12 集""5 个分P""30 个视频"；单个条目没有 */
export function countLabel(w: LibraryWork): string | undefined {
  if (w.kind === "single") return undefined;
  if (w.kind === "archive") return tr`${w.item_count} 个分P`;
  if (w.kind === "collection") return tr`${w.item_count} 个视频`;
  return tr`${w.item_count} 集`;
}

// 图标与解析页的库内状态一致
const STATE_BADGE: Record<BadState, { color: "warning" | "informative" | "subtle"; icon?: React.ReactElement }> = {
  missing: { color: "warning", icon: <DocumentDismiss16Regular style={{ width: 12, height: 12 }} /> },
  unreachable: { color: "informative", icon: <PlugDisconnected16Regular style={{ width: 12, height: 12 }} /> },
  partial: { color: "subtle" },
};

/** 状态徽标：只标不正常的，完整时不显示 */
export function StateBadge({ state, text }: { state: ItemStatus; text?: string }) {
  const s = useStyles();
  if (state === "complete") return null;
  return (
    <Badge className={s.badge} appearance="filled" color={STATE_BADGE[state].color} icon={STATE_BADGE[state].icon} size="small" shape="rounded">
      {text ?? STATE_LABEL[state]}
    </Badge>
  );
}

/** 作品的状态徽标：几集里有几集不正常时写明数量，先说最要紧的 */
export function WorkBadge({ w }: { w: LibraryWork }) {
  if (w.item_count > 1) {
    if (w.missing_count) return <StateBadge state="missing" text={tr`${w.missing_count} 个文件缺失`} />;
    if (w.unreachable_count) return <StateBadge state="unreachable" text={tr`${w.unreachable_count} 个未接入`} />;
    if (w.partial_count) return <StateBadge state="partial" text={tr`${w.partial_count} 个部分下载`} />;
  }
  return <StateBadge state={w.status} />;
}

const CODEC_LABEL: Record<string, string> = { h264: "H.264", hevc: "HEVC", av1: "AV1", aac: "AAC", flac: "FLAC", eac3: "E-AC-3", mp3: "MP3", opus: "Opus" };
const RANGE_LABEL = { sdr: "SDR", hdr10: "HDR10", hlg: "HLG", dolby_vision: tr`杜比视界` };

const fmtRate = (bps: number) => (bps >= 1e6 ? `${(bps / 1e6).toFixed(1)} Mbps` : `${Math.round(bps / 1e3)} kbps`);
const has = (parts: (string | false | undefined)[]) => parts.filter(Boolean).join(" · ");

/** 一个版本的名称：画质 · 编码 · 音质 · 格式 */
export function variantLabel(v: VariantView): string {
  const p = v.profile;
  const quality = p.video_quality && (VIDEO_QUALITY_LABEL[p.video_quality as keyof typeof VIDEO_QUALITY_LABEL] ?? p.video_quality);
  const audio = p.audio_quality && (AUDIO_QUALITY_LABEL[p.audio_quality as keyof typeof AUDIO_QUALITY_LABEL] ?? p.audio_quality);
  return (
    has([
      quality || undefined,
      p.video_codec ?? undefined,
      audio || undefined,
      p.container?.toUpperCase(),
      p.original_files ? tr`未合并` : undefined,
      p.kind === "attachments_only" ? tr`仅附加内容` : undefined,
    ]) || tr`默认`
  );
}

/** 媒体信息：视频、音频各一行 */
export function mediaLines(m: MediaInfo): string[] {
  const lines = (m.video ?? []).map((v) =>
    has([
      v.width > 0 && `${v.width} × ${v.height}`,
      `${CODEC_LABEL[v.codec] ?? v.codec}${v.bit_depth > 8 ? ` ${v.bit_depth}-bit` : ""}`,
      RANGE_LABEL[v.dynamic_range],
      v.frame_rate > 0 && tr`${Number(v.frame_rate.toFixed(2))} 帧/秒`,
      v.bit_rate > 0 && fmtRate(v.bit_rate),
    ]),
  );
  for (const a of m.audio ?? [])
    lines.push(
      has([
        CODEC_LABEL[a.codec] ?? a.codec,
        a.atmos && tr`杜比全景声`,
        a.channels > 0 && tr`${a.channels} 声道`,
        a.sample_rate > 0 && `${Number((a.sample_rate / 1000).toFixed(1))} kHz`,
        a.bit_rate > 0 && fmtRate(a.bit_rate),
        a.language && a.language !== "und" && a.language,
      ]),
    );
  const rest = has([
    !!m.duration_ms && tr`时长 ${fmtDuration(m.duration_ms / 1000)}`,
    !!m.subtitles?.length && tr`内嵌字幕 ${m.subtitles.length} 条`,
    !!m.chapters && tr`${m.chapters} 个章节`,
  ]);
  return rest ? [...lines, rest] : lines;
}
