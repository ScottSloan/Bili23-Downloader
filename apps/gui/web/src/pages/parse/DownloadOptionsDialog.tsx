/**
 * 下载选项对话框（延续 2.x 的弹出式对话框：媒体 / 附加内容 / 保存 三页，顶部切换）。
 * 点"下载"时先弹出它（可以关掉），确认后交给 `task.create`。
 *
 * 媒体页以一项为例（默认是链接指向的那一项，选了多项时可以换）调用 `media.stream_options`，列出当前账号
 * 可用的画质、编码、音质，并显示分辨率、帧率、码率与体积估计。只列出当前账号能播放的档位（ADR-000 R4），
 * 拿到的只是试看片段时明确标出。选项的初值来自 core 的配置；这里只组装 `CreateOptions`，取流、回退与校验都在 core。
 */
import { useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Dropdown,
  Option,
  Radio,
  RadioGroup,
  Spinner,
  Switch,
  Tab,
  TabList,
  Text,
  Tooltip,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import { Attach20Regular, MoviesAndTv20Regular, Save20Regular, Warning16Filled, ArrowDownload20Filled } from "@fluentui/react-icons";
import { media, naming } from "../../core/api";
import { errorText } from "../../core/errors";
import type { AudioStream, CreateOptions, ExtrasOverride, NodeNaming, StreamInfo, StreamPreference, StreamSelection, VideoStream } from "../../core/types.gen";
import type { ParseItem, ParseSession } from "../../model/parse";
import { AUDIO_QUALITIES, AUDIO_QUALITY_LABEL, VIDEO_CODECS, VIDEO_CODEC_LABEL, VIDEO_QUALITIES, VIDEO_QUALITY_LABEL, firstChoice, priorityFrom } from "../../model/quality";
import { COVER_FORMATS, DANMAKU_FORMATS, SUBTITLE_FORMATS } from "../../model/extras";
import { fmtBytes } from "../../util/format";
import { savedRuleName, useConfig, useConfigValue, useDefaultOutputDir, useNaming, useParse, useUi } from "../../store";
import { useSurfaceMotion } from "../../theme/context";
import { OPTIONAL_RULES, localizePlaceholders, ruleName } from "../naming/rules";
import { Cover } from "../../components/Cover";
import { SubtitleLanguages } from "./SubtitleLanguages";
import { DirPicker } from "../../components/DirPicker";
import { useNotify } from "../../components/notify";
import { CONTROL_WIDTH, CONTROL_WIDTH_WIDE, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { tr } from "../../i18n";

// ---------- 这一次下载的选项 ----------

/** 附加内容（与配置 `extras.*` 同名的字段，全部给出） */
type Extras = { [K in "danmaku_formats" | "subtitles" | "subtitle_format" | "subtitle_languages" | "cover" | "cover_format" | "chapters" | "nfo" | "json_metadata"]-?: NonNullable<ExtrasOverride[K]> };

interface Draft {
  streams: StreamSelection;
  /** 指定的画质（qn）；null = 按设置里的优先级 */
  qn: number | null;
  /** 指定的编码（codecid）；null = 按优先级 */
  codecid: number | null;
  /** 指定的音质（id）；null = 按优先级 */
  audioId: number | null;
  extras: Extras;
  /** 合并视频与音频 */
  merge: boolean;
  /** 保存位置；null = 设置里的默认保存位置 */
  outputDir: string | null;
  /** 这一次改用的命名规则；null = 按内容类型用设置里的规则 */
  namingRule: string | null;
}

const STREAM_CHOICES: [StreamSelection, string][] = [
  ["av", tr`视频和音频`],
  ["video_only", tr`仅视频`],
  ["audio_only", tr`仅音频`],
  ["none", tr`只下载附加内容`],
];

/** 配置里的附加内容默认值 */
function useExtrasDefaults(): Extras {
  return {
    danmaku_formats: useConfigValue<string[]>("extras.danmaku_formats", []),
    subtitles: useConfigValue("extras.subtitles", false),
    subtitle_format: useConfigValue("extras.subtitle_format", "srt"),
    subtitle_languages: useConfigValue<string[]>("extras.subtitle_languages", []),
    cover: useConfigValue("extras.cover", false),
    cover_format: useConfigValue("extras.cover_format", "jpg"),
    chapters: useConfigValue("extras.chapters", false),
    nfo: useConfigValue("extras.nfo", false),
    json_metadata: useConfigValue("extras.json_metadata", false),
  };
}

/** 不弹对话框时直接用的选项：全部取 core 的配置（不传覆盖项） */
export const DEFAULT_CREATE_OPTIONS: CreateOptions = {};

/** 底栏上显示的选项摘要（不弹对话框时会用的设置） */
export function useOptionChips(): string[] {
  const vq = useConfigValue<string[]>("stream.video_quality_priority", []);
  const codec = useConfigValue<string[]>("stream.video_codec_priority", []);
  const extras = useExtrasDefaults();
  const q = firstChoice(VIDEO_QUALITIES, vq);
  const chips = [q ? VIDEO_QUALITY_LABEL[q] : tr`最高可用画质`];
  if (codec[0] && codec[0] !== VIDEO_CODECS[0]) chips.push(codec[0]);
  if (extras.danmaku_formats.length) chips.push(tr`弹幕`);
  if (extras.subtitles) chips.push(tr`字幕`);
  if (extras.cover) chips.push(tr`封面`);
  if (extras.nfo) chips.push(tr`元数据`);
  return chips;
}

const qualityLabel = (v: { quality?: string | null; qn: number }) => (v.quality ? (VIDEO_QUALITY_LABEL[v.quality as keyof typeof VIDEO_QUALITY_LABEL] ?? v.quality) : `qn ${v.qn}`);
const audioLabel = (a: { quality?: string | null; id: number }) => (a.quality ? (AUDIO_QUALITY_LABEL[a.quality as keyof typeof AUDIO_QUALITY_LABEL] ?? a.quality) : `id ${a.id}`);

/** 流的体积：接口给出 size 时用它，否则按码率 × 时长估算（只用于显示） */
const streamBytes = (s: { size?: number | null; bandwidth: number } | undefined, ms: number) => (!s ? 0 : (s.size ?? (s.bandwidth * ms) / 8000));

/**
 * 在可选的流里预演 core 会选中哪一路（只用于右侧预览）：指定了就用指定的，否则按优先级取第一个有的。
 * 真正的选择在 core 建任务、取流时做，结果写在任务的 `outcome.selected` 里。
 */
function previewPick(info: StreamInfo, d: Draft, pref: StreamPreference | null) {
  const order = <T,>(chosen: number | null, priority: number[] | undefined, all: T[], key: (x: T) => number) => {
    if (chosen != null) {
      const hit = all.find((x) => key(x) === chosen);
      if (hit) return hit;
    }
    for (const p of priority ?? []) {
      const hit = all.find((x) => key(x) === p);
      if (hit) return hit;
    }
    return all[0];
  };
  const qn = order(d.qn, pref?.video_quality_priority, info.video_qualities, (x) => x.qn)?.qn;
  const ofQn = info.video.filter((v) => v.qn === qn);
  const video: VideoStream | undefined = order(d.codecid, pref?.video_codec_priority, ofQn, (x) => x.codecid);
  const audio: AudioStream | undefined = order(d.audioId, pref?.audio_quality_priority, info.audio, (x) => x.id);
  return { qn, video, audio, codecs: ofQn };
}

// ---------- 样式 ----------

const useStyles = makeStyles({
  surface: { maxWidth: "880px", width: "calc(100vw - 48px)" },
  // 高度固定、两栏各自滚动：切换三页时对话框不跳动
  body: { display: "grid", gridTemplateColumns: "minmax(0,1fr) 260px", gridTemplateRows: "minmax(0,1fr)", gap: "16px", height: "min(500px, calc(100vh - 230px))" },
  pageScroll: { minHeight: 0, overflowY: "auto", scrollbarGutter: "stable", paddingRight: "4px", display: "grid", gap: "12px", alignContent: "start" },
  side: { minHeight: 0, overflowY: "auto", display: "grid", gap: "10px", alignContent: "start", padding: "12px", borderRadius: "var(--b23-r-l)", background: tokens.colorNeutralBackground2, border: "1px solid var(--b23-stroke)" },
  kv: { display: "grid", gridTemplateColumns: "auto 1fr", gap: "4px 12px", fontSize: tokens.fontSizeBase200 },
  k: { color: tokens.colorNeutralForeground3 },
  v: { fontVariantNumeric: "tabular-nums", textAlign: "right" },
  codecs: { display: "grid", gridTemplateColumns: "repeat(3, 1fr)", gap: "8px" },
  codec: {
    display: "grid",
    gap: "2px",
    padding: "10px",
    borderRadius: "var(--b23-r-m)",
    border: "1px solid var(--b23-stroke)",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    textAlign: "left",
    cursor: "pointer",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
    ":disabled": { cursor: "not-allowed", opacity: 0.5 },
  },
  codecOn: { border: "1px solid var(--b23-brand)", boxShadow: "0 0 0 1px var(--b23-brand)", background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  ellipsis: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  formats: { display: "flex", gap: "12px", flexWrap: "wrap" },
  warn: { color: tokens.colorStatusWarningForeground1, display: "inline-flex", gap: "4px", alignItems: "center" },
});

const CODEC_TIP: Record<string, string> = {
  AVC: tr`体积大，兼容性最好`,
  HEVC: tr`体积小，兼容性一般`,
  AV1: tr`体积最小，兼容性差`,
};

// ---------- 组件 ----------

export function DownloadOptionsDialog({
  open,
  session,
  items,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  session: ParseSession;
  /** 要下载的条目，都在 session 里 */
  items: ParseItem[];
  onCancel: () => void;
  onConfirm: (o: CreateOptions) => void;
}) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const extrasDefault = useExtrasDefaults();
  const mergeDefault = useConfigValue("postprocess.merge", true);
  const configuredDir = useConfigValue<string | null>("download.default_dir", null);
  // 没有设置默认保存位置时，core 用系统的"下载"文件夹
  const defaultDir = useDefaultOutputDir();
  const ask = useUi((x) => x.askDownloadOptions);
  const setAsk = useUi((x) => x.setAskDownloadOptions);
  const setConfig = useConfig((x) => x.set);
  const prepareDownload = useParse((x) => x.prepareDownload);
  const fresh = (): Draft => ({ streams: "av", qn: null, codecid: null, audioId: null, extras: extrasDefault, merge: mergeDefault, outputDir: null, namingRule: null });
  const [d, setD] = useState<Draft>(fresh);
  const patch = (p: Partial<Draft>) => setD((x) => ({ ...x, ...p }));
  const patchExtras = (p: Partial<Extras>) => setD((x) => ({ ...x, extras: { ...x.extras, ...p } }));
  const [tab, setTab] = useState<"media" | "extras" | "save">("media");
  const initialPreview = useMemo(() => (items.find((i) => i.isTarget) ?? items[0])?.id ?? "", [items]);
  const [previewId, setPreviewId] = useState(initialPreview);
  const [asDefault, setAsDefault] = useState(false);
  const [pref, setPref] = useState<StreamPreference | null>(null);
  const [info, setInfo] = useState<{ id: string; info?: StreamInfo; error?: string } | null>(null);
  const preview = items.find((i) => i.id === previewId) ?? items[0];
  const book = useNaming((x) => x.book);
  const loadNaming = useNaming((x) => x.load);
  // 预览条目展开后的节点，以及它会存成的路径
  const [previewNode, setPreviewNode] = useState<string | null>(null);
  const [named, setNamed] = useState<{ value?: NodeNaming; error?: string } | null>(null);

  // 每次打开都从配置开始；改动只记在这一次里，取消就丢掉
  useEffect(() => {
    if (!open) return;
    setD(fresh());
    setTab("media");
    setPreviewId(initialPreview);
    setAsDefault(false);
    void media
      .streamPreference()
      .then(setPref)
      .catch(() => setPref(null));
    loadNaming().catch((e: unknown) => notify.error(e, tr`读取命名规则失败`));
    // 只在打开时取一次初值
    // oxlint-disable-next-line react-hooks/exhaustive-deps
  }, [open, initialPreview]);

  // 取预览条目的可用流
  useEffect(() => {
    if (!open || !previewId) return;
    let alive = true;
    setInfo(null);
    setPreviewNode(null);
    // 历史记录、收藏夹等来源的条目要先二次解析（core 的 `parse.resolve_nodes`）才能取流；
    // 多 P 稿件展开后取第一个分 P 的流作预览。建任务时会沿用这次展开的结果
    prepareDownload(session.id, [previewId])
      .then((ids) => {
        const node = ids[0] ?? previewId;
        if (alive) setPreviewNode(node);
        return media.streamOptions(session.id, [node]);
      })
      .then(([r]) => {
        if (!alive) return;
        setInfo({ id: previewId, info: r?.info ?? undefined, error: r?.error ? errorText(r.error) : r?.info ? undefined : tr`没有可用的流` });
      })
      .catch((e: unknown) => alive && setInfo({ id: previewId, error: errorText(e) }));
    return () => {
      alive = false;
    };
  }, [open, previewId, session.id, prepareDownload]);

  // 用预览条目算出保存路径（core 的 `naming.preview`）
  useEffect(() => {
    setNamed(null);
    if (!open || !previewNode) return;
    let alive = true;
    naming
      .previewNodes(session.id, [previewNode], d.namingRule)
      .then(([value]) => alive && setNamed({ value }))
      .catch((e: unknown) => alive && setNamed({ error: errorText(e) }));
    return () => {
      alive = false;
    };
  }, [open, previewNode, session.id, d.namingRule, book]);

  const fetching = !info || info.id !== previewId;
  const si = info?.info;
  const pick = si ? previewPick(si, d, pref) : null;
  const ms = si?.timelength_ms ?? (preview?.duration ?? 0) * 1000;
  const wantVideo = d.streams === "av" || d.streams === "video_only";
  const wantAudio = d.streams === "av" || d.streams === "audio_only";
  const bytes = (wantVideo ? streamBytes(pick?.video, ms) : 0) + (wantAudio ? streamBytes(pick?.audio, ms) : 0);
  const nothing = d.streams === "none" && !d.extras.danmaku_formats.length && !d.extras.subtitles && !d.extras.cover && !d.extras.nfo && !d.extras.json_metadata;

  const buildOptions = (): CreateOptions => {
    const chosen = d.qn != null || d.codecid != null || d.audioId != null;
    return {
      streams: d.streams,
      extras: d.extras,
      merge: d.merge,
      output_dir: d.outputDir,
      naming_rule: d.namingRule,
      preference: chosen && pref ? { ...pref, video_quality: d.qn, video_codec: d.codecid, audio_quality: d.audioId } : null,
    };
  };

  /** "保存为全局设置"：把这一次的选项写回配置（逐项经 core 校验） */
  const saveAsDefault = async () => {
    const writes: [string, unknown][] = Object.entries(d.extras).map(([k, v]) => [`extras.${k}`, v]);
    if (d.streams === "av") writes.push(["postprocess.merge", d.merge]);
    if (d.outputDir) writes.push(["download.default_dir", d.outputDir]);
    const vq = si?.video_qualities.find((v) => v.qn === d.qn)?.quality;
    if (vq) writes.push(["stream.video_quality_priority", priorityFrom(VIDEO_QUALITIES, vq as (typeof VIDEO_QUALITIES)[number])]);
    const vc = si?.video.find((v) => v.codecid === d.codecid)?.codec;
    if (vc) writes.push(["stream.video_codec_priority", [vc, ...VIDEO_CODECS.filter((c) => c !== vc)]]);
    const aq = si?.audio.find((a) => a.id === d.audioId)?.quality;
    if (aq) writes.push(["stream.audio_quality_priority", priorityFrom(AUDIO_QUALITIES, aq as (typeof AUDIO_QUALITIES)[number])]);
    for (const [k, v] of writes) await setConfig(k, v);
  };

  const confirm = () => {
    if (nothing) return;
    const o = buildOptions();
    if (asDefault) void saveAsDefault().catch((e: unknown) => notify.error(e, tr`保存为全局设置失败`));
    onConfirm(o);
  };

  // Ctrl+Enter 与主按钮相同。在捕获阶段拦下，免得焦点所在的下拉框同时被 Enter 打开；按住不放时不连续触发
  const onKeyDownCapture = (e: React.KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey) || e.key !== "Enter") return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) confirm();
  };

  const autoQuality = si && pick?.qn != null ? tr`按设置（${qualityLabel(si.video_qualities.find((v) => v.qn === pick.qn) ?? { qn: pick.qn })}）` : tr`按设置`;
  const autoAudio = pick?.audio ? tr`按设置（${audioLabel(pick.audio)}）` : tr`按设置`;

  const mediaPage = (
    <>
      {items.length > 1 && (
        <OptionGroup>
          <OptionRow
            label={tr`预览条目`}
            desc={tr`画质和体积以这一项为例`}
            control={
              <Dropdown
                {...fitListbox}
                value={preview ? `#${preview.order} ${preview.title}` : ""}
                selectedOptions={[previewId]}
                onOptionSelect={(_, x) => x.optionValue && setPreviewId(x.optionValue)}
                style={{ minWidth: 0, width: CONTROL_WIDTH }}
                button={{ children: <span className={s.ellipsis}>{preview ? `#${preview.order} ${preview.title}` : ""}</span> }}
              >
                {items.slice(0, 50).map((i) => (
                  <Option key={i.id} value={i.id} text={`#${i.order} ${i.title}`}>
                    #{i.order} {i.title}
                    {i.isTarget ? tr`（链接指向）` : ""}
                  </Option>
                ))}
              </Dropdown>
            }
          />
        </OptionGroup>
      )}

      <OptionGroup>
        <OptionRow
          label={tr`下载内容`}
          control={
            <Dropdown {...fitListbox} value={STREAM_CHOICES.find(([v]) => v === d.streams)?.[1]} selectedOptions={[d.streams]} onOptionSelect={(_, x) => x.optionValue && patch({ streams: x.optionValue as StreamSelection })} style={{ minWidth: 0, width: CONTROL_WIDTH }}>
              {STREAM_CHOICES.map(([v, t]) => (
                <Option key={v} value={v}>
                  {t}
                </Option>
              ))}
            </Dropdown>
          }
          desc={
            d.streams === "video_only" && (
              <span className={s.warn}>
                <Warning16Filled />{tr` 视频流通常不包含声音`}
              </span>
            )
          }
        />
        {d.streams === "av" && <OptionRow label={tr`合并视频与音频`} desc={tr`关闭后分别保存视频文件和音频文件`} control={<Switch checked={d.merge} onChange={(_, x) => patch({ merge: x.checked })} />} />}
        <OptionRow
          label={
            <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
              {tr`画质`}{fetching && <Spinner size="extra-tiny" />}
            </span>
          }
          desc={tr`其他条目没有这个画质时，按设置里的优先级换用最接近的`}
          control={
            <Dropdown
              {...fitListbox}
              disabled={fetching || !wantVideo || !si}
              value={d.qn == null ? autoQuality : qualityLabel(si?.video_qualities.find((v) => v.qn === d.qn) ?? { qn: d.qn })}
              selectedOptions={[String(d.qn ?? "auto")]}
              onOptionSelect={(_, x) => patch({ qn: x.optionValue && x.optionValue !== "auto" ? Number(x.optionValue) : null, codecid: null })}
              style={{ minWidth: 0, width: CONTROL_WIDTH }}
            >
              <Option value="auto" text={autoQuality}>
                {autoQuality}
              </Option>
              {si?.video_qualities.map((v) => {
                const best = si.video.find((x) => x.qn === v.qn);
                return (
                  <Option key={v.qn} value={String(v.qn)} text={qualityLabel(v)}>
                    <span style={{ display: "flex", justifyContent: "space-between", width: "100%", gap: 12 }}>
                      <span>{qualityLabel(v)}</span>
                      {best && (
                        <span style={{ opacity: 0.6, fontSize: 12 }}>
                          {tr`${best.width}×${best.height} · 约 ${fmtBytes(streamBytes(best, ms))}`}</span>
                      )}
                    </span>
                  </Option>
                );
              })}
            </Dropdown>
          }
        />
        <OptionRow
          label={tr`编码`}
          desc={d.codecid == null ? tr`按设置里的编码优先级` : tr`这一档没有这种编码时，按优先级换用其他编码`}
          control={
            <RadioGroup layout="horizontal" value={d.codecid == null ? "auto" : "manual"} onChange={(_, x) => patch({ codecid: x.value === "auto" ? null : (pick?.video?.codecid ?? null) })}>
              <Radio value="auto" label={tr`按设置`} disabled={!wantVideo} />
              <Radio value="manual" label={tr`指定`} disabled={!wantVideo || !pick?.codecs.length} />
            </RadioGroup>
          }
          below={
            <div className={s.codecs}>
              {VIDEO_CODECS.map((c) => {
                const st = pick?.codecs.find((v) => v.codec === c);
                const on = pick?.video?.codec === c;
                return (
                  <button key={c} className={mergeClasses(s.codec, on && s.codecOn)} aria-pressed={on} disabled={!st || fetching || !wantVideo} onClick={() => st && patch({ codecid: st.codecid })}>
                    <Text weight="semibold">{VIDEO_CODEC_LABEL[c]}</Text>
                    <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
                      {CODEC_TIP[c]}
                    </Text>
                    <Text size={200} style={{ fontVariantNumeric: "tabular-nums" }}>
                      {st ? tr`约 ${fmtBytes(streamBytes(st, ms))}` : tr`这一档没有`}
                    </Text>
                  </button>
                );
              })}
            </div>
          }
        />
        <OptionRow
          label={tr`音质`}
          control={
            <Dropdown
              {...fitListbox}
              disabled={fetching || !wantAudio || !si}
              value={d.audioId == null ? autoAudio : audioLabel(si?.audio.find((a) => a.id === d.audioId) ?? { id: d.audioId })}
              selectedOptions={[String(d.audioId ?? "auto")]}
              onOptionSelect={(_, x) => patch({ audioId: x.optionValue && x.optionValue !== "auto" ? Number(x.optionValue) : null })}
              style={{ minWidth: 0, width: CONTROL_WIDTH }}
            >
              <Option value="auto" text={autoAudio}>
                {autoAudio}
              </Option>
              {si?.audio.map((a) => (
                <Option key={a.id} value={String(a.id)} text={audioLabel(a)}>
                  {tr`${audioLabel(a)} · 约 ${fmtBytes(streamBytes(a, ms))}`}</Option>
              ))}
            </Dropdown>
          }
        />
      </OptionGroup>
    </>
  );

  const extrasPage = (
    <OptionGroup>
      <OptionRow
        label={tr`弹幕`}
        control={<Switch checked={d.extras.danmaku_formats.length > 0} onChange={(_, x) => patchExtras({ danmaku_formats: x.checked ? ["ass"] : [] })} />}
        subOpen={d.extras.danmaku_formats.length > 0}
      >
        <OptionRow
          label={tr`格式`}
          desc={tr`可以多选`}
          control={
            <div className={s.formats}>
              {DANMAKU_FORMATS.map(([v, t]) => (
                <Checkbox
                  key={v}
                  label={t}
                  checked={d.extras.danmaku_formats.includes(v)}
                  onChange={(_, x) => {
                    const next = x.checked ? [...d.extras.danmaku_formats, v] : d.extras.danmaku_formats.filter((f) => f !== v);
                    if (next.length) patchExtras({ danmaku_formats: next });
                  }}
                />
              ))}
            </div>
          }
        />
      </OptionRow>
      <OptionRow label={tr`字幕`} desc={tr`UP 主上传的字幕与自动生成的字幕`} control={<Switch checked={d.extras.subtitles} onChange={(_, x) => patchExtras({ subtitles: x.checked })} />} subOpen={d.extras.subtitles}>
        <OptionRow label={tr`格式`} control={<FormatDropdown options={SUBTITLE_FORMATS} value={d.extras.subtitle_format} onChange={(v) => patchExtras({ subtitle_format: v })} />} />
        <SubtitleLanguages sessionId={session.id} nodeId={previewNode} value={d.extras.subtitle_languages} onChange={(v) => patchExtras({ subtitle_languages: v })} />
      </OptionRow>
      <OptionRow label={tr`封面图片`} desc={tr`与视频同名保存`} control={<Switch checked={d.extras.cover} onChange={(_, x) => patchExtras({ cover: x.checked })} />} subOpen={d.extras.cover}>
        <OptionRow label={tr`格式`} control={<FormatDropdown options={COVER_FORMATS} value={d.extras.cover_format} onChange={(v) => patchExtras({ cover_format: v })} />} />
      </OptionRow>
      <OptionRow label={tr`章节`} desc={tr`有分段章节的视频，写入视频文件的章节信息`} control={<Switch checked={d.extras.chapters} onChange={(_, x) => patchExtras({ chapters: x.checked })} />} />
      <OptionRow label={tr`媒体服务器元数据（NFO）`} desc={tr`让 Jellyfin、Kodi 等识别标题、简介和海报`} control={<Switch checked={d.extras.nfo} onChange={(_, x) => patchExtras({ nfo: x.checked })} />} />
      <OptionRow label={tr`JSON 元数据`} control={<Switch checked={d.extras.json_metadata} onChange={(_, x) => patchExtras({ json_metadata: x.checked })} />} />
    </OptionGroup>
  );

  const savePage = (
    <>
      <OptionGroup>
        <OptionRow
          label={tr`保存到`}
          desc={d.outputDir ? undefined : configuredDir ? tr`设置里的默认保存位置` : defaultDir ? tr`系统的“下载”文件夹（可以在设置里另选默认位置）` : <span className={s.warn}>{tr`找不到默认保存位置，请选择一个文件夹`}</span>}
          control={<DirPicker value={d.outputDir ?? defaultDir} placeholder={tr`选择保存位置`} clearable={d.outputDir !== null} onChange={(p) => patch({ outputDir: p })} width={CONTROL_WIDTH_WIDE} />}
        />
        <OptionRow
          label={tr`命名规则`}
          desc={d.namingRule ? tr`这一次的所有条目都用这条规则` : tr`按内容类型使用设置里的规则`}
          control={
            <Dropdown
              {...fitListbox}
              disabled={!book}
              value={d.namingRule && book ? savedRuleName(book, d.namingRule) : tr`按设置`}
              selectedOptions={[d.namingRule ?? "auto"]}
              onOptionSelect={(_, x) => x.optionValue && patch({ namingRule: x.optionValue === "auto" ? null : x.optionValue })}
              style={{ minWidth: 0, width: CONTROL_WIDTH_WIDE }}
            >
              <Option value="auto">{tr`按设置`}</Option>
              {book?.rules
                .filter((r) => !r.builtin || OPTIONAL_RULES.includes(r.rule.id))
                .map((r) => (
                  <Option key={r.rule.id} value={r.rule.id}>
                    {ruleName(r.rule.id, r.rule.name)}
                  </Option>
                ))}
            </Dropdown>
          }
          below={
            <Text size={200} style={{ color: named?.error ? tokens.colorStatusDangerForeground1 : tokens.colorNeutralForeground3, wordBreak: "break-all" }}>
              {named?.error ?? (named?.value ? tr`例如：${localizePlaceholders(named.value.segments.join("/"))}` : "")}
              {named?.value && !d.namingRule && tr`（${savedRuleName(book!, named.value.rule_id)}）`}
            </Text>
          }
        />
      </OptionGroup>
      <OptionGroup>
        <OptionRow label={tr`保存为全局设置`} desc={tr`以后的下载都从这些选项开始；命名规则除外，在“设置 › 命名”里设置`} control={<Switch checked={asDefault} onChange={(_, x) => setAsDefault(x.checked)} />} />
      </OptionGroup>
    </>
  );

  const noDir = !d.outputDir && !defaultDir;

  return (
    <Dialog open={open} onOpenChange={(_, x) => !x.open && onCancel()} {...surfaceMotion}>
      <DialogSurface className={s.surface} onKeyDownCapture={onKeyDownCapture}>
        <DialogBody>
          <DialogTitle>{tr`下载选项`}</DialogTitle>
          <DialogContent>
            <TabList selectedValue={tab} onTabSelect={(_, x) => setTab(x.value as typeof tab)} style={{ margin: "0 0 12px -12px" }}>
              <Tab value="media" icon={<MoviesAndTv20Regular />}>
                {tr`媒体`}
              </Tab>
              <Tab value="extras" icon={<Attach20Regular />}>
                {tr`附加内容`}
              </Tab>
              <Tab value="save" icon={<Save20Regular />}>
                {tr`保存`}
              </Tab>
            </TabList>
            <div className={s.body}>
              <div key={tab} className={s.pageScroll}>
                {tab === "media" ? mediaPage : tab === "extras" ? extrasPage : savePage}
              </div>
              {/* 右侧：媒体信息预览，三页都可见 */}
              <aside className={s.side} aria-label={tr`媒体信息预览`}>
                <div style={{ borderRadius: "var(--b23-r-m)", overflow: "hidden", aspectRatio: "16 / 9" }}>
                  <Cover url={preview?.cover} />
                </div>
                <Text weight="semibold" truncate wrap={false} block>
                  {preview ? `#${preview.order} ${preview.title}` : "—"}
                </Text>
                {fetching ? (
                  <Spinner size="tiny" label={tr`正在获取媒体信息…`} />
                ) : info?.error ? (
                  <Text size={200} style={{ color: tokens.colorStatusDangerForeground1 }}>
                    {info.error}
                  </Text>
                ) : (
                  <>
                    {si?.preview_only && (
                      <Badge appearance="tint" color="warning" shape="rounded">
                        {tr`仅试看片段`}
                      </Badge>
                    )}
                    <div className={s.kv}>
                      <span className={s.k}>{tr`分辨率`}</span>
                      <span className={s.v}>{wantVideo && pick?.video ? `${pick.video.width}×${pick.video.height}` : "—"}</span>
                      <span className={s.k}>{tr`帧率`}</span>
                      <span className={s.v}>{wantVideo && pick?.video?.frame_rate ? `${Number(pick.video.frame_rate).toFixed(0)} fps` : "—"}</span>
                      <span className={s.k}>{tr`视频`}</span>
                      <span className={s.v}>{wantVideo && pick?.video ? `${pick.video.codec ?? pick.video.codecs} · ${(pick.video.bandwidth / 1e6).toFixed(1)} Mbps` : tr`不下载`}</span>
                      <span className={s.k}>{tr`音频`}</span>
                      <span className={s.v}>{wantAudio && pick?.audio ? `${audioLabel(pick.audio)} · ${Math.round(pick.audio.bandwidth / 1000)} kbps` : tr`不下载`}</span>
                      <span className={s.k}>{tr`体积`}</span>
                      <span className={s.v}>{bytes ? tr`约 ${fmtBytes(bytes)}` : "—"}</span>
                    </div>
                  </>
                )}
              </aside>
            </div>
          </DialogContent>
          <DialogActions fluid position="start" style={{ gridColumn: "1 / -1", width: "100%", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ display: "flex", alignItems: "center", gap: 16, minWidth: 0 }}>
              {/* 它管的是以后弹不弹，不属于这一次的选项，改了立即生效 */}
              <Tooltip content={tr`关闭后直接按设置下载，可在“设置 › 解析”中重新打开`} relationship="description" positioning="above-start">
                <Switch checked={ask} onChange={(_, x) => setAsk(x.checked)} label={tr`每次下载前弹出`} indicator={{ style: { marginLeft: 0 } }} />
              </Tooltip>
            </span>
            <span style={{ display: "flex", gap: 8 }}>
              <Button appearance="secondary" onClick={onCancel}>
                {tr`取消`}
              </Button>
              <Button appearance="primary" icon={<ArrowDownload20Filled />} disabled={nothing || noDir} onClick={confirm}>
                {tr`下载 ${items.length} 项`}
              </Button>
            </span>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

function FormatDropdown({ options, value, onChange }: { options: readonly (readonly [string, string])[]; value: string; onChange: (v: string) => void }) {
  return (
    <Dropdown {...fitListbox} value={options.find(([v]) => v === value)?.[1] ?? value} selectedOptions={[value]} onOptionSelect={(_, x) => x.optionValue && onChange(x.optionValue)} style={{ minWidth: 0, width: CONTROL_WIDTH }}>
      {options.map(([v, t]) => (
        <Option key={v} value={v}>
          {t}
        </Option>
      ))}
    </Dropdown>
  );
}
