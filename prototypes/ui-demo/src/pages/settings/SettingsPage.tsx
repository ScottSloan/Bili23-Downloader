/**
 * 设置：左侧分组导航（滚动联动）+ 右侧分组卡片（页面骨架与命名规则共用 TwoPane），改动即时生效、不弹提示（避开竞品 A 每次弹"保存成功"的噪声）。
 * P5 中由 `config.schema` 驱动表单（W10），这里只定样式与分组。
 */
import { useCallback, useEffect, useRef, useState } from "react";
import {
  Button,
  Dropdown,
  Option,
  Radio,
  RadioGroup,
  Slider,
  SpinButton,
  Switch,
  makeStyles,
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
import { useUi } from "../../store";
import { PaneItem, TwoPane } from "../../components/TwoPane";
import { CONTROL_WIDTH, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { AUDIO_CHOICES, CODECS, DirInput, ExtraDropdown, QUALITY_CHOICES, useDownloadOptions, type Codec } from "../parse/DownloadOptionsDialog";
import { ColumnEditor } from "../parse/treeColumns";
import { AccentPicker, CardStylePicker, StylePicker } from "../../components/Appearance";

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

/**
 * 下拉框。传 onChange 时由外面保存当前值，否则自己记（value 只是初始值）；
 * auto 是"自动选择"那一项的文字，排在最前面，对应的值是 "auto"
 */
function Dd({ options, value, auto, onChange }: { options: string[]; value?: string; auto?: string; onChange?: (v: string) => void }) {
  const [own, setOwn] = useState(value ?? options[0]);
  const v = onChange && value !== undefined ? value : own;
  const text = (o: string) => (auto && o === "auto" ? auto : o);
  return (
    <Dropdown {...fitListbox} value={text(v)} selectedOptions={[v]} onOptionSelect={(_, d) => d.optionValue && (onChange ?? setOwn)(d.optionValue)} style={{ minWidth: 0, width: CONTROL_WIDTH }}>
      {(auto ? ["auto", ...options] : options).map((o) => (
        <Option key={o} value={o}>
          {text(o)}
        </Option>
      ))}
    </Dropdown>
  );
}

/** 默认勾选：链接指向某一项时勾选它 */
const PICK_TARGET = "链接指向的条目";

export function SettingsPage() {
  const s = useStyles();
  const [active, setActive] = useState("appearance");
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const navStyle = useUi((x) => x.navStyle);
  const defaultView = useUi((x) => x.defaultView);
  const setDefaultView = useUi((x) => x.setDefaultView);
  // 全局的下载选项：下载选项对话框每次从它开始
  const dl = useDownloadOptions();
  const setNavStyle = useUi((x) => x.setNavStyle);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const setPage = useUi((x) => x.setPage);
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoggedIn = useUi((x) => x.setLoggedIn);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const returnFocus = useRestoreFocusTarget();
  const [speed, setSpeed] = useState(0);
  const [defaultPick, setDefaultPick] = useState(PICK_TARGET);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);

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
          <Item label="语言">
            <Dd options={["跟随系统", "简体中文", "English"]} />
          </Item>
          <Item label="云母效果" desc="让窗口背景透出桌面壁纸的颜色，仅 Windows 11">
            <Switch defaultChecked />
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
          <Item label="默认勾选" desc={defaultPick === PICK_TARGET ? "链接没有指向某一项时全选" : undefined}>
            <Dd options={[PICK_TARGET, "全部可用条目", "不勾选"]} value={defaultPick} onChange={setDefaultPick} />
          </Item>
          <Item label="每次下载前弹出下载选项" desc="关闭后直接按全局设置下载">
            <Switch checked={!dl.skipNextTime} onChange={(_, d) => dl.set({ skipNextTime: !d.checked })} />
          </Item>
        </Section>
        <Section id="download" title="下载">
          <Item label="默认保存位置">
            <DirInput />
          </Item>
          <Item label="同时下载的任务数">
            <SpinButton defaultValue={3} min={1} max={8} style={{ width: 100 }} />
          </Item>
          <Item label="限速" desc={speed ? `${speed} MB/s` : "不限速"}>
            <Slider min={0} max={50} value={speed} onChange={(_, d) => setSpeed(d.value)} style={{ width: CONTROL_WIDTH }} />
          </Item>
          <Item label="默认画质" desc="没有这个画质时，用最接近的较低画质">
            <Dd auto="最高可用" options={QUALITY_CHOICES} value={dl.quality} onChange={(quality) => dl.set({ quality })} />
          </Item>
          <Item label="默认音质">
            <Dd auto="最高可用" options={AUDIO_CHOICES} value={dl.audio} onChange={(audio) => dl.set({ audio })} />
          </Item>
          <Item label="默认编码" desc={dl.codec === "auto" ? "优先 AVC，没有时用其他编码" : "没有这种编码时自动换用其他编码"}>
            <Dd auto="自动" options={CODECS} value={dl.codec} onChange={(codec) => dl.set({ codec: codec as Codec | "auto" })} />
          </Item>
          <Item label="全部下载完成后">
            <Dd options={["不做任何事", "通知我", "打开下载文件夹"]} value="通知我" />
          </Item>
        </Section>
        <Section id="extras" title="附加内容">
          <Item label="弹幕" desc="可在播放器中显示" subOpen={dl.danmaku} subs={<Item label="格式"><ExtraDropdown field="danmakuFmt" /></Item>}>
            <Switch checked={dl.danmaku} onChange={(_, d) => dl.set({ danmaku: d.checked })} />
          </Item>
          <Item
            label="字幕"
            desc="UP 主上传的字幕与自动生成的字幕"
            subOpen={dl.subtitle}
            subs={[
              <Item key="fmt" label="格式">
                <ExtraDropdown field="subtitleFmt" />
              </Item>,
              <Item key="lang" label="语言">
                <ExtraDropdown field="subtitleLang" />
              </Item>,
            ]}
          >
            <Switch checked={dl.subtitle} onChange={(_, d) => dl.set({ subtitle: d.checked })} />
          </Item>
          <Item label="封面图片" desc="与视频同名保存" subOpen={dl.cover} subs={<Item label="格式"><ExtraDropdown field="coverFmt" /></Item>}>
            <Switch checked={dl.cover} onChange={(_, d) => dl.set({ cover: d.checked })} />
          </Item>
          <Item label="章节" desc="有分段章节的视频，写入视频文件的章节信息">
            <Switch checked={dl.chapters} onChange={(_, d) => dl.set({ chapters: d.checked })} />
          </Item>
          <Item label="媒体服务器元数据（NFO）" desc="让 Jellyfin、Kodi 等识别标题、简介和海报">
            <Switch checked={dl.nfo} onChange={(_, d) => dl.set({ nfo: d.checked })} />
          </Item>
        </Section>
        <Section id="naming" title="命名">
          <Item label="命名规则" desc="文件夹和文件名的格式，可以按内容类型分别设置">
            <Button icon={<ChevronRight16Regular />} iconPosition="after" onClick={() => setPage("naming")}>
              管理规则
            </Button>
          </Item>
          <Item label="文件名兼容所有系统" desc="替换 Windows、macOS、Linux 中任何一个不支持的字符">
            <Switch defaultChecked />
          </Item>
        </Section>
        <Section id="library" title="媒体库">
          <Item label="媒体库文件夹" desc="D:\Videos\Bili23；E:\Archive（未接入）">
            <Button>管理文件夹</Button>
          </Item>
          <Item label="下载已有的条目时" desc="媒体库里已经有这一项">
            <Dd options={["每次询问", "跳过", "另存一份", "覆盖"]} />
          </Item>
          <Item label="启动时检查文件是否还在" desc="在后台进行，会跳过网络盘">
            <Switch defaultChecked />
          </Item>
        </Section>
        <Section id="network" title="网络">
          <Item label="代理">
            <Dd options={["跟随系统", "不使用代理", "自定义"]} />
          </Item>
          <Item label="下载节点" desc="遇到慢节点时自动切换">
            <Dd options={["自动选择", "优先就近节点"]} />
          </Item>
        </Section>
        <Section id="account" title="账号">
          <Item label={loggedIn ? "示例用户" : "未登录"} desc={loggedIn ? "登录信息保存在系统凭据库中" : "登录后可以下载账号能播放的更高画质"}>
            {loggedIn ? (
              // 与"扫码登录"是同一个位置的按钮：登录成功、对话框关闭后，焦点回到这里
              <Button onClick={() => setLoggedIn(false)} {...returnFocus}>
                退出登录
              </Button>
            ) : (
              <Button appearance="primary" onClick={() => setLoginOpen(true)} {...returnFocus}>
                扫码登录
              </Button>
            )}
          </Item>
        </Section>
        <Section id="advanced" title="高级">
          <Item label="FFmpeg" desc="用于合并视频和音频">
            <Dd options={["随应用附带", "系统中已安装的", "自定义路径"]} />
          </Item>
          <Item label="日志" desc="导出的诊断信息不含登录凭据">
            <Button>打开日志文件夹</Button>
            <Button>导出诊断信息</Button>
          </Item>
        </Section>
        <Section id="about" title="关于">
          <Item label="Bili23 Downloader" desc="版本 3.0.0-demo · 开源许可：GPL-3.0">
            <Button>检查更新</Button>
          </Item>
        </Section>
    </TwoPane>
  );
}
