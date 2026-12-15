/**
 * 设置：左侧分组导航（滚动联动）+ 右侧分组卡片（页面骨架与命名规则共用 TwoPane），改动即时生效、不弹提示
 * （避开竞品 A 每次弹"保存成功"的噪声），失败时才提示。
 *
 * - 影响行为的设置读写 core 的配置（`config.get / set`，点分键），取值由 core 校验；
 * - 纯界面偏好（外观、默认视图、列）存在 `ui.json`（ADR-008）；
 * - 账号、版本、检查更新、自检分别调用 `login.*`、`system.*`。
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Dropdown,
  Input,
  MessageBar,
  MessageBarBody,
  Option,
  Radio,
  RadioGroup,
  Slider,
  SpinButton,
  Spinner,
  Switch,
  Text,
  makeStyles,
  tokens,
  useRestoreFocusTarget,
} from "@fluentui/react-components";
import {
  PaintBrush20Regular,
  Search20Regular,
  ArrowDownload20Regular,
  Attach20Regular,
  Rename20Regular,
  Library20Regular,
  Globe20Regular,
  Person20Regular,
  Wrench20Regular,
  Info20Regular,
  ChevronRight16Regular,
} from "@fluentui/react-icons";
import { openPath } from "@tauri-apps/plugin-opener";
import { useApp, useLoggedIn, useUi } from "../../store";
import { useConfig, useConfigOptional, useConfigValue } from "../../store/config";
import { PaneItem, TwoPane } from "../../components/TwoPane";
import { CONTROL_WIDTH, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { useDownloadOptions } from "../parse/DownloadOptionsDialog";
import { ColumnEditor } from "../parse/treeColumns";
import { AccentPicker, CardStylePicker, StylePicker } from "../../components/Appearance";
import { DirPicker } from "../../components/DirPicker";
import { useNotify } from "../../components/notify";
import { library, system, task } from "../../core/api";
import { describeError, errorText } from "../../core/errors";
import type { CheckStatus, DedupAction, DoctorReport, RootView, UpdateInfo } from "../../core/types.gen";
import {
  AUDIO_QUALITIES,
  AUDIO_QUALITY_LABEL,
  VIDEO_CODECS,
  VIDEO_CODEC_LABEL,
  VIDEO_QUALITIES,
  VIDEO_QUALITY_LABEL,
  firstChoice,
  priorityFrom,
} from "../../model/quality";

const useStyles = makeStyles({
  section: { marginBottom: "28px", scrollMarginTop: "12px" },
  // 从全局搜索跳转过来时，目标设置项闪一下
  flash: {
    animationName: { "0%": { background: "var(--b23-brand-soft)" }, "100%": { background: "transparent" } },
    animationDuration: "1.6s",
    animationTimingFunction: "ease-out",
  },
});

const SECTIONS = [
  { id: "appearance", title: "外观", icon: <PaintBrush20Regular /> },
  { id: "parse", title: "解析", icon: <Search20Regular /> },
  { id: "download", title: "下载", icon: <ArrowDownload20Regular /> },
  { id: "extras", title: "附加内容", icon: <Attach20Regular /> },
  { id: "naming", title: "命名", icon: <Rename20Regular /> },
  { id: "library", title: "媒体库", icon: <Library20Regular /> },
  { id: "network", title: "网络", icon: <Globe20Regular /> },
  { id: "account", title: "账号", icon: <Person20Regular /> },
  { id: "advanced", title: "高级", icon: <Wrench20Regular /> },
  { id: "about", title: "关于", icon: <Info20Regular /> },
];

/** 设置项与分组：统一用 OptionRow / OptionGroup（与下载选项等所有配置项同一样式） */
function Item({ label, desc, children, stacked, subs, subOpen }: { label: string; desc?: string; children?: React.ReactNode; stacked?: boolean; subs?: React.ReactNode; subOpen?: boolean }) {
  return (
    <OptionRow label={label} desc={desc} control={children} stacked={stacked} anchor={label} subOpen={subOpen}>
      {subs}
    </OptionRow>
  );
}

function Section({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  const s = useStyles();
  return (
    <OptionGroup id={`set-${id}`} title={title} className={s.section}>
      {children}
    </OptionGroup>
  );
}

/** 下拉框：选项是 `[值, 文字]`，选中即回调 */
function Dd<T extends string>({ options, value, onChange, width = CONTROL_WIDTH, disabled }: { options: readonly (readonly [T, string])[]; value: T; onChange: (v: T) => void; width?: number; disabled?: boolean }) {
  const text = options.find(([v]) => v === value)?.[1] ?? value;
  return (
    <Dropdown {...fitListbox} disabled={disabled} value={text} selectedOptions={[value]} onOptionSelect={(_, d) => d.optionValue && onChange(d.optionValue as T)} style={{ minWidth: 0, width }}>
      {options.map(([v, t]) => (
        <Option key={v} value={v}>
          {t}
        </Option>
      ))}
    </Dropdown>
  );
}

/** 写一个配置键，失败时提示（界面上的值由 config store 恢复） */
function useSave() {
  const set = useConfig((s) => s.set);
  const notify = useNotify();
  return useCallback((key: string, value: unknown) => void set(key, value).catch((e) => notify.error(e, "设置没有保存")), [set, notify]);
}

/**
 * 下载前查重的选项（草案 03 §6.2）。各情形可选的动作与 core 的 `DedupCase::allowed_actions` 一致；
 * core 没有提供查询它的用例（见 docs/phases/P5-backend-gaps.md），写入时由 core 校验。
 */
const DEDUP_ACTION_LABEL: Record<DedupAction, string> = {
  ask: "每次询问",
  skip: "跳过",
  download_anyway: "仍然下载",
  overwrite: "覆盖",
  new_variant: "另存为新版本",
  replace: "替换旧版本",
  proceed: "照常下载",
  find_first: "先查找文件",
};
const DEDUP_CASES: { key: "same_variant" | "other_variant" | "missing" | "unreachable"; label: string; actions: DedupAction[] }[] = [
  { key: "same_variant", label: "相同版本已在库中", actions: ["ask", "skip", "download_anyway", "overwrite"] },
  { key: "other_variant", label: "库中有其他画质或编码的版本", actions: ["ask", "skip", "new_variant", "replace"] },
  { key: "missing", label: "库中有记录但文件缺失", actions: ["proceed", "skip"] },
  { key: "unreachable", label: "文件所在的磁盘未接入", actions: ["ask", "skip", "download_anyway"] },
];

const DANMAKU_FORMATS = [
  ["ass", "ASS（可在播放器中显示）"],
  ["xml", "XML"],
  ["json", "JSON"],
] as const;
const SUBTITLE_FORMATS = [["srt", "SRT"], ["ass", "ASS"], ["lrc", "LRC"], ["txt", "TXT"], ["json", "JSON"]] as const;
const COVER_FORMATS = [["jpg", "JPG"], ["png", "PNG"], ["webp", "WebP"], ["avif", "AVIF"]] as const;

export function SettingsPage() {
  const s = useStyles();
  const [active, setActive] = useState("appearance");
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const navStyle = useUi((x) => x.navStyle);
  const setNavStyle = useUi((x) => x.setNavStyle);
  const defaultView = useUi((x) => x.defaultView);
  const setDefaultView = useUi((x) => x.setDefaultView);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const setPage = useUi((x) => x.setPage);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  const returnFocus = useRestoreFocusTarget();
  const notify = useNotify();
  const save = useSave();

  // 每次下载前弹出下载选项：纯界面行为，存在下载选项的界面状态里
  const skipNextTime = useDownloadOptions((x) => x.skipNextTime);
  const setDl = useDownloadOptions((x) => x.set);

  const loggedIn = useLoggedIn();
  const auth = useApp((x) => x.auth);
  const logout = useApp((x) => x.logout);
  const version = useApp((x) => x.version);

  const configLoaded = useConfig((x) => x.values !== null);
  const loadConfig = useConfig((x) => x.load);
  const restartRequired = useConfig((x) => x.restartRequired);
  const [configError, setConfigError] = useState<string | null>(null);
  useEffect(() => {
    loadConfig().catch((e) => setConfigError(errorText(e)));
  }, [loadConfig]);

  const defaultDir = useConfigOptional<string>("download.default_dir");
  const [systemDownloads, setSystemDownloads] = useState<string | null>(null);
  useEffect(() => {
    task.defaultOutputDir().then(setSystemDownloads).catch(() => undefined);
  }, []);
  const maxTasks = useConfigValue("download.max_concurrent_tasks", 1);
  const speedLimit = useConfigOptional<number>("download.speed_limit_mib_s");
  const [speedDraft, setSpeedDraft] = useState<number | null>(null);
  const videoPriority = useConfigValue<string[]>("stream.video_quality_priority", []);
  const audioPriority = useConfigValue<string[]>("stream.audio_quality_priority", []);
  const codecPriority = useConfigValue<string[]>("stream.video_codec_priority", []);
  const fallbackCodec = useConfigValue("download.fallback_other_codec", true);
  const container = useConfigValue<"mp4" | "mkv">("postprocess.container", "mp4");
  const merge = useConfigValue("postprocess.merge", true);
  const danmakuFormats = useConfigValue<string[]>("extras.danmaku_formats", []);
  const subtitles = useConfigValue("extras.subtitles", false);
  const subtitleFormat = useConfigValue("extras.subtitle_format", "srt");
  const embedSubtitles = useConfigValue("extras.embed_subtitles", false);
  const cover = useConfigValue("extras.cover", false);
  const coverFormat = useConfigValue("extras.cover_format", "jpg");
  const embedCover = useConfigValue("extras.embed_cover", false);
  const chapters = useConfigValue("extras.chapters", false);
  const nfo = useConfigValue("extras.nfo", false);
  const jsonMetadata = useConfigValue("extras.json_metadata", false);
  const compat260 = useConfigValue("naming.compat_260", true);
  const restoreSessions = useConfigValue("parse.restore_sessions", false);
  const backgroundResolve = useConfigValue("parse.background_resolve", false);
  const dedup = useConfigValue<Record<string, DedupAction>>("library.dedup", {});
  const proxyMode = useConfigValue<"system" | "disabled" | "manual">("network.proxy.mode", "system");
  const proxyUrl = useConfigOptional<string>("network.proxy.url");
  const proxyUser = useConfigOptional<string>("network.proxy.username");
  const [proxyDraft, setProxyDraft] = useState<{ url: string; user: string } | null>(null);
  const ffmpegSource = useConfigValue<"bundled" | "system" | "custom">("postprocess.ffmpeg_source", "bundled");
  const ffmpegDir = useConfigOptional<string>("postprocess.ffmpeg_dir");
  const includePrerelease = useConfigValue("update.include_prerelease", false);

  const [roots, setRoots] = useState<RootView[] | null>(null);
  useEffect(() => {
    library.roots().then(setRoots).catch(() => setRoots([]));
  }, []);

  const [update, setUpdate] = useState<{ busy: boolean; info?: UpdateInfo; error?: string }>({ busy: false });
  const checkUpdate = () => {
    setUpdate({ busy: true });
    system
      .checkUpdate(true)
      .then((info) => setUpdate({ busy: false, info }))
      .catch((e) => setUpdate({ busy: false, error: errorText(e) }));
  };
  const [doctor, setDoctor] = useState<{ open: boolean; report?: DoctorReport; error?: string }>({ open: false });
  const runDoctor = () => {
    setDoctor({ open: true });
    system
      .doctor(false)
      .then((report) => setDoctor({ open: true, report }))
      .catch((e) => setDoctor({ open: true, error: errorText(e) }));
  };
  const openLogs = () =>
    system
      .paths()
      .then((p) => openPath(p.logs))
      .catch((e) => notify.error(e, "打不开日志文件夹"));

  // 点侧栏或从搜索跳过来时，左侧高亮直接定在目标分组上；滚动停下（150 毫秒没有滚动事件）之前不按位置重算，
  // 否则平滑滚动途中高亮会逐组跳过去，末尾几个滚不到顶部的分组也永远不会高亮
  const jumping = useRef(0);
  const holdActive = useCallback(() => {
    clearTimeout(jumping.current);
    jumping.current = window.setTimeout(() => (jumping.current = 0), 150);
  }, []);

  // 全局搜索选中某个设置项：滚动到它并高亮
  useEffect(() => {
    if (searchFocus?.kind !== "setting") return;
    const root = scroller.current;
    if (!root) return;
    const el =
      root.querySelector<HTMLElement>(`[data-setting="${CSS.escape(searchFocus.label)}"]`) ??
      document.getElementById(`set-${searchFocus.section}`);
    setSearchFocus(null);
    if (!el) return;
    setActive(searchFocus.section);
    holdActive();
    root.style.scrollBehavior = "auto";
    el.scrollIntoView({ block: "center" });
    root.style.scrollBehavior = "";
    // makeStyles 给出的是用空格隔开的多个类名，classList 一次只接受一个
    const flash = s.flash.split(" ");
    el.classList.remove(...flash);
    void el.offsetWidth;
    el.classList.add(...flash);
  }, [searchFocus, setSearchFocus, holdActive, s.flash]);

  // 滚动时，高亮标题已经到达上方三成位置的最后一个分组；滚到底时高亮最后一组
  useEffect(() => {
    const root = scroller.current;
    if (!root) return;
    const onScroll = () => {
      if (jumping.current) return holdActive();
      const secs = [...root.querySelectorAll("section")];
      const line = root.getBoundingClientRect().top + root.clientHeight * 0.3;
      const atEnd = root.scrollTop + root.clientHeight >= root.scrollHeight - 2;
      const cur = atEnd ? secs.at(-1) : (secs.filter((x) => x.getBoundingClientRect().top <= line).at(-1) ?? secs[0]);
      if (cur) setActive(cur.id.slice(4));
    };
    root.addEventListener("scroll", onScroll, { passive: true });
    return () => root.removeEventListener("scroll", onScroll);
  }, [holdActive]);

  const videoFirst = firstChoice(VIDEO_QUALITIES, videoPriority);
  const audioFirst = firstChoice(AUDIO_QUALITIES, audioPriority);
  const codecFirst = (codecPriority[0] ?? "AVC") as (typeof VIDEO_CODECS)[number];
  const speedShown = speedDraft ?? speedLimit ?? 0;

  return (
    <TwoPane
      ref={scroller}
      title="设置"
      sideLabel="设置分组"
      smooth
      side={SECTIONS.map((x) => (
        <PaneItem
          key={x.id}
          active={active === x.id}
          icon={x.icon}
          onClick={() => {
            setActive(x.id);
            holdActive();
            document.getElementById(`set-${x.id}`)?.scrollIntoView();
          }}
        >
          {x.title}
        </PaneItem>
      ))}
    >
      {configError && (
        <MessageBar intent="error" style={{ marginBottom: 16 }}>
          <MessageBarBody>读取配置失败：{configError}</MessageBarBody>
        </MessageBar>
      )}
      {restartRequired && (
        <MessageBar intent="info" style={{ marginBottom: 16 }}>
          <MessageBarBody>部分修改（网络、并发参数等）要重新打开程序后才生效。</MessageBarBody>
        </MessageBar>
      )}
      <Section id="appearance" title="外观">
        <Item label="主题风格" stacked>
          <StylePicker />
        </Item>
        <Item label="明暗">
          <RadioGroup layout="horizontal" value={mode} onChange={(_, d) => setMode(d.value as typeof mode)}>
            <Radio value="system" label="跟随系统" />
            <Radio value="light" label="浅色" />
            <Radio value="dark" label="深色" />
          </RadioGroup>
        </Item>
        <Item label="强调色" desc="用于按钮、选中状态和进度条" stacked>
          <AccentPicker />
        </Item>
        <Item label="卡片样式" desc="解析结果中标题的位置" stacked>
          <CardStylePicker />
        </Item>
        <Item label="导航栏" desc="窗口较窄时自动收成窄栏">
          <RadioGroup layout="horizontal" value={navStyle} onChange={(_, d) => setNavStyle(d.value as typeof navStyle)}>
            <Radio value="auto" label="跟随主题风格" />
            <Radio value="rail" label="窄栏" />
            <Radio value="expanded" label="展开" />
          </RadioGroup>
        </Item>
        <Item label="减少动态效果">
          <RadioGroup layout="horizontal" value={motionPref} onChange={(_, d) => setMotion(d.value as typeof motionPref)}>
            <Radio value="system" label="跟随系统" />
            <Radio value="reduce" label="开启" />
            <Radio value="full" label="关闭" />
          </RadioGroup>
        </Item>
      </Section>
      <Section id="parse" title="解析">
        <Item label="默认视图" desc="新开的标签页使用">
          <RadioGroup layout="horizontal" value={defaultView} onChange={(_, d) => setDefaultView(d.value as typeof defaultView)}>
            <Radio value="cards" label="卡片" />
            <Radio value="tree" label="列表" />
          </RadioGroup>
        </Item>
        <Item label="列表视图的列" stacked>
          <ColumnEditor />
        </Item>
        <Item label="每次下载前弹出下载选项" desc="关闭后直接按下面的默认设置下载">
          <Switch checked={!skipNextTime} onChange={(_, d) => setDl({ skipNextTime: !d.checked })} />
        </Item>
        <Item label="重新打开程序时恢复解析标签页" desc="只恢复链接与已加载的页，内容会重新解析">
          <Switch disabled={!configLoaded} checked={restoreSessions} onChange={(_, d) => save("parse.restore_sessions", d.checked)} />
        </Item>
        <Item label="空闲时在后台展开收藏夹等条目" desc="提前取得分P等信息，建任务更快">
          <Switch disabled={!configLoaded} checked={backgroundResolve} onChange={(_, d) => save("parse.background_resolve", d.checked)} />
        </Item>
      </Section>
      <Section id="download" title="下载">
        <Item label="默认保存位置" desc={defaultDir ? undefined : `未设置时保存到系统的“下载”文件夹${systemDownloads ? `：${systemDownloads}` : ""}`}>
          <DirPicker value={defaultDir} placeholder={systemDownloads ?? "系统的“下载”文件夹"} clearable onChange={(p) => save("download.default_dir", p)} />
        </Item>
        <Item label="同时下载的任务数">
          <SpinButton
            disabled={!configLoaded}
            value={maxTasks}
            min={1}
            max={10}
            style={{ width: 100 }}
            onChange={(_, d) => {
              const v = d.value ?? Number(d.displayValue);
              if (Number.isFinite(v) && v >= 1 && v <= 10) save("download.max_concurrent_tasks", Math.round(v));
            }}
          />
        </Item>
        <Item label="限速" desc={speedShown ? `${speedShown} MB/s` : "不限速"}>
          <Slider
            disabled={!configLoaded}
            min={0}
            max={50}
            value={speedShown}
            onChange={(_, d) => setSpeedDraft(d.value)}
            onPointerUp={() => {
              if (speedDraft === null) return;
              save("download.speed_limit_mib_s", speedDraft > 0 ? speedDraft : null);
              setSpeedDraft(null);
            }}
            onKeyUp={() => {
              if (speedDraft === null) return;
              save("download.speed_limit_mib_s", speedDraft > 0 ? speedDraft : null);
              setSpeedDraft(null);
            }}
            style={{ width: CONTROL_WIDTH }}
          />
        </Item>
        <Item label="默认画质" desc="没有这个画质时，用最接近的较低画质；只会下载账号能播放的画质">
          <Dd
            disabled={!configLoaded}
            options={[["auto", "最高可用"], ...VIDEO_QUALITIES.map((q) => [q, VIDEO_QUALITY_LABEL[q]] as const)]}
            value={videoFirst ?? "auto"}
            onChange={(v) => save("stream.video_quality_priority", priorityFrom(VIDEO_QUALITIES, v === "auto" ? null : v))}
          />
        </Item>
        <Item label="默认音质">
          <Dd
            disabled={!configLoaded}
            options={[["auto", "最高可用"], ...AUDIO_QUALITIES.map((q) => [q, AUDIO_QUALITY_LABEL[q]] as const)]}
            value={audioFirst ?? "auto"}
            onChange={(v) => save("stream.audio_quality_priority", priorityFrom(AUDIO_QUALITIES, v === "auto" ? null : v))}
          />
        </Item>
        <Item
          label="优先编码"
          subOpen
          subs={
            <Item label="没有这种编码时换用其他编码">
              <Switch disabled={!configLoaded} checked={fallbackCodec} onChange={(_, d) => save("download.fallback_other_codec", d.checked)} />
            </Item>
          }
        >
          <Dd
            disabled={!configLoaded}
            options={VIDEO_CODECS.map((c) => [c, VIDEO_CODEC_LABEL[c]] as const)}
            value={codecFirst}
            onChange={(v) => save("stream.video_codec_priority", [v, ...VIDEO_CODECS.filter((c) => c !== v)])}
          />
        </Item>
        <Item label="合并视频与音频" desc="关闭后分别保存视频流和音频流" subOpen={merge} subs={
          <Item label="容器格式">
            <Dd options={[["mp4", "MP4"], ["mkv", "MKV"]]} value={container} onChange={(v) => save("postprocess.container", v)} />
          </Item>
        }>
          <Switch disabled={!configLoaded} checked={merge} onChange={(_, d) => save("postprocess.merge", d.checked)} />
        </Item>
      </Section>
      <Section id="extras" title="附加内容">
        <Item
          label="弹幕"
          desc="可以同时保存多种格式"
          subOpen={danmakuFormats.length > 0}
          subs={
            <Item label="格式">
              <div style={{ display: "flex", gap: 4 }}>
                {DANMAKU_FORMATS.map(([v, t]) => (
                  <Checkbox
                    key={v}
                    label={t.replace(/（.*）/, "")}
                    checked={danmakuFormats.includes(v)}
                    onChange={(_, d) => {
                      const next = d.checked ? [...danmakuFormats, v] : danmakuFormats.filter((x) => x !== v);
                      if (next.length) save("extras.danmaku_formats", next);
                    }}
                  />
                ))}
              </div>
            </Item>
          }
        >
          <Switch disabled={!configLoaded} checked={danmakuFormats.length > 0} onChange={(_, d) => save("extras.danmaku_formats", d.checked ? ["ass"] : [])} />
        </Item>
        <Item
          label="字幕"
          desc="UP 主上传的字幕与自动生成的字幕"
          subOpen={subtitles}
          subs={[
            <Item key="fmt" label="格式">
              <Dd options={SUBTITLE_FORMATS} value={subtitleFormat as (typeof SUBTITLE_FORMATS)[number][0]} onChange={(v) => save("extras.subtitle_format", v)} />
            </Item>,
            <Item key="embed" label="嵌入视频文件" desc="只在输出 MKV 时生效">
              <Switch checked={embedSubtitles} onChange={(_, d) => save("extras.embed_subtitles", d.checked)} />
            </Item>,
          ]}
        >
          <Switch disabled={!configLoaded} checked={subtitles} onChange={(_, d) => save("extras.subtitles", d.checked)} />
        </Item>
        <Item
          label="封面图片"
          desc="与视频同名保存"
          subOpen={cover}
          subs={
            <Item label="格式">
              <Dd options={COVER_FORMATS} value={coverFormat as (typeof COVER_FORMATS)[number][0]} onChange={(v) => save("extras.cover_format", v)} />
            </Item>
          }
        >
          <Switch disabled={!configLoaded} checked={cover} onChange={(_, d) => save("extras.cover", d.checked)} />
        </Item>
        <Item label="把封面嵌入视频文件">
          <Switch disabled={!configLoaded} checked={embedCover} onChange={(_, d) => save("extras.embed_cover", d.checked)} />
        </Item>
        <Item label="章节" desc="有分段章节的视频，写入视频文件的章节信息">
          <Switch disabled={!configLoaded} checked={chapters} onChange={(_, d) => save("extras.chapters", d.checked)} />
        </Item>
        <Item label="媒体服务器元数据（NFO）" desc="让 Jellyfin、Kodi 等识别标题、简介和海报">
          <Switch disabled={!configLoaded} checked={nfo} onChange={(_, d) => save("extras.nfo", d.checked)} />
        </Item>
        <Item label="JSON 元数据">
          <Switch disabled={!configLoaded} checked={jsonMetadata} onChange={(_, d) => save("extras.json_metadata", d.checked)} />
        </Item>
      </Section>
      <Section id="naming" title="命名">
        <Item label="命名规则" desc="文件夹和文件名的格式，可以按内容类型分别设置">
          <Button icon={<ChevronRight16Regular />} iconPosition="after" onClick={() => setPage("naming")}>
            管理规则
          </Button>
        </Item>
        <Item label="兼容 260 字符的路径长度限制" desc="路径过长时自动截短，旧版 Windows 程序也能打开">
          <Switch disabled={!configLoaded} checked={compat260} onChange={(_, d) => save("naming.compat_260", d.checked)} />
        </Item>
      </Section>
      <Section id="library" title="媒体库">
        <Item
          label="媒体库文件夹"
          desc={
            roots === null
              ? "正在读取…"
              : roots.length
                ? roots.map((r) => r.label ?? r.path).join("；")
                : "下载的文件会自动加入媒体库"
          }
        >
          <Button onClick={() => setPage("library")}>管理文件夹</Button>
        </Item>
        {DEDUP_CASES.map((c) => (
          <Item key={c.key} label={c.label} desc="下载前检查">
            <Dd
              disabled={!configLoaded}
              options={c.actions.map((a) => [a, DEDUP_ACTION_LABEL[a]] as const)}
              value={dedup[c.key] ?? c.actions[0]}
              onChange={(v) => save(`library.dedup.${c.key}`, v)}
            />
          </Item>
        ))}
      </Section>
      <Section id="network" title="网络">
        <Item
          label="代理"
          desc="修改后重新打开程序生效"
          subOpen={proxyMode === "manual"}
          subs={
            <Item label="代理服务器" desc="HTTP 代理，例如 http://127.0.0.1:7890；需要密码的代理请使用命令行设置">
              <div style={{ display: "flex", gap: 6 }}>
                <Input
                  placeholder="http://主机:端口"
                  value={proxyDraft?.url ?? proxyUrl ?? ""}
                  onChange={(_, d) => setProxyDraft({ url: d.value, user: proxyDraft?.user ?? proxyUser ?? "" })}
                  style={{ width: 200 }}
                />
                <Input
                  placeholder="用户名（可选）"
                  value={proxyDraft?.user ?? proxyUser ?? ""}
                  onChange={(_, d) => setProxyDraft({ url: proxyDraft?.url ?? proxyUrl ?? "", user: d.value })}
                  style={{ width: 130 }}
                />
                <Button
                  disabled={!proxyDraft}
                  onClick={() => {
                    if (!proxyDraft) return;
                    save("network.proxy.url", proxyDraft.url.trim() || null);
                    save("network.proxy.username", proxyDraft.user.trim() || null);
                    setProxyDraft(null);
                  }}
                >
                  保存
                </Button>
              </div>
            </Item>
          }
        >
          <Dd
            disabled={!configLoaded}
            options={[["system", "跟随系统"], ["disabled", "不使用代理"], ["manual", "自定义"]]}
            value={proxyMode}
            onChange={(v) => save("network.proxy.mode", v)}
          />
        </Item>
      </Section>
      <Section id="account" title="账号">
        <Item
          label={loggedIn ? (auth?.uname ?? "已登录") : "未登录"}
          desc={loggedIn ? `${auth?.vip ? "大会员 · " : ""}登录信息保存在系统凭据库中` : "登录后可以下载账号能播放的更高画质"}
        >
          {loggedIn ? (
            // 与"扫码登录"是同一个位置的按钮：登录成功、对话框关闭后，焦点回到这里
            <Button onClick={() => void logout().catch((e) => notify.error(e, "退出登录失败"))} {...returnFocus}>
              退出登录
            </Button>
          ) : (
            <Button appearance="primary" onClick={() => setLoginOpen(true)} {...returnFocus}>
              登录
            </Button>
          )}
        </Item>
      </Section>
      <Section id="advanced" title="高级">
        <Item
          label="FFmpeg"
          desc="用于合并视频和音频"
          subOpen={ffmpegSource === "custom"}
          subs={
            <Item label="FFmpeg 所在的文件夹" desc="ffprobe 也在这个文件夹中查找">
              <DirPicker value={ffmpegDir} placeholder="选择文件夹" onChange={(p) => save("postprocess.ffmpeg_dir", p)} />
            </Item>
          }
        >
          <Dd
            disabled={!configLoaded}
            options={[["bundled", "随应用附带"], ["system", "系统中已安装的"], ["custom", "指定文件夹"]]}
            value={ffmpegSource}
            onChange={(v) => save("postprocess.ffmpeg_source", v)}
          />
        </Item>
        <Item label="诊断" desc="检查网络、凭据库、FFmpeg 与数据目录；日志不含登录凭据">
          <Button onClick={runDoctor}>运行自检</Button>
          <Button onClick={() => void openLogs()}>打开日志文件夹</Button>
        </Item>
      </Section>
      <Section id="about" title="关于">
        <Item
          label="Bili23 Downloader"
          desc={`版本 ${version?.version ?? "…"}${version ? ` · ${version.os} ${version.arch}` : ""} · 开源许可：GPL-3.0`}
          subOpen
          subs={
            <Item label="检查预发布版本">
              <Switch disabled={!configLoaded} checked={includePrerelease} onChange={(_, d) => save("update.include_prerelease", d.checked)} />
            </Item>
          }
        >
          {update.busy ? <Spinner size="tiny" /> : null}
          {update.info && (
            <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
              {update.info.should_update ? `有新版本 ${update.info.version}` : "已是最新版本"}
            </Text>
          )}
          {update.error && (
            <Text size={200} style={{ color: tokens.colorPaletteRedForeground1 }}>
              {update.error}
            </Text>
          )}
          <Button disabled={update.busy} onClick={checkUpdate}>
            检查更新
          </Button>
        </Item>
      </Section>
      <DoctorDialog state={doctor} onClose={() => setDoctor({ open: false })} />
    </TwoPane>
  );
}

const DOCTOR_STATUS: Record<CheckStatus, string> = { ok: "正常", warn: "注意", fail: "异常", skipped: "跳过" };
const DOCTOR_NAME: Record<string, string> = {
  secret_store: "系统凭据库",
  engine_lock: "数据目录",
  network: "网络连接",
  update: "更新服务",
  ffmpeg: "FFmpeg",
  ffmpeg_components: "FFmpeg 组件",
  ffprobe: "ffprobe",
  proxy: "代理",
};

function DoctorDialog({ state, onClose }: { state: { open: boolean; report?: DoctorReport; error?: string }; onClose: () => void }) {
  return (
    <Dialog open={state.open} onOpenChange={(_, d) => !d.open && onClose()}>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>自检</DialogTitle>
          <DialogContent>
            {!state.report && !state.error && <Spinner label="正在检查…" />}
            {state.error && <Text>{state.error}</Text>}
            {state.report && (
              <div style={{ display: "grid", gap: 6 }}>
                {state.report.checks.map((c) => (
                  <div key={c.id} style={{ display: "grid", gridTemplateColumns: "56px 1fr", gap: 8 }}>
                    <Text weight="semibold">{DOCTOR_STATUS[c.status]}</Text>
                    <Text>
                      {DOCTOR_NAME[c.id] ?? c.id}
                      {c.error ? `：${describeError(c.error)}` : ""}
                    </Text>
                  </div>
                ))}
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={onClose}>
              关闭
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
