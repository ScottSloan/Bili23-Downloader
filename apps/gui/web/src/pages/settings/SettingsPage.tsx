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
  MessageBar,
  MessageBarBody,
  Option,
  Radio,
  RadioGroup,
  Slider,
  Spinner,
  Switch,
  Text,
  makeStyles,
  tokens,
  useRestoreFocusTarget,
} from "@fluentui/react-components";
import {
  PaintBrush20Regular,
  Desktop20Regular,
  Search20Regular,
  ArrowDownload20Regular,
  Attach20Regular,
  Rename20Regular,
  Library20Regular,
  Globe20Regular,
  Bot20Regular,
  Person20Regular,
  Wrench20Regular,
  Info20Regular,
  ChevronRight16Regular,
} from "@fluentui/react-icons";
import { save as saveFile } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useApp, useLoggedIn, useMicaSupported, useUi } from "../../store";
import { COVER_FORMATS, DANMAKU_FORMATS, SUBTITLE_FORMATS } from "../../model/extras";
import { DEDUP_ACTION_LABEL, useDedupCases } from "../../model/dedup";
import { useConfig, useConfigOptional, useConfigValue } from "../../store/config";
import { PaneItem, TwoPane } from "../../components/TwoPane";
import { CONTROL_WIDTH, CONTROL_WIDTH_WIDE, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { ColumnEditor } from "../parse/treeColumns";
import { AccentPicker, CardStylePicker, StylePicker } from "../../components/Appearance";
import { DirPicker, pickDirectory } from "../../components/DirPicker";
import { useNotify } from "../../components/notify";
import { clipboard, library, system, task } from "../../core/api";
import { describeError, errorText } from "../../core/errors";
import { PolicyLinks } from "../../dialogs/Policies";
import { checkUpdate } from "../../dialogs/UpdateDialog";
import { ConfigTransfer } from "./ConfigTransfer";
import { DesktopSection, MicaItem } from "./DesktopSection";
import { McpSection } from "./McpSection";
import { ProxyFields } from "./ProxyFields";
import { AssStyleButton } from "./AssStyleDialog";
import { ListItem, NumberBox, NumberItem, TextItem } from "./ConfigItems";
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
import { tr } from "../../i18n";

const useStyles = makeStyles({
  section: { marginBottom: "28px", scrollMarginTop: "12px" },
  // 从全局搜索跳转过来时，目标设置项闪一下
  flash: {
    animationName: { "0%": { background: "var(--b23-brand-soft)" }, "100%": { background: "transparent" } },
    animationDuration: "1.6s",
    animationTimingFunction: "ease-out",
  },
});

type LanguagePref = "auto" | "zh-CN" | "zh-TW" | "en-US";
/** 语言名用各自的文字写，换错语言也认得出来 */
const LANGUAGES = [
  ["auto", tr`跟随系统`],
  ["zh-CN", "简体中文"], // i18n-ignore
  ["zh-TW", "繁體中文"], // i18n-ignore
  ["en-US", "English"],
] as const;
const ZOOMS = [0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2].map((z) => [String(z), `${Math.round(z * 100)}%`] as const);

const SECTIONS = [
  { id: "appearance", title: tr`外观`, icon: <PaintBrush20Regular /> },
  { id: "desktop", title: tr`窗口与通知`, icon: <Desktop20Regular /> },
  { id: "parse", title: tr`解析`, icon: <Search20Regular /> },
  { id: "download", title: tr`下载`, icon: <ArrowDownload20Regular /> },
  { id: "extras", title: tr`附加内容`, icon: <Attach20Regular /> },
  { id: "naming", title: tr`命名`, icon: <Rename20Regular /> },
  { id: "library", title: tr`媒体库`, icon: <Library20Regular /> },
  { id: "network", title: tr`网络`, icon: <Globe20Regular /> },
  { id: "account", title: tr`账号`, icon: <Person20Regular /> },
  { id: "mcp", title: tr`AI 助手`, icon: <Bot20Regular /> },
  { id: "advanced", title: tr`高级`, icon: <Wrench20Regular /> },
  { id: "about", title: tr`关于`, icon: <Info20Regular /> },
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
  return useCallback((key: string, value: unknown) => void set(key, value).catch((e) => notify.error(e, tr`设置没有保存`)), [set, notify]);
}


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
  const mica = useMicaSupported();
  const setPage = useUi((x) => x.setPage);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  const returnFocus = useRestoreFocusTarget();
  const notify = useNotify();
  const save = useSave();

  // 每次下载前弹出下载选项：纯界面行为，存在下载选项的界面状态里
  const askOptions = useUi((x) => x.askDownloadOptions);
  const setAskOptions = useUi((x) => x.setAskDownloadOptions);

  const confirmAnonymous = useUi((x) => x.confirmAnonymous);
  const setConfirmAnonymous = useUi((x) => x.setConfirmAnonymous);

  const clipboardWatch = useUi((x) => x.clipboardWatch);
  const { clipboardOptions, setClipboardOptions } = useUi();
  const toggleClipboardWatch = async (on: boolean) => {
    // 打开时剪贴板里已有的内容不算，否则会立刻离开设置页去解析
    if (on) await clipboard.markSeen().catch((e: unknown) => console.warn("读取剪贴板失败", e));
    useUi.getState().setClipboardWatch(on);
  };

  const loggedIn = useLoggedIn();
  const auth = useApp((x) => x.auth);
  const logout = useApp((x) => x.logout);
  const version = useApp((x) => x.version);

  const setConfig = useConfig((x) => x.set);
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
  const keepOriginal = useConfigValue<"none" | "video" | "audio" | "both">("postprocess.keep_original_streams", "none");
  const danmakuFormats = useConfigValue<string[]>("extras.danmaku_formats", []);
  const subtitles = useConfigValue("extras.subtitles", false);
  const subtitleFormat = useConfigValue("extras.subtitle_format", "srt");
  const embedSubtitles = useConfigValue("extras.embed_subtitles", false);
  const embedDanmaku = useConfigValue("extras.embed_danmaku", false);
  const m4aToMp3 = useConfigValue("postprocess.m4a_to_mp3", false);
  const cover = useConfigValue("extras.cover", false);
  const coverFormat = useConfigValue("extras.cover_format", "jpg");
  const embedCover = useConfigValue("extras.embed_cover", false);
  const chapters = useConfigValue("extras.chapters", false);
  const nfo = useConfigValue("extras.nfo", false);
  const jsonMetadata = useConfigValue("extras.json_metadata", false);
  const compat260 = useConfigValue("naming.compat_260", true);
  const defaultSelection = useConfigValue<"target" | "main" | "all" | "none">("parse.default_selection", "target");
  const restoreSessions = useConfigValue("parse.restore_sessions", false);
  const backgroundResolve = useConfigValue("parse.background_resolve", false);
  const dedupCases = useDedupCases();
  const libraryWatch = useConfigValue("library.watch", true);
  const backgroundCheck = useConfigValue("library.background_check", false);
  const dedup = useConfigValue<Record<string, DedupAction>>("library.dedup", {});
  const proxyMode = useConfigValue<"system" | "disabled" | "manual">("network.proxy.mode", "system");
  // 选了"自定义"但还没填地址时 core 不接受，先只在界面上展开填写的位置
  const [proxyDraft, setProxyDraft] = useState(false);
  const proxyUrl = useConfigOptional<string>("network.proxy.url");
  const proxyShown = proxyDraft ? "manual" : proxyMode;
  const ffmpegSource = useConfigValue<"bundled" | "system" | "custom">("postprocess.ffmpeg_source", "bundled");
  const chooseFfmpegDir = async () => {
    const dir = await pickDirectory(tr`选择 FFmpeg 所在的文件夹`, ffmpegDir);
    if (!dir) return;
    try {
      await setConfig("postprocess.ffmpeg_dir", dir);
      await setConfig("postprocess.ffmpeg_source", "custom");
    } catch (e) {
      notify.error(e, tr`设置没有保存`);
    }
  };
  const ffmpegDir = useConfigOptional<string>("postprocess.ffmpeg_dir");
  const includePrerelease = useConfigValue("update.include_prerelease", false);

  const language = useConfigValue<LanguagePref>("ui.language", "auto");
  const { zoom, setZoom, keepHistory, setKeepHistory } = useUi();
  const changeLanguage = async (v: LanguagePref) => {
    if (v === language) return;
    try {
      await setConfig("ui.language", v);
      location.reload();
    } catch (e) {
      notify.error(e, tr`设置没有保存`);
    }
  };

  const [roots, setRoots] = useState<RootView[] | null>(null);
  useEffect(() => {
    library.roots().then(setRoots).catch(() => setRoots([]));
  }, []);

  const [update, setUpdate] = useState<{ busy: boolean; info?: UpdateInfo; error?: string }>({ busy: false });
  const runUpdateCheck = () => {
    setUpdate({ busy: true });
    checkUpdate(true)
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
  const [bundling, setBundling] = useState(false);
  const exportDiagnostics = async () => {
    const day = new Date().toLocaleDateString("sv");
    const path = await saveFile({ title: tr`导出诊断包`, defaultPath: `bili23-diagnostics-${day}.zip`, filters: [{ name: "ZIP", extensions: ["zip"] }] });
    if (!path) return;
    setBundling(true);
    try {
      const r = await system.doctorBundle(path);
      notify.info(tr`诊断包已导出`, tr`日志里可能有视频标题和链接，公开发送前请先看一遍`, "success");
      await revealItemInDir(r.path);
    } catch (e) {
      notify.error(e, tr`诊断包没有导出`);
    } finally {
      setBundling(false);
    }
  };
  const openLogs = () =>
    system.openFolder("logs").catch((e) => notify.error(e, tr`打不开日志文件夹`));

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
      title={tr`设置`}
      sideLabel={tr`设置分组`}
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
          <MessageBarBody>{tr`读取配置失败：${configError}`}</MessageBarBody>
        </MessageBar>
      )}
      {restartRequired && (
        <MessageBar intent="info" style={{ marginBottom: 16 }}>
          <MessageBarBody>{tr`部分修改（网络、并发参数等）要重新打开程序后才生效。`}</MessageBarBody>
        </MessageBar>
      )}
      <Section id="appearance" title={tr`外观`}>
        <Item label={tr`主题风格`} stacked>
          <StylePicker />
        </Item>
        <Item label={tr`明暗`}>
          <RadioGroup layout="horizontal" value={mode} onChange={(_, d) => setMode(d.value as typeof mode)}>
            <Radio value="system" label={tr`跟随系统`} />
            <Radio value="light" label={tr`浅色`} />
            <Radio value="dark" label={tr`深色`} />
          </RadioGroup>
        </Item>
        <Item label={tr`强调色`} desc={tr`用于按钮、选中状态和进度条`} stacked>
          <AccentPicker />
        </Item>
        <Item label={tr`卡片样式`} desc={tr`解析结果中标题的位置`} stacked>
          <CardStylePicker />
        </Item>
        <Item label={tr`导航栏`} desc={tr`窗口较窄时自动收成窄栏`}>
          <RadioGroup layout="horizontal" value={navStyle} onChange={(_, d) => setNavStyle(d.value as typeof navStyle)}>
            <Radio value="auto" label={tr`跟随主题风格`} />
            <Radio value="rail" label={tr`窄栏`} />
            <Radio value="expanded" label={tr`宽栏`} />
          </RadioGroup>
        </Item>
        <Item label={tr`语言`} desc={tr`更改后界面会重新载入`}>
          <Dd options={LANGUAGES} value={language} disabled={!configLoaded} onChange={(v) => void changeLanguage(v)} />
        </Item>
        <Item label={tr`界面缩放`}>
          <Dd options={ZOOMS} value={String(zoom)} onChange={(v) => setZoom(Number(v))} />
        </Item>
        {mica && <MicaItem />}
        <Item label={tr`减少动态效果`}>
          <RadioGroup layout="horizontal" value={motionPref} onChange={(_, d) => setMotion(d.value as typeof motionPref)}>
            <Radio value="system" label={tr`跟随系统`} />
            <Radio value="reduce" label={tr`开`} />
            <Radio value="full" label={tr`关`} />
          </RadioGroup>
        </Item>
      </Section>
      <DesktopSection className={s.section} />
      <Section id="parse" title={tr`解析`}>
        <Item label={tr`默认视图`} desc={tr`新开的标签页使用`}>
          <RadioGroup layout="horizontal" value={defaultView} onChange={(_, d) => setDefaultView(d.value as typeof defaultView)}>
            <Radio value="cards" label={tr`卡片`} />
            <Radio value="tree" label={tr`列表`} />
          </RadioGroup>
        </Item>
        <Item label={tr`列表视图的列`} stacked>
          <ColumnEditor />
        </Item>
        <Item label={tr`默认勾选`} desc={tr`解析完成后自动勾选哪些条目`}>
          <Dd
            disabled={!configLoaded}
            width={CONTROL_WIDTH_WIDE}
            options={[["target", tr`链接指向的条目`], ["main", tr`全部，番剧只选正片`], ["all", tr`全部`], ["none", tr`不勾选`]]}
            value={defaultSelection}
            onChange={(v) => save("parse.default_selection", v)}
          />
        </Item>
        <Item label={tr`每次下载前弹出下载选项`} desc={tr`关闭后直接按下面的默认设置下载`}>
          <Switch checked={askOptions} onChange={(_, d) => setAskOptions(d.checked)} />
        </Item>
        <Item label={tr`未登录时下载前先确认`} desc={tr`未登录只能下载较低的画质`}>
          <Switch checked={confirmAnonymous} onChange={(_, d) => setConfirmAnonymous(d.checked)} />
        </Item>
        <Item label={tr`识别剪贴板中的链接`} desc={tr`复制 B 站链接、分享文案或 BV 号后，回到窗口时在新标签页中解析`}>
          <Switch checked={clipboardWatch} onChange={(_, d) => void toggleClipboardWatch(d.checked)} />
        </Item>
        <Item label={tr`剪贴板中的链接解析后弹出下载选项`}>
          <Switch disabled={!clipboardWatch} checked={clipboardWatch && clipboardOptions} onChange={(_, d) => setClipboardOptions(d.checked)} />
        </Item>
        <Item label={tr`保留解析记录`} desc={tr`在新标签页里列出解析过的链接；关闭时清除已有的记录`}>
          <Switch checked={keepHistory} onChange={(_, d) => setKeepHistory(d.checked)} />
        </Item>
        <Item label={tr`重新打开程序时恢复解析标签页`} desc={tr`只恢复链接与已加载的页，内容会重新解析`}>
          <Switch disabled={!configLoaded} checked={restoreSessions} onChange={(_, d) => save("parse.restore_sessions", d.checked)} />
        </Item>
        <Item label={tr`空闲时在后台展开收藏夹等条目`} desc={tr`提前取得分P等信息，建任务更快`}>
          <Switch disabled={!configLoaded} checked={backgroundResolve} onChange={(_, d) => save("parse.background_resolve", d.checked)} />
        </Item>
      </Section>
      <Section id="download" title={tr`下载`}>
        <Item label={tr`默认保存位置`} desc={defaultDir ? undefined : tr`未设置时保存到系统的“下载”文件夹${systemDownloads ? tr`：${systemDownloads}` : ""}`}>
          <DirPicker value={defaultDir} placeholder={systemDownloads ?? tr`系统的“下载”文件夹`} clearable onChange={(p) => save("download.default_dir", p)} />
        </Item>
        <Item label={tr`同时下载的任务数`}>
          <NumberBox disabled={!configLoaded} value={maxTasks} min={1} max={10} onChange={(v) => save("download.max_concurrent_tasks", v)} />
        </Item>
        <NumberItem configKey="download.connections_per_task" fallback={4} min={1} max={10} label={tr`每个任务的连接数`} desc={tr`分成几段同时下载`} onSave={save} />
        <NumberItem configKey="download.auto_retry_max_attempts" fallback={5} min={0} max={20} label={tr`下载失败时自动重试的次数`} desc={tr`0 表示不自动重试`} onSave={save} />
        <Item label={tr`限速`} desc={speedShown ? `${speedShown} MB/s` : tr`不限速`}>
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
        <Item label={tr`默认画质`} desc={tr`没有这个画质时，用最接近的较低画质；只会下载账号能播放的画质`}>
          <Dd
            disabled={!configLoaded}
            options={[["auto", tr`最高可用`], ...VIDEO_QUALITIES.map((q) => [q, VIDEO_QUALITY_LABEL[q]] as const)]}
            value={videoFirst ?? "auto"}
            onChange={(v) => save("stream.video_quality_priority", priorityFrom(VIDEO_QUALITIES, v === "auto" ? null : v))}
          />
        </Item>
        <Item label={tr`默认音质`}>
          <Dd
            disabled={!configLoaded}
            options={[["auto", tr`最高可用`], ...AUDIO_QUALITIES.map((q) => [q, AUDIO_QUALITY_LABEL[q]] as const)]}
            value={audioFirst ?? "auto"}
            onChange={(v) => save("stream.audio_quality_priority", priorityFrom(AUDIO_QUALITIES, v === "auto" ? null : v))}
          />
        </Item>
        <Item label={tr`只下载音频时转成 MP3`} desc={tr`关闭时保存原来的格式，不损失音质`}>
          <Switch disabled={!configLoaded} checked={m4aToMp3} onChange={(_, d) => save("postprocess.m4a_to_mp3", d.checked)} />
        </Item>
        <Item
          label={tr`优先编码`}
          subOpen
          subs={
            <Item label={tr`没有这种编码时换用其他编码`}>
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
        <Item label={tr`合并视频与音频`} desc={tr`关闭后分别保存视频文件和音频文件`} subOpen={merge} subs={[
          <Item key="container" label={tr`容器格式`}>
            <Dd options={[["mp4", "MP4"], ["mkv", "MKV"]]} value={container} onChange={(v) => save("postprocess.container", v)} />
          </Item>,
          <Item key="original" label={tr`另外保留原始文件`} desc={tr`合并后把下载到的视频流、音频流（M4S）也放在旁边`}>
            <Dd options={[["none", tr`不保留`], ["video", tr`视频流`], ["audio", tr`音频流`], ["both", tr`视频流和音频流`]]} value={keepOriginal} onChange={(v) => save("postprocess.keep_original_streams", v)} />
          </Item>,
        ]}>
          <Switch disabled={!configLoaded} checked={merge} onChange={(_, d) => save("postprocess.merge", d.checked)} />
        </Item>
      </Section>
      <Section id="extras" title={tr`附加内容`}>
        <Item
          label={tr`弹幕`}
          desc={tr`可以同时保存多种格式`}
          subOpen={danmakuFormats.length > 0}
          subs={[
            <Item key="fmt" label={tr`格式`}>
              <div style={{ display: "flex", gap: 4 }}>
                {DANMAKU_FORMATS.map(([v, t]) => (
                  <Checkbox
                    key={v}
                    label={t}
                    checked={danmakuFormats.includes(v)}
                    onChange={(_, d) => {
                      const next = d.checked ? [...danmakuFormats, v] : danmakuFormats.filter((x) => x !== v);
                      if (next.length) save("extras.danmaku_formats", next);
                    }}
                  />
                ))}
              </div>
            </Item>,
            <TextItem key="suffix" configKey="naming.qualifiers.danmaku" label={tr`弹幕文件名的后缀`} desc={tr`留空时与视频同名，播放器更容易自动加载`} onSave={save} />,
          ]}
        >
          <Switch disabled={!configLoaded} checked={danmakuFormats.length > 0} onChange={(_, d) => save("extras.danmaku_formats", d.checked ? ["ass"] : [])} />
        </Item>
        <Item label={tr`把弹幕嵌入视频文件`} desc={tr`只在输出 MKV 时生效；播放时在字幕轨里打开`}>
          <Switch disabled={!configLoaded} checked={embedDanmaku} onChange={(_, d) => save("extras.embed_danmaku", d.checked)} />
        </Item>
        <Item label={tr`弹幕样式`} desc={tr`用于 ASS 格式和嵌入的弹幕`}>
          <AssStyleButton kind="danmaku" />
        </Item>
        <Item
          label={tr`字幕`}
          desc={tr`UP 主上传的字幕与自动生成的字幕`}
          subOpen={subtitles}
          subs={[
            <Item key="fmt" label={tr`格式`}>
              <Dd options={SUBTITLE_FORMATS} value={subtitleFormat as (typeof SUBTITLE_FORMATS)[number][0]} onChange={(v) => save("extras.subtitle_format", v)} />
            </Item>,
            <TextItem key="suffix" configKey="naming.qualifiers.subtitle" label={tr`字幕文件名的后缀`} desc={tr`加在语言代码之前，一般留空`} onSave={save} />,
          ]}
        >
          <Switch disabled={!configLoaded} checked={subtitles} onChange={(_, d) => save("extras.subtitles", d.checked)} />
        </Item>
        <Item label={tr`把字幕嵌入视频文件`} desc={tr`只在输出 MKV 时生效；不需要另外保存字幕文件`}>
          <Switch disabled={!configLoaded} checked={embedSubtitles} onChange={(_, d) => save("extras.embed_subtitles", d.checked)} />
        </Item>
        <ListItem configKey="extras.subtitle_languages" label={tr`字幕语言`} desc={tr`语言代码，用逗号分隔，例如 zh-CN, ai-zh；留空保存全部语言`} placeholder={tr`全部`} onSave={save} />
        <Item label={tr`字幕样式`} desc={tr`用于 ASS 格式和嵌入的字幕`}>
          <AssStyleButton kind="subtitle" />
        </Item>
        <Item
          label={tr`封面图片`}
          desc={tr`与视频同名保存`}
          subOpen={cover}
          subs={
            <Item label={tr`格式`}>
              <Dd options={COVER_FORMATS} value={coverFormat as (typeof COVER_FORMATS)[number][0]} onChange={(v) => save("extras.cover_format", v)} />
            </Item>
          }
        >
          <Switch disabled={!configLoaded} checked={cover} onChange={(_, d) => save("extras.cover", d.checked)} />
        </Item>
        <Item label={tr`把封面嵌入视频文件`}>
          <Switch disabled={!configLoaded} checked={embedCover} onChange={(_, d) => save("extras.embed_cover", d.checked)} />
        </Item>
        <Item label={tr`章节`} desc={tr`有分段章节的视频，写入视频文件的章节信息`}>
          <Switch disabled={!configLoaded} checked={chapters} onChange={(_, d) => save("extras.chapters", d.checked)} />
        </Item>
        <Item label={tr`媒体服务器元数据（NFO）`} desc={tr`让 Jellyfin、Kodi 等识别标题、简介和海报`}>
          <Switch disabled={!configLoaded} checked={nfo} onChange={(_, d) => save("extras.nfo", d.checked)} />
        </Item>
        <Item label={tr`JSON 元数据`}>
          <Switch disabled={!configLoaded} checked={jsonMetadata} onChange={(_, d) => save("extras.json_metadata", d.checked)} />
        </Item>
      </Section>
      <Section id="naming" title={tr`命名`}>
        <Item label={tr`命名规则`} desc={tr`文件夹和文件名的格式，可以按内容类型分别设置`}>
          <Button icon={<ChevronRight16Regular />} iconPosition="after" onClick={() => setPage("naming")}>
            {tr`管理规则`}
          </Button>
        </Item>
        <Item label={tr`兼容 260 字符的路径长度限制`} desc={tr`路径过长时自动截短，旧版 Windows 程序也能打开`}>
          <Switch disabled={!configLoaded} checked={compat260} onChange={(_, d) => save("naming.compat_260", d.checked)} />
        </Item>
      </Section>
      <Section id="library" title={tr`媒体库`}>
        <Item
          label={tr`媒体库文件夹`}
          desc={
            roots === null
              ? tr`正在读取…`
              : roots.length
                ? roots.map((r) => r.label ?? r.path).join(tr`；`)
                : tr`下载的文件会自动加入媒体库`
          }
        >
          <Button
            onClick={() => {
              useUi.getState().setSearchFocus({ kind: "libraryRoots" });
              setPage("library");
            }}
          >
            {tr`管理文件夹`}
          </Button>
        </Item>
        <Item label={tr`文件变动时自动更新状态`} desc={tr`在别处移动、改名、删除文件后，媒体库随即更新；只看本机固定磁盘上的文件夹`}>
          <Switch disabled={!configLoaded} checked={libraryWatch} onChange={(_, d) => save("library.watch", d.checked)} />
        </Item>
        <Item label={tr`在后台定期检查文件`} desc={tr`移动硬盘、网络位置上的文件不会自动更新状态，打开后会在程序运行时慢慢检查`}>
          <Switch disabled={!configLoaded} checked={backgroundCheck} onChange={(_, d) => save("library.background_check", d.checked)} />
        </Item>
        {dedupCases.map((c) => (
          <Item key={c.key} label={c.label} desc={tr`下载前检查`}>
            <Dd
              disabled={!configLoaded}
              options={c.actions.map((a) => [a, DEDUP_ACTION_LABEL[a]] as const)}
              value={dedup[c.key] ?? c.actions[0]}
              onChange={(v) => save(`library.dedup.${c.key}`, v)}
            />
          </Item>
        ))}
      </Section>
      <Section id="network" title={tr`网络`}>
        <Item
          label={tr`代理`}
          desc={tr`修改后重新打开程序生效`}
          subOpen={proxyShown === "manual"}
          subs={<ProxyFields onSaved={() => setProxyDraft(false)} />}
        >
          <Dd
            disabled={!configLoaded}
            options={[["system", tr`跟随系统`], ["disabled", tr`不使用代理`], ["manual", tr`自定义`]]}
            value={proxyShown}
            onChange={(v) => {
              setProxyDraft(v === "manual" && !proxyUrl);
              if (v !== "manual" || proxyUrl) save("network.proxy.mode", v);
            }}
          />
        </Item>
        <ListItem configKey="download.cdn_mirrors" label={tr`备用下载节点`} desc={tr`B 站给出的地址都连不上时，依次换用这些节点；留空使用内置列表`} placeholder={tr`内置列表`} empty={null} onSave={save} />
        <TextItem configKey="network.user_agent" label="User-Agent" desc={tr`请求 B 站时使用的浏览器标识，一般不用改；清空恢复默认`} resetWhenEmpty onSave={save} />
        <NumberItem configKey="network.api_max_concurrency" fallback={4} min={1} max={16} label={tr`同时进行的接口请求数`} desc={tr`调大会增加触发风控的可能`} onSave={save} />
      </Section>
      <Section id="account" title={tr`账号`}>
        <Item
          label={loggedIn ? (auth?.uname ?? tr`已登录`) : tr`未登录`}
          desc={loggedIn ? tr`${auth?.vip ? tr`大会员 · ` : ""}登录信息保存在系统凭据库中` : tr`登录后可以下载账号能播放的更高画质`}
        >
          {loggedIn ? (
            // 与"扫码登录"是同一个位置的按钮：登录成功、对话框关闭后，焦点回到这里
            <Button onClick={() => void logout().catch((e) => notify.error(e, tr`退出登录失败`))} {...returnFocus}>
              {tr`退出登录`}
            </Button>
          ) : (
            <Button appearance="primary" onClick={() => setLoginOpen(true)} {...returnFocus}>
              {tr`登录`}
            </Button>
          )}
        </Item>
      </Section>
      <McpSection className={s.section} onSave={save} />
      <Section id="advanced" title={tr`高级`}>
        <Item
          label="FFmpeg"
          desc={tr`用于合并视频和音频`}
          subOpen={ffmpegSource === "custom"}
          subs={
            <Item label={tr`FFmpeg 所在的文件夹`} desc={tr`ffprobe 也在这个文件夹中查找`}>
              <DirPicker value={ffmpegDir} placeholder={tr`选择文件夹`} onChange={(p) => save("postprocess.ffmpeg_dir", p)} />
            </Item>
          }
        >
          <Dd
            disabled={!configLoaded}
            options={[["bundled", tr`随应用附带`], ["system", tr`系统中已安装的`], ["custom", tr`指定文件夹`]]}
            value={ffmpegSource}
            onChange={(v) => (v === "custom" && !ffmpegDir ? void chooseFfmpegDir() : save("postprocess.ffmpeg_source", v))}
          />
        </Item>
        <NumberItem configKey="postprocess.max_concurrent_ffmpeg" fallback={1} min={1} max={4} label={tr`同时进行的合并数`} onSave={save} />
        <ConfigTransfer />
        <Item label={tr`诊断`} desc={tr`检查网络、凭据库、FFmpeg 与数据目录；诊断包和日志不含登录信息`}>
          <Button onClick={runDoctor}>{tr`运行自检`}</Button>
          <Button onClick={() => void openLogs()}>{tr`打开日志文件夹`}</Button>
          <Button disabled={bundling} onClick={() => void exportDiagnostics()}>
            {bundling ? tr`正在导出…` : tr`导出诊断包`}
          </Button>
        </Item>
      </Section>
      <Section id="about" title={tr`关于`}>
        <Item
          label="Bili23 Downloader"
          desc={tr`版本 ${version?.version ?? "…"}${version ? ` · ${version.os} ${version.arch}` : ""} · 开源许可：GPL-3.0`}
          subOpen
          subs={
            <Item label={tr`检查预发布版本`}>
              <Switch disabled={!configLoaded} checked={includePrerelease} onChange={(_, d) => save("update.include_prerelease", d.checked)} />
            </Item>
          }
        >
          {update.busy ? <Spinner size="tiny" /> : null}
          {update.info && (
            <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
              {update.info.should_update ? tr`有新版本 ${update.info.version}` : tr`已是最新版本`}
            </Text>
          )}
          {update.error && (
            <Text size={200} style={{ color: tokens.colorPaletteRedForeground1 }}>
              {update.error}
            </Text>
          )}
          <Button disabled={update.busy} onClick={runUpdateCheck}>
            {tr`检查更新`}
          </Button>
        </Item>
        <Item label={tr`使用条款与隐私政策`}>
          <PolicyLinks />
        </Item>
      </Section>
      <DoctorDialog state={doctor} onClose={() => setDoctor({ open: false })} />
    </TwoPane>
  );
}

const DOCTOR_STATUS: Record<CheckStatus, string> = { ok: tr`正常`, warn: tr`注意`, fail: tr`异常`, skipped: tr`已跳过` };
const DOCTOR_NAME: Record<string, string> = {
  secret_store: tr`系统凭据库`,
  engine_lock: tr`数据目录`,
  network: tr`网络连接`,
  update: tr`更新服务`,
  ffmpeg: "FFmpeg",
  ffmpeg_components: tr`FFmpeg 组件`,
  ffprobe: "ffprobe",
  proxy: tr`代理`,
};

function DoctorDialog({ state, onClose }: { state: { open: boolean; report?: DoctorReport; error?: string }; onClose: () => void }) {
  return (
    <Dialog open={state.open} onOpenChange={(_, d) => !d.open && onClose()}>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>{tr`自检`}</DialogTitle>
          <DialogContent>
            {!state.report && !state.error && <Spinner label={tr`正在检查…`} />}
            {state.error && <Text>{state.error}</Text>}
            {state.report && (
              <div style={{ display: "grid", gap: 6 }}>
                {state.report.checks.map((c) => (
                  <div key={c.id} style={{ display: "grid", gridTemplateColumns: "56px 1fr", gap: 8 }}>
                    <Text weight="semibold">{DOCTOR_STATUS[c.status]}</Text>
                    <Text>
                      {DOCTOR_NAME[c.id] ?? c.id}
                      {c.error ? tr`：${describeError(c.error)}` : ""}
                    </Text>
                  </div>
                ))}
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={onClose}>
              {tr`关闭`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
