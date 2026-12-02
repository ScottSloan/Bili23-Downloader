/**
 * 下载选项对话框（延续 2.x 的弹出式对话框：媒体 / 附加内容 / 保存 三页，顶部切换）。
 * 点"下载"时先弹出它，确认后再做查重与建任务。
 *
 * 媒体页可以预览媒体信息：选一集作为"预览来源"（默认是链接指向的那一集），获取后列出当前账号可用的画质、音质、编码，
 * 并显示分辨率、帧率、码率、体积估计。只列出当前账号能播放的档位（ADR-000 R4）；拿到的若只是试看片段，明确标出。
 *
 * demo 中的媒体信息是模拟的；P5 改为调用 core 的 `media.stream_options`（以及建任务前的 `task.create` 选项校验）。
 */
import { useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import {
  Badge,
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
import { motion } from "motion/react";
import type { ParseItem } from "../../mock/parse";
import { fmtBytes } from "../../mock/rand";
import { SAMPLES } from "../../mock/naming";
import { useNaming, useUi } from "../../store";
import { fakePath } from "../naming/fakeRender";
import { Cover } from "../../components/Cover";
import { OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { enter } from "../../theme/motion";

// ---------- 选项（前端草稿；"记住为默认"时写回设置） ----------

export type Codec = "AVC" | "HEVC" | "AV1";

interface Opts {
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
  ruleId: string | null;
  skipNextTime: boolean;
  set: (p: Partial<Opts>) => void;
}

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
  ruleId: null,
  skipNextTime: false,
  set: (p) => set(p),
}));

/** Dock 上显示的选项摘要 */
export function useOptionChips(kind: string): string[] {
  const o = useDownloadOptions();
  const rules = useNaming((x) => x.rules);
  const rule = rules.find((r) => r.id === o.ruleId) ?? rules.find((r) => r.appliesTo === kind) ?? rules[rules.length - 1];
  const chips = [o.quality === "auto" ? "最高可用画质" : o.quality];
  if (o.codec !== "auto") chips.push(o.codec);
  if (!o.video) chips.push("仅音频");
  if (o.danmaku) chips.push("弹幕");
  if (o.subtitle) chips.push("字幕");
  if (o.nfo) chips.push("NFO");
  chips.push(rule.name);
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
const CODEC_TIP: Record<Codec, string> = {
  AVC: "体积最大，兼容性最好",
  HEVC: "体积较小，部分老设备不支持",
  AV1: "体积最小，兼容性最差",
};
const sizeOf = (kbps: number, sec: number) => (kbps * 1000 * sec) / 8;

// ---------- 样式 ----------

const useStyles = makeStyles({
  surface: { maxWidth: "880px", width: "calc(100vw - 48px)" },
  body: { display: "grid", gridTemplateColumns: "minmax(0,1fr) 260px", gap: "16px", minHeight: "460px" },
  pageScroll: { maxHeight: "min(520px, calc(100vh - 260px))", overflowY: "auto", paddingRight: "4px", display: "grid", gap: "12px", alignContent: "start" },
  side: { display: "grid", gap: "10px", alignContent: "start", padding: "12px", borderRadius: "var(--b23-r-l)", background: tokens.colorNeutralBackground2, border: "1px solid var(--b23-stroke)" },
  kv: { display: "grid", gridTemplateColumns: "auto 1fr", gap: "4px 12px", fontSize: tokens.fontSizeBase200 },
  k: { color: tokens.colorNeutralForeground3 },
  v: { fontVariantNumeric: "tabular-nums", textAlign: "right" },
  bar: { height: "8px", borderRadius: "4px", background: "var(--b23-brand)" },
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
  codecOn: { border: "1px solid var(--b23-brand)", boxShadow: "0 0 0 1px var(--b23-brand)", background: "var(--b23-brand-softer)" },
  path: { fontFamily: tokens.fontFamilyMonospace, fontSize: "12px", lineHeight: "18px", padding: "6px 8px", borderRadius: "var(--b23-r-s)", background: tokens.colorNeutralBackground3, wordBreak: "break-all" },
});

// ---------- 组件 ----------

export function DownloadOptionsDialog({
  open,
  items,
  kind,
  sessionTitle,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  items: ParseItem[];
  kind: string;
  sessionTitle: string;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const s = useStyles();
  const o = useDownloadOptions();
  const rules = useNaming((x) => x.rules);
  const [tab, setTab] = useState<"media" | "extras" | "save">("media");
  const initialSource = useMemo(() => (items.find((i) => i.isTarget) ?? items[0])?.id ?? "", [items]);
  const [sourceId, setSourceId] = useState(initialSource);
  const [fetching, setFetching] = useState(true);
  const source = items.find((i) => i.id === sourceId) ?? items[0];

  // 换预览来源时，模拟一次"获取媒体信息"
  useEffect(() => {
    if (!open) return;
    setFetching(true);
    const t = setTimeout(() => setFetching(false), 700);
    return () => clearTimeout(t);
  }, [open, sourceId]);
  useEffect(() => {
    if (open) {
      setSourceId(initialSource);
      setTab("media");
    }
  }, [open, initialSource]);

  const stream = o.quality === "auto" ? VIDEO[0] : (VIDEO.find((v) => v.label === o.quality) ?? VIDEO[0]);
  const codec: Codec = o.codec === "auto" ? "AVC" : (stream.kbps[o.codec] ? o.codec : "HEVC");
  const fallback = o.codec !== "auto" && !stream.kbps[o.codec];
  const audio = o.audio === "auto" ? AUDIO[0] : (AUDIO.find((a) => a.label === o.audio) ?? AUDIO[0]);
  const dur = source?.duration ?? 0;
  const vSize = o.video ? sizeOf(stream.kbps[codec] ?? 0, dur) : 0;
  const aSize = o.audioStream ? sizeOf(audio.kbps, dur) : 0;
  const totalDur = items.reduce((n, i) => n + i.duration, 0);
  const total = o.video || o.audioStream ? ((vSize + aSize) / Math.max(1, dur)) * totalDur : 0;
  const maxCodecKbps = Math.max(...Object.values(stream.kbps).map((x) => x ?? 0));
  const rule = rules.find((r) => r.id === o.ruleId) ?? rules.find((r) => r.appliesTo === kind) ?? rules[rules.length - 1];
  const nothing = !o.video && !o.audioStream && !o.danmaku && !o.subtitle && !o.cover && !o.nfo;

  const media = (
    <>
      <OptionGroup>
        <OptionRow
          label="预览来源"
          desc="其他条目按同样的偏好选择，没有所选档位时用最接近的较低档位"
          control={
            <Dropdown {...fitListbox}
              value={source ? `#${source.order} ${source.title}` : ""}
              selectedOptions={[sourceId]}
              onOptionSelect={(_, d) => d.optionValue && setSourceId(d.optionValue)}
              style={{ minWidth: 0, width: 220 }}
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

      <OptionGroup>
        <OptionRow
          label={
            <span style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
              画质{fetching && <Spinner size="extra-tiny" />}
            </span>
          }
          desc={`当前账号可用 ${VIDEO.length} 档`}
          control={
            <Dropdown {...fitListbox}
              disabled={fetching || !o.video}
              value={o.quality === "auto" ? `最高可用（${VIDEO[0].label}）` : o.quality}
              selectedOptions={[o.quality]}
              onOptionSelect={(_, d) => o.set({ quality: d.optionValue ?? "auto" })}
              style={{ minWidth: 0, width: 220 }}
            >
              <Option value="auto" text={`最高可用（${VIDEO[0].label}）`}>
                最高可用（{VIDEO[0].label}）
              </Option>
              {VIDEO.map((v) => (
                <Option key={v.label} value={v.label} text={v.label}>
                  <span style={{ display: "flex", justifyContent: "space-between", width: "100%", gap: 12 }}>
                    <span>{v.label}</span>
                    <span style={{ opacity: 0.6, fontSize: 12 }}>
                      {v.res} · {v.fps} fps · 约 {fmtBytes(sizeOf(v.kbps.AVC ?? 0, dur))}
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
              style={{ minWidth: 0, width: 220 }}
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
              "按优先级自动选择，默认 AVC"
            ) : (
              "指定编码；这一档没有时自动换用其他编码"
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
              {(["AVC", "HEVC", "AV1"] as Codec[]).map((c) => {
                const k = stream.kbps[c];
                return (
                  <button key={c} className={mergeClasses(s.codec, codec === c && s.codecOn)} disabled={!k || fetching || !o.video} onClick={() => o.set({ codec: c })}>
                    <Text weight="semibold">{c}</Text>
                    <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
                      {CODEC_TIP[c]}
                    </Text>
                    <Text size={200} style={{ fontVariantNumeric: "tabular-nums" }}>
                      {k ? `本集约 ${fmtBytes(sizeOf(k, dur))}` : "这个画质没有此编码"}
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
          desc="视频流和音频流都下载时可用"
          control={<Switch checked={o.merge} disabled={!o.video || !o.audioStream} onChange={(_, d) => o.set({ merge: d.checked })} />}
        />
      </OptionGroup>
    </>
  );

  const fmtDropdown = (key: "danmakuFmt" | "subtitleFmt" | "coverFmt", fmts: string[]) => (
    <Dropdown {...fitListbox} value={o[key]} selectedOptions={[o[key]]} onOptionSelect={(_, d) => o.set({ [key]: d.optionValue } as Partial<Opts>)} style={{ minWidth: 0, width: 160 }}>
      {fmts.map((f) => (
        <Option key={f} value={f}>
          {f}
        </Option>
      ))}
    </Dropdown>
  );

  const extras = (
    <OptionGroup>
      <OptionRow label="弹幕" desc="可在播放器中显示" control={<Switch checked={o.danmaku} onChange={(_, d) => o.set({ danmaku: d.checked })} />} subOpen={o.danmaku}>
        <OptionRow label="格式" control={fmtDropdown("danmakuFmt", ["ASS", "XML"])} />
      </OptionRow>
      <OptionRow
        label="字幕"
        desc="UP 主上传的字幕与自动生成的字幕"
        control={<Switch checked={o.subtitle} onChange={(_, d) => o.set({ subtitle: d.checked })} />}
        subOpen={o.subtitle}
      >
        <OptionRow label="格式" control={fmtDropdown("subtitleFmt", ["SRT", "ASS", "VTT"])} />
        <OptionRow
          label="语言"
          control={
            <Dropdown {...fitListbox}
              value={o.subtitleLang}
              selectedOptions={[o.subtitleLang]}
              onOptionSelect={(_, d) => o.set({ subtitleLang: d.optionValue ?? o.subtitleLang })}
              style={{ minWidth: 0, width: 160 }}
            >
              {["全部可用语言", "仅简体中文", "简体中文 + 英文"].map((f) => (
                <Option key={f} value={f}>
                  {f}
                </Option>
              ))}
            </Dropdown>
          }
        />
      </OptionRow>
      <OptionRow label="封面图片" desc="与视频同名保存" control={<Switch checked={o.cover} onChange={(_, d) => o.set({ cover: d.checked })} />} subOpen={o.cover}>
        <OptionRow label="格式" control={fmtDropdown("coverFmt", ["JPG", "PNG", "WebP"])} />
      </OptionRow>
      <OptionRow label="章节" desc="有分段章节的视频，写入视频文件的章节信息" control={<Switch checked={o.chapters} onChange={(_, d) => o.set({ chapters: d.checked })} />} />
      <OptionRow label="媒体服务器元数据（NFO）" desc="让 Jellyfin、Kodi 等识别标题、简介和海报" control={<Switch checked={o.nfo} onChange={(_, d) => o.set({ nfo: d.checked })} />} />
    </OptionGroup>
  );

  const samples = items.slice(0, 3).map((it) => ({
    ...SAMPLES[0],
    leaf_title: it.title,
    episode_title: it.title.replace(/^第 \d+ 话 /, ""),
    episode_number: /^第 (\d+) 话/.exec(it.title)?.[1] ?? "",
    order: String(it.order),
  }));

  const save = (
    <>
      <OptionGroup>
        <OptionRow
          label="保存到"
          control={
            <Input
              value={o.dir}
              onChange={(_, d) => o.set({ dir: d.value })}
              style={{ width: 260 }}
              contentAfter={<Button appearance="transparent" size="small" icon={<Folder20Regular />} aria-label="选择文件夹" />}
            />
          }
        />
        <OptionRow
          label="命名规则"
          desc={
            <>
              用于{kind || "全部类型"}；要新建或修改规则，请到 <Link onClick={() => useUi.getState().setPage("naming")}>设置 › 命名规则</Link>
            </>
          }
          control={
            <Dropdown {...fitListbox} value={rule.name} selectedOptions={[rule.id]} onOptionSelect={(_, d) => o.set({ ruleId: d.optionValue ?? null })} style={{ minWidth: 0, width: 220 }}>
              {rules.map((r) => (
                <Option key={r.id} value={r.id} text={r.name}>
                  {r.name}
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
              {samples.map((sm, i) => (
                <div key={i} className={s.path}>
                  {o.dir}\{fakePath(rule, sm).replace(/\//g, "\\")}
                </div>
              ))}
            </>
          }
        />
      </OptionGroup>
      <OptionGroup>
        <OptionRow label="保存为全局设置" desc="写入设置 → 下载，之后的下载都默认使用这些选项" control={<Switch />} />
      </OptionGroup>
    </>
  );

  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onCancel()}>
      <DialogSurface className={s.surface}>
        <DialogBody>
          <DialogTitle>下载选项</DialogTitle>
          <DialogContent>
            <TabList selectedValue={tab} onTabSelect={(_, d) => setTab(d.value as typeof tab)} style={{ marginBottom: 12 }}>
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
              <div className={s.pageScroll}>{tab === "media" ? media : tab === "extras" ? extras : save}</div>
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
                      <span className={s.k}>容器</span>
                      <span className={s.v}>{o.video && o.audioStream && o.merge ? "MP4" : "分开保存"}</span>
                      <span className={s.k}>本集</span>
                      <span className={s.v}>约 {fmtBytes(vSize + aSize)}</span>
                    </div>
                    {o.video && (
                      <div style={{ display: "grid", gap: 4 }}>
                        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
                          各编码体积对比（本集）
                        </Text>
                        {(["AVC", "HEVC", "AV1"] as Codec[]).map((c) =>
                          stream.kbps[c] ? (
                            <div key={c} style={{ display: "grid", gridTemplateColumns: "40px 1fr 64px", gap: 6, alignItems: "center", fontSize: 12 }}>
                              <span>{c}</span>
                              <motion.span
                                className={s.bar}
                                style={{ opacity: c === codec ? 1 : 0.35 }}
                                animate={{ width: `${((stream.kbps[c] ?? 0) / maxCodecKbps) * 100}%` }}
                                transition={enter}
                              />
                              <span style={{ textAlign: "right", fontVariantNumeric: "tabular-nums" }}>{fmtBytes(sizeOf(stream.kbps[c] ?? 0, dur))}</span>
                            </div>
                          ) : null,
                        )}
                      </div>
                    )}
                    <Badge appearance="tint" color="success" shape="rounded" style={{ justifySelf: "start" }}>
                      完整视频（非试看片段）
                    </Badge>
                  </>
                )}
              </aside>
            </div>
          </DialogContent>
          <DialogActions fluid position="start" style={{ gridColumn: "1 / -1", width: "100%", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ display: "flex", alignItems: "center", gap: 16, minWidth: 0 }}>
              {/* 三页都能看到：关掉后点"下载"直接用当前选项，可在 设置 → 解析 中改回 */}
              <Switch
                checked={!o.skipNextTime}
                onChange={(_, d) => o.set({ skipNextTime: !d.checked })}
                label="每次下载前弹出"
                indicator={{ style: { marginLeft: 0 } }}
                title="关闭后点“下载”直接使用这些选项；可在 设置 → 解析 中重新打开"
              />
              <Text size={200} truncate wrap={false} style={{ color: tokens.colorNeutralForeground3, minWidth: 0 }}>
                {sessionTitle} · 共 {items.length} 项 · 约 {fmtBytes(total)}
              </Text>
            </span>
            <span style={{ display: "flex", gap: 8 }}>
              <Button appearance="secondary" onClick={onCancel}>
                取消
              </Button>
              <Button appearance="primary" icon={<ArrowDownload20Filled />} disabled={nothing} onClick={onConfirm}>
                开始下载 {items.length} 项
              </Button>
            </span>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
