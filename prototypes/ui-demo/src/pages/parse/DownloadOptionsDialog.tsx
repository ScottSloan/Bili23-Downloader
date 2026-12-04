/**
 * 下载选项对话框（延续 2.x 的弹出式对话框：媒体 / 附加内容 / 保存 三页，顶部切换）。
 * 点"下载"时先弹出它，确认后再做查重与建任务。
 *
 * 媒体页可以预览媒体信息：以一项为例（默认是链接指向的那一项，选了多项时可以换），获取后列出当前账号可用的画质、音质、编码，
 * 并显示分辨率、帧率、码率、体积估计。只列出当前账号能播放的档位（ADR-000 R4）；P5 中拿到的若只是试看片段，要明确标出。
 *
 * demo 中的媒体信息是模拟的；P5 改为调用 core 的 `media.stream_options`（以及建任务前的 `task.create` 选项校验）。
 */
import { createContext, useContext, useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Dropdown,
  Input,
  Link,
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
import {
  Attach20Regular,
  Folder20Regular,
  MoviesAndTv20Regular,
  Save20Regular,
  Warning16Filled,
  ArrowDownload20Filled,
} from "@fluentui/react-icons";
import type { Task } from "../../mock/downloads";
import type { ParseItem, ParseSession } from "../../mock/parse";
import { fmtBytes } from "../../mock/rand";
import { pickRule, ruleName, samplesFor, type Sample } from "../../mock/naming";
import { useNaming, useUi } from "../../store";
import { useSurfaceMotion } from "../../theme/context";
import { fakePath } from "../naming/fakeRender";
import { locate } from "./rows";
import { Cover } from "../../components/Cover";
import { CONTROL_WIDTH, CONTROL_WIDTH_WIDE, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";

// ---------- 选项 ----------

export type Codec = "AVC" | "HEVC" | "AV1";

export interface Opts {
  quality: string; // "auto" 或具体档位
  audio: string;
  codec: Codec | "auto";
  video: boolean;
  audioStream: boolean;
  merge: boolean;
  danmaku: boolean;
  danmakuFmt: string;
  subtitle: boolean;
  subtitleLang: string;
  subtitleFmt: string;
  cover: boolean;
  coverFmt: string;
  chapters: boolean;
  nfo: boolean;
  dir: string;
  /** 手动选过的命名规则，按内容类型分别记住；没选过的类型用适用于它的规则 */
  ruleByKind: Record<string, string>;
  skipNextTime: boolean;
  set: (p: Partial<Opts>) => void;
}

/** 全局的下载选项：设置页改的就是它，对话框从它开始 */
export const useDownloadOptions = create<Opts>((set) => ({
  quality: "auto",
  audio: "auto",
  codec: "auto",
  video: true,
  audioStream: true,
  merge: true,
  danmaku: true,
  danmakuFmt: "ASS",
  subtitle: true,
  subtitleLang: "全部可用语言",
  subtitleFmt: "SRT",
  cover: false,
  coverFmt: "JPG",
  chapters: true,
  nfo: true,
  dir: "D:\\Videos\\Bili23",
  ruleByKind: {},
  skipNextTime: false,
  set: (p) => set(p),
}));

/** 从对话框去"管理命名规则"时暂存的草稿：回到这个标签页再打开对话框，接着改 */
let parked: { sessionId: string; draft: Partial<Opts>; asDefault: boolean } | null = null;

/** 对话框里改的是这一次下载的草稿；两边共用的控件从这里取该改的那一份，没有草稿（设置页）时就是全局的 */
const DraftCtx = createContext<Opts | null>(null);
function useOpts(): Opts {
  const global = useDownloadOptions();
  return useContext(DraftCtx) ?? global;
}

/** 底栏上显示的选项摘要（全局的选项，也就是这次下载默认会用的）；kinds 是要下载的内容类型，各用各的命名规则 */
export function useOptionChips(kinds: string[]): string[] {
  const o = useDownloadOptions();
  const rules = useNaming((x) => x.rules);
  const chips = o.video ? [o.quality === "auto" ? "最高可用画质" : o.quality] : [o.audioStream ? "仅音频" : "不下载音视频"];
  if (o.video && o.codec !== "auto") chips.push(o.codec);
  if (o.danmaku) chips.push("弹幕");
  if (o.subtitle) chips.push("字幕");
  if (o.cover) chips.push("封面");
  if (o.nfo) chips.push("元数据");
  chips.push([...new Set(kinds.map((k) => ruleName(pickRule(rules, k, o.ruleByKind))))].join("、"));
  return chips;
}

// ---------- 模拟的媒体信息 ----------

interface VideoStream {
  label: string;
  res: string;
  fps: number;
  /** 各编码的码率（kbps）；没有的编码不出现 */
  kbps: Partial<Record<Codec, number>>;
}
interface AudioStream {
  label: string;
  codec: string;
  kbps: number;
}

const VIDEO: VideoStream[] = [
  { label: "1080P 高码率", res: "1920×1080", fps: 30, kbps: { AVC: 6200, HEVC: 3900, AV1: 2900 } },
  { label: "1080P", res: "1920×1080", fps: 30, kbps: { AVC: 3100, HEVC: 1900, AV1: 1400 } },
  { label: "720P", res: "1280×720", fps: 30, kbps: { AVC: 1600, HEVC: 1000, AV1: 760 } },
  { label: "480P", res: "852×480", fps: 30, kbps: { AVC: 820, HEVC: 520 } },
  { label: "360P", res: "640×360", fps: 30, kbps: { AVC: 420, HEVC: 300 } },
];
const AUDIO: AudioStream[] = [
  { label: "192K", codec: "AAC", kbps: 192 },
  { label: "132K", codec: "AAC", kbps: 132 },
  { label: "64K", codec: "AAC", kbps: 64 },
];
export const CODECS: Codec[] = ["AVC", "HEVC", "AV1"];
const CODEC_TIP: Record<Codec, string> = {
  AVC: "体积大，兼容性最好",
  HEVC: "体积小，兼容性一般",
  AV1: "体积最小，兼容性差",
};
const sizeOf = (kbps: number, sec: number) => (kbps * 1000 * sec) / 8;

/** 按选项选出实际会下载的视频流、编码、音频流 */
function pickStreams(o: Pick<Opts, "quality" | "audio" | "codec">) {
  const stream = o.quality === "auto" ? VIDEO[0] : (VIDEO.find((v) => v.label === o.quality) ?? VIDEO[0]);
  const codec: Codec = o.codec === "auto" ? "AVC" : stream.kbps[o.codec] ? o.codec : "HEVC";
  const audio = o.audio === "auto" ? AUDIO[0] : (AUDIO.find((a) => a.label === o.audio) ?? AUDIO[0]);
  return { stream, codec, audio };
}

/** 这么长的内容按当前选项下载大约多大（字节）；底栏与对话框共用 */
export function estimateBytes(o: Pick<Opts, "quality" | "audio" | "codec" | "video" | "audioStream">, seconds: number): number {
  const { stream, codec, audio } = pickStreams(o);
  return sizeOf((o.video ? (stream.kbps[codec] ?? 0) : 0) + (o.audioStream ? audio.kbps : 0), seconds);
}

/** 音视频保存成什么格式；不合并时是两个文件。只下载附加内容时没有 */
function formatOf(o: Pick<Opts, "video" | "audioStream" | "merge">): string | undefined {
  if (!o.video) return o.audioStream ? "M4A" : undefined;
  return o.audioStream && !o.merge ? "MP4 + M4A" : "MP4";
}

/** 这些选项下载出来是什么样，写进下载任务 */
export function outputOf(o: Opts, seconds: number): Pick<Task, "quality" | "audio" | "container" | "extras" | "size" | "stage" | "merge"> {
  const { stream, codec, audio } = pickStreams(o);
  const extras = [o.danmaku && "弹幕", o.subtitle && "字幕", o.cover && "封面", o.nfo && "元数据"].filter((x) => x !== false);
  return {
    quality: o.video ? `${stream.label} · ${codec}` : o.audioStream ? "仅音频" : "",
    audio: o.audioStream ? audio.label : undefined,
    container: formatOf(o),
    extras,
    stage: o.video ? "视频流" : o.audioStream ? "音频流" : "附加内容",
    merge: o.video && o.audioStream && o.merge,
    // 只下载附加内容时也有几十 KB
    size: Math.max(64 * 1024, Math.round(estimateBytes(o, seconds))),
  };
}

/** 路径预览的样本：用会话与条目自己的信息填写，demo 里没有的字段（季序号、各种 ID）取同类型的示例 */
function previewSample(session: ParseSession, it: ParseItem): Sample {
  const at = locate(session, it.id);
  const src = at?.src ?? session.sources[0];
  const kind = src.kindLabel;
  // 批量解析的标签页标题不是内容的标题，用来源自己的
  const title = session.sources.length > 1 ? src.title : session.title;
  const up = it.up ?? "";
  const ep = /^第 (\d+) 话 /.exec(it.title);
  const part = /^P(\d+) /.exec(it.title);
  return {
    ...samplesFor(kind)[0],
    leaf_title: part ? it.title.slice(part[0].length) : it.title,
    parent_title: at?.parent?.title ?? (kind === "多P视频" ? title : ""),
    p: part?.[1] ?? "",
    order: String(it.order),
    season_title: kind === "番剧" ? title.replace(/ 第.+季$/, "") : "",
    episode_number: ep?.[1] ?? "",
    episode_title: ep ? it.title.slice(ep[0].length) : kind === "番剧" ? it.title : "",
    // 只有一个分组时不算章节
    section_title: at?.group.kind === "section" && src.groups.length > 1 ? at.group.title : "",
    collection_title: !kind.endsWith("合集") ? "" : title.startsWith(`${up} · `) ? title.slice(up.length + 3) : title,
    uploader: up,
    // sv-SE 的日期写法就是 YYYY-MM-DD
    pub_time: it.time ? new Date(it.time).toLocaleDateString("sv-SE") : "",
  };
}

// ---------- 与设置页共用的控件 ----------

export const QUALITY_CHOICES = VIDEO.map((v) => v.label);
export const AUDIO_CHOICES = AUDIO.map((a) => a.label);

const EXTRA_CHOICES = {
  danmakuFmt: ["ASS", "XML"],
  subtitleFmt: ["SRT", "ASS", "VTT"],
  subtitleLang: ["全部可用语言", "仅简体中文", "简体中文 + 英文"],
  coverFmt: ["JPG", "PNG", "WebP"],
};

/** 附加内容的格式与语言 */
export function ExtraDropdown({ field }: { field: keyof typeof EXTRA_CHOICES }) {
  const o = useOpts();
  return (
    <Dropdown {...fitListbox} value={o[field]} selectedOptions={[o[field]]} onOptionSelect={(_, d) => d.optionValue && o.set({ [field]: d.optionValue })} style={{ minWidth: 0, width: CONTROL_WIDTH }}>
      {EXTRA_CHOICES[field].map((x) => (
        <Option key={x} value={x}>
          {x}
        </Option>
      ))}
    </Dropdown>
  );
}

/** 保存位置 */
export function DirInput() {
  const o = useOpts();
  return (
    <Input
      value={o.dir}
      onChange={(_, d) => o.set({ dir: d.value })}
      style={{ width: CONTROL_WIDTH_WIDE }}
      contentAfter={
        <Tooltip content="选择文件夹" relationship="label">
          <Button appearance="transparent" size="small" icon={<Folder20Regular />} />
        </Tooltip>
      }
    />
  );
}

// ---------- 样式 ----------

const useStyles = makeStyles({
  surface: { maxWidth: "880px", width: "calc(100vw - 48px)" },
  // 高度固定、两栏各自滚动（始终留出滚动条的宽度）：切换三页时对话框不跳动；减去的 230px 是标题、页签、底部操作区与内边距，窄窗口下外层不会再滚动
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
  path: { fontFamily: tokens.fontFamilyMonospace, fontSize: "12px", lineHeight: "18px", padding: "6px 8px", borderRadius: "var(--b23-r-s)", background: tokens.colorNeutralBackground3, wordBreak: "break-all" },
});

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
  onConfirm: (o: Opts) => void;
}) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  const global = useDownloadOptions();
  // 每次打开都从全局选项开始；改动只记在草稿里，取消就丢掉
  const [draft, setDraft] = useState<Partial<Opts>>({});
  const o: Opts = { ...global, ...draft, set: (p) => setDraft((d) => ({ ...d, ...p })) };
  const rules = useNaming((x) => x.rules);
  const [tab, setTab] = useState<"media" | "extras" | "save">("media");
  const initialSource = useMemo(() => (items.find((i) => i.isTarget) ?? items[0])?.id ?? "", [items]);
  const [sourceId, setSourceId] = useState(initialSource);
  const [fetching, setFetching] = useState(true);
  const [asDefault, setAsDefault] = useState(false);
  const source = items.find((i) => i.id === sourceId) ?? items[0];

  // 换预览条目时，模拟一次"获取媒体信息"
  useEffect(() => {
    if (!open) return;
    setFetching(true);
    const t = setTimeout(() => setFetching(false), 700);
    return () => clearTimeout(t);
  }, [open, sourceId]);
  useEffect(() => {
    if (!open) return;
    const back = parked?.sessionId === session.id ? parked : null;
    parked = null;
    setSourceId(initialSource);
    setTab(back ? "save" : "media");
    setDraft(back?.draft ?? {});
    setAsDefault(back?.asDefault ?? false);
  }, [open, initialSource, session.id]);

  const { stream, codec, audio } = pickStreams(o);
  const fallback = o.codec !== "auto" && !stream.kbps[o.codec];
  const dur = source?.duration ?? 0;
  const av = o.video || o.audioStream;
  const total = estimateBytes(o, items.reduce((n, i) => n + i.duration, 0));
  // 这次要下载的条目来自哪些来源；批量解析时类型可能不同，各用各的命名规则
  const from = useMemo(() => {
    const ids = new Set(items.map((i) => i.id));
    return session.sources.flatMap((src) => {
      const first = src.groups.flatMap((g) => g.items.flatMap((it) => it.parts ?? [it])).find((it) => ids.has(it.id));
      return first ? [{ src, first }] : [];
    });
  }, [session, items]);
  const kinds = [...new Set(from.map((x) => x.src.kindLabel))];
  const ruleOf = (kind: string) => pickRule(rules, kind, o.ruleByKind);
  const usedRules = [...new Set(kinds.map(ruleOf))];
  const nothing = !o.video && !o.audioStream && !o.danmaku && !o.subtitle && !o.cover && !o.nfo;

  const confirm = () => {
    if (asDefault) global.set(draft);
    onConfirm(o);
  };

  // Ctrl+Enter 与主按钮相同。在捕获阶段拦下，免得焦点所在的下拉框同时被 Enter 打开；按住不放时不连续触发
  const onKeyDownCapture = (e: React.KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey) || e.key !== "Enter") return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat && !nothing) confirm();
  };

  const media = (
    <>
      {items.length > 1 && (
        <OptionGroup>
          <OptionRow
            label="预览条目"
            desc="画质和体积以这一项为例"
            control={
              <Dropdown {...fitListbox}
                value={source ? `#${source.order} ${source.title}` : ""}
                selectedOptions={[sourceId]}
                onOptionSelect={(_, d) => d.optionValue && setSourceId(d.optionValue)}
                style={{ minWidth: 0, width: CONTROL_WIDTH }}
                button={{ children: <span className={s.ellipsis}>{source ? `#${source.order} ${source.title}` : ""}</span> }}
              >
                {items.slice(0, 50).map((i) => (
                  <Option key={i.id} value={i.id} text={`#${i.order} ${i.title}`}>
                    #{i.order} {i.title}
                    {i.isTarget ? "（链接指向）" : ""}
                  </Option>
                ))}
              </Dropdown>
            }
          />
        </OptionGroup>
      )}

      <OptionGroup>
        <OptionRow
          label={
            <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
              画质{fetching && <Spinner size="extra-tiny" />}
            </span>
          }
          desc="没有这个画质的条目，用最接近的较低画质"
          control={
            <Dropdown {...fitListbox}
              disabled={fetching || !o.video}
              value={o.quality === "auto" ? `最高可用（${VIDEO[0].label}）` : o.quality}
              selectedOptions={[o.quality]}
              onOptionSelect={(_, d) => o.set({ quality: d.optionValue ?? "auto" })}
              style={{ minWidth: 0, width: CONTROL_WIDTH }}
            >
              <Option value="auto" text={`最高可用（${VIDEO[0].label}）`}>
                最高可用（{VIDEO[0].label}）
              </Option>
              {VIDEO.map((v) => (
                <Option key={v.label} value={v.label} text={v.label}>
                  <span style={{ display: "flex", justifyContent: "space-between", width: "100%", gap: 12 }}>
                    <span>{v.label}</span>
                    <span style={{ opacity: 0.6, fontSize: 12 }}>
                      {v.res} · {v.fps} fps · 约 {fmtBytes(estimateBytes({ ...o, video: true, quality: v.label }, dur))}
                    </span>
                  </span>
                </Option>
              ))}
            </Dropdown>
          }
        />
        <OptionRow
          label="音质"
          control={
            <Dropdown {...fitListbox}
              disabled={fetching || !o.audioStream}
              value={o.audio === "auto" ? `最高可用（${AUDIO[0].label}）` : o.audio}
              selectedOptions={[o.audio]}
              onOptionSelect={(_, d) => o.set({ audio: d.optionValue ?? "auto" })}
              style={{ minWidth: 0, width: CONTROL_WIDTH }}
            >
              <Option value="auto" text={`最高可用（${AUDIO[0].label}）`}>
                最高可用（{AUDIO[0].label}）
              </Option>
              {AUDIO.map((a) => (
                <Option key={a.label} value={a.label} text={a.label}>
                  {a.label} · {a.codec} · 约 {fmtBytes(sizeOf(a.kbps, dur))}
                </Option>
              ))}
            </Dropdown>
          }
        />
        <OptionRow
          label="编码"
          desc={
            fallback ? (
              <span style={{ color: tokens.colorStatusWarningForeground1, display: "inline-flex", gap: 4, alignItems: "center" }}>
                <Warning16Filled /> {stream.label} 没有 {o.codec} 编码，将使用 {codec}
              </span>
            ) : o.codec === "auto" ? (
              "优先 AVC，没有时用其他编码"
            ) : (
              "没有这种编码时自动换用其他编码"
            )
          }
          control={
            <RadioGroup layout="horizontal" value={o.codec === "auto" ? "auto" : "manual"} onChange={(_, d) => o.set({ codec: d.value === "auto" ? "auto" : "AVC" })}>
              <Radio value="auto" label="自动" />
              <Radio value="manual" label="指定" />
            </RadioGroup>
          }
          below={
            <div className={s.codecs}>
              {CODECS.map((c) => {
                const k = stream.kbps[c];
                return (
                  <button key={c} className={mergeClasses(s.codec, codec === c && s.codecOn)} aria-pressed={codec === c} disabled={!k || fetching || !o.video} onClick={() => o.set({ codec: c })}>
                    <Text weight="semibold">{c}</Text>
                    <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
                      {CODEC_TIP[c]}
                    </Text>
                    <Text size={200} style={{ fontVariantNumeric: "tabular-nums" }}>
                      {k ? `约 ${fmtBytes(estimateBytes({ ...o, video: true, codec: c }, dur))}` : "这个画质没有"}
                    </Text>
                  </button>
                );
              })}
            </div>
          }
        />
      </OptionGroup>

      <OptionGroup>
        <OptionRow label="视频流" control={<Switch checked={o.video} onChange={(_, d) => o.set({ video: d.checked })} />} />
        <OptionRow
          label="音频流"
          desc={
            o.video &&
            !o.audioStream && (
              <span style={{ color: tokens.colorStatusWarningForeground1, display: "inline-flex", gap: 4, alignItems: "center" }}>
                <Warning16Filled /> 注意！视频流通常不包含音频
              </span>
            )
          }
          control={<Switch checked={o.audioStream} onChange={(_, d) => o.set({ audioStream: d.checked })} />}
        />
        <OptionRow
          label="合并为一个文件"
          desc={(!o.video || !o.audioStream) && "需要同时下载视频流和音频流"}
          control={<Switch checked={o.merge} disabled={!o.video || !o.audioStream} onChange={(_, d) => o.set({ merge: d.checked })} />}
        />
      </OptionGroup>
    </>
  );

  const extras = (
    <OptionGroup>
      <OptionRow label="弹幕" desc="可在播放器中显示" control={<Switch checked={o.danmaku} onChange={(_, d) => o.set({ danmaku: d.checked })} />} subOpen={o.danmaku}>
        <OptionRow label="格式" control={<ExtraDropdown field="danmakuFmt" />} />
      </OptionRow>
      <OptionRow
        label="字幕"
        desc="UP 主上传的字幕与自动生成的字幕"
        control={<Switch checked={o.subtitle} onChange={(_, d) => o.set({ subtitle: d.checked })} />}
        subOpen={o.subtitle}
      >
        <OptionRow label="格式" control={<ExtraDropdown field="subtitleFmt" />} />
        <OptionRow label="语言" control={<ExtraDropdown field="subtitleLang" />} />
      </OptionRow>
      <OptionRow label="封面图片" desc="与视频同名保存" control={<Switch checked={o.cover} onChange={(_, d) => o.set({ cover: d.checked })} />} subOpen={o.cover}>
        <OptionRow label="格式" control={<ExtraDropdown field="coverFmt" />} />
      </OptionRow>
      <OptionRow label="章节" desc="有分段章节的视频，写入视频文件的章节信息" control={<Switch checked={o.chapters} onChange={(_, d) => o.set({ chapters: d.checked })} />} />
      <OptionRow label="媒体服务器元数据（NFO）" desc="让 Jellyfin、Kodi 等识别标题、简介和海报" control={<Switch checked={o.nfo} onChange={(_, d) => o.set({ nfo: d.checked })} />} />
    </OptionGroup>
  );

  // 路径预览：一般取前三项；来自几个来源时各取一项
  const samples = (tab !== "save" ? [] : from.length > 1 ? from.slice(0, 3).map((x) => x.first) : items.slice(0, 3)).map((it) => ({
    rule: ruleOf(locate(session, it.id)?.src.kindLabel ?? ""),
    sample: { ...previewSample(session, it), video_quality: stream.label, video_codec: codec },
  }));
  const ruleNames = usedRules.map(ruleName).join("、");

  const save = (
    <>
      <OptionGroup>
        <OptionRow label="保存到" control={<DirInput />} />
        <OptionRow
          label="命名规则"
          desc={
            <Link
              onClick={() => {
                parked = { sessionId: session.id, draft, asDefault };
                useUi.getState().setPage("naming");
              }}
            >
              管理命名规则
            </Link>
          }
          control={
            <Dropdown {...fitListbox}
              value={ruleNames}
              selectedOptions={usedRules.map((r) => r.id)}
              onOptionSelect={(_, d) => d.optionValue && o.set({ ruleByKind: { ...o.ruleByKind, ...Object.fromEntries(kinds.map((k) => [k, d.optionValue!])) } })}
              style={{ minWidth: 0, width: CONTROL_WIDTH_WIDE }}
              button={{ children: <span className={s.ellipsis}>{ruleNames}</span> }}
            >
              {rules.map((r) => (
                <Option key={r.id} value={r.id} text={ruleName(r)}>
                  {ruleName(r)}
                  <span style={{ marginLeft: 6, fontSize: 12, opacity: 0.6 }}>{r.appliesTo}</span>
                </Option>
              ))}
            </Dropdown>
          }
          below={
            <>
              <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
                预览
              </Text>
              {samples.map((x, i) => (
                <div key={i} className={s.path}>
                  {o.dir}\{fakePath(x.rule, x.sample).replace(/\//g, "\\")}
                </div>
              ))}
            </>
          }
        />
      </OptionGroup>
      <OptionGroup>
        <OptionRow label="保存为全局设置" desc="以后的下载都从这三页的选项开始" control={<Switch checked={asDefault} onChange={(_, d) => setAsDefault(d.checked)} />} />
      </OptionGroup>
    </>
  );

  return (
    <DraftCtx.Provider value={o}>
      <Dialog open={open} onOpenChange={(_, d) => !d.open && onCancel()} {...surfaceMotion}>
        <DialogSurface className={s.surface} onKeyDownCapture={onKeyDownCapture}>
          <DialogBody>
            <DialogTitle>下载选项</DialogTitle>
            <DialogContent>
              <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(d.value as typeof tab)} style={{ margin: "0 0 12px -12px" }}>
                <Tab value="media" icon={<MoviesAndTv20Regular />}>
                  媒体
                </Tab>
                <Tab value="extras" icon={<Attach20Regular />}>
                  附加内容
                </Tab>
                <Tab value="save" icon={<Save20Regular />}>
                  保存
                </Tab>
              </TabList>
              <div className={s.body}>
                <div key={tab} className={s.pageScroll}>{tab === "media" ? media : tab === "extras" ? extras : save}</div>
                {/* 右侧：媒体信息预览，三页都可见 */}
                <aside className={s.side} aria-label="媒体信息预览">
                  <div style={{ borderRadius: "var(--b23-r-m)", overflow: "hidden", aspectRatio: "16 / 9" }}>
                    <Cover seed={source?.coverSeed} />
                  </div>
                  <Text weight="semibold" truncate wrap={false} block>
                    {source ? `#${source.order} ${source.title}` : "—"}
                  </Text>
                  {fetching ? (
                    <Spinner size="tiny" label="正在获取媒体信息…" />
                  ) : (
                    <>
                      <div className={s.kv}>
                        <span className={s.k}>分辨率</span>
                        <span className={s.v}>{o.video ? stream.res : "—"}</span>
                        <span className={s.k}>帧率</span>
                        <span className={s.v}>{o.video ? `${stream.fps} fps` : "—"}</span>
                        <span className={s.k}>视频</span>
                        <span className={s.v}>{o.video ? `${codec} · ${((stream.kbps[codec] ?? 0) / 1000).toFixed(1)} Mbps` : "不下载"}</span>
                        <span className={s.k}>音频</span>
                        <span className={s.v}>{o.audioStream ? `${audio.codec} · ${audio.kbps} kbps` : "不下载"}</span>
                        <span className={s.k}>格式</span>
                        <span className={s.v}>{formatOf(o) ?? "—"}</span>
                        <span className={s.k}>体积</span>
                        <span className={s.v}>{av ? `约 ${fmtBytes(estimateBytes(o, dur))}` : "—"}</span>
                      </div>
                      {/* P5：拿到的只是试看片段时，在这里显示警告色徽标"仅试看片段" */}
                    </>
                  )}
                </aside>
              </div>
            </DialogContent>
            <DialogActions fluid position="start" style={{ gridColumn: "1 / -1", width: "100%", justifyContent: "space-between", alignItems: "center" }}>
              <span style={{ display: "flex", alignItems: "center", gap: 16, minWidth: 0 }}>
                {/* 三页都能看到；它管的是以后弹不弹，不属于这一次的选项，改了立即生效 */}
                <Tooltip content="关闭后直接按全局设置下载，可在“设置 › 解析”中重新打开" relationship="description" positioning="above-start">
                  <Switch
                    checked={!global.skipNextTime}
                    onChange={(_, d) => global.set({ skipNextTime: !d.checked })}
                    label="每次下载前弹出"
                    indicator={{ style: { marginLeft: 0 } }}
                  />
                </Tooltip>
                {/* 只有一项时，右侧的"体积"就是合计 */}
                {av && items.length > 1 && (
                  <Text size={200} truncate wrap={false} style={{ color: tokens.colorNeutralForeground3, minWidth: 0 }}>
                    合计约 {fmtBytes(total)}
                  </Text>
                )}
              </span>
              <span style={{ display: "flex", gap: 8 }}>
                <Button appearance="secondary" onClick={onCancel}>
                  取消
                </Button>
                <Button appearance="primary" icon={<ArrowDownload20Filled />} disabled={nothing} onClick={confirm}>
                  下载 {items.length} 项
                </Button>
              </span>
            </DialogActions>
          </DialogBody>
        </DialogSurface>
      </Dialog>
    </DraftCtx.Provider>
  );
}
