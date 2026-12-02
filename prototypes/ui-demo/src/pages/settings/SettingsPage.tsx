/**
 * 设置：左侧分组导航（滚动联动）+ 右侧分组卡片（页面骨架与命名规则共用 TwoPane），改动即时生效、不弹提示（避开竞品 A 每次弹"保存成功"的噪声）。
 * P5 中由 `config.schema` 驱动表单（W10），这里只定样式与分组。
 */
import { useEffect, useRef, useState } from "react";
import {
  Button,
  Dropdown,
  Input,
  Option,
  Radio,
  RadioGroup,
  Slider,
  SpinButton,
  Switch,
  makeStyles,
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
  Folder20Regular,
} from "@fluentui/react-icons";
import { useUi } from "../../store";
import { PaneItem, TwoPane } from "../../components/TwoPane";
import { OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { useDownloadOptions } from "../parse/DownloadOptionsDialog";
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

function Dd({ options, value }: { options: string[]; value?: string }) {
  const [v, setV] = useState(value ?? options[0]);
  return (
    <Dropdown {...fitListbox} value={v} selectedOptions={[v]} onOptionSelect={(_, d) => setV(d.optionValue ?? v)} style={{ minWidth: 200 }}>
      {options.map((o) => (
        <Option key={o} value={o}>
          {o}
        </Option>
      ))}
    </Dropdown>
  );
}

export function SettingsPage() {
  const s = useStyles();
  const [active, setActive] = useState("appearance");
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const navStyle = useUi((x) => x.navStyle);
  const defaultView = useUi((x) => x.defaultView);
  const setDefaultView = useUi((x) => x.setDefaultView);
  const skipOptions = useDownloadOptions((x) => x.skipNextTime);
  // 附加内容的默认值与下载选项对话框共用同一份选项（demo 中即"记住为默认"）
  const dl = useDownloadOptions();
  const setDlOpts = useDownloadOptions((x) => x.set);
  const setNavStyle = useUi((x) => x.setNavStyle);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const setPage = useUi((x) => x.setPage);
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoggedIn = useUi((x) => x.setLoggedIn);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const [speed, setSpeed] = useState(0);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);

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
    root.style.scrollBehavior = "auto";
    el.scrollIntoView({ block: "center" });
    root.style.scrollBehavior = "";
    el.classList.remove(s.flash);
    void el.offsetWidth;
    el.classList.add(s.flash);
  }, [searchFocus, setSearchFocus, s.flash]);

  useEffect(() => {
    const root = scroller.current;
    if (!root) return;
    const io = new IntersectionObserver(
      (es) => {
        const vis = es.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top)[0];
        if (vis) setActive(vis.target.id.slice(4));
      },
      { root, rootMargin: "0px 0px -70% 0px" },
    );
    root.querySelectorAll("section").forEach((x) => io.observe(x));
    return () => io.disconnect();
  }, []);

  return (
    <TwoPane
      ref={scroller}
      title="设置"
      sideLabel="设置分组"
      smooth
      side={SECTIONS.map((x) => (
        <PaneItem key={x.id} active={active === x.id} icon={x.icon} onClick={() => document.getElementById(`set-${x.id}`)?.scrollIntoView()}>
          {x.title}
        </PaneItem>
      ))}
    >
        <Section id="appearance" title="外观">
          <Item label="主题风格" desc="晴空明亮通透、表面随强调色染色；放映厅深色优先、窄栏导航、更有沉浸感；简约是 macOS 式的简洁窗口" stacked>
            <StylePicker />
          </Item>
          <Item label="明暗" desc="跟随系统时，随系统的浅色 / 深色自动切换">
            <RadioGroup layout="horizontal" value={mode} onChange={(_, d) => setMode(d.value as typeof mode)}>
              <Radio value="system" label="跟随系统" />
              <Radio value="light" label="浅色" />
              <Radio value="dark" label="深色" />
            </RadioGroup>
          </Item>
          <Item label="强调色" desc="用于按钮、选中状态和进度条；自定义颜色会自动调整明暗，保证文字清晰" stacked>
            <AccentPicker />
          </Item>
          <Item label="卡片样式" desc="解析结果的封面卡片；跟随主题风格时，晴空和放映厅叠在封面上，简约在封面下方且没有底框" stacked>
            <CardStylePicker />
          </Item>
          <Item label="导航栏" desc="晴空、简约默认展开，放映厅默认窄栏；展开式在窗口较窄时会自动收起">
            <RadioGroup layout="horizontal" value={navStyle} onChange={(_, d) => setNavStyle(d.value as typeof navStyle)}>
              <Radio value="auto" label="跟随主题风格" />
              <Radio value="rail" label="窄栏" />
              <Radio value="expanded" label="展开（显示文字）" />
            </RadioGroup>
          </Item>
          <Item label="语言">
            <Dd options={["跟随系统", "简体中文", "English"]} />
          </Item>
          <Item label="窗口材质" desc="Windows 11 上使用云母（Mica）效果">
            <Switch defaultChecked />
          </Item>
          <Item label="减少动态效果" desc="默认跟随系统的辅助功能设置">
            <RadioGroup layout="horizontal" value={motionPref} onChange={(_, d) => setMotion(d.value as typeof motionPref)}>
              <Radio value="system" label="跟随系统" />
              <Radio value="reduce" label="开启" />
              <Radio value="full" label="关闭" />
            </RadioGroup>
          </Item>
        </Section>
        <Section id="parse" title="解析">
          <Item label="默认视图" desc="新开的解析标签用这个视图；在解析页上临时切换不会改变默认值">
            <RadioGroup layout="horizontal" value={defaultView} onChange={(_, d) => setDefaultView(d.value as typeof defaultView)}>
              <Radio value="cards" label="卡片" />
              <Radio value="tree" label="列表（经典树形）" />
            </RadioGroup>
          </Item>
          <Item label="列表视图的列" desc="显示哪些列、按什么顺序（在列表视图的表头也可以直接拖动调整）" stacked>
            <ColumnEditor />
          </Item>
          <Item label="默认勾选" desc="解析完成后自动勾选哪些条目">
            <Dd options={["链接指向的条目（没有时全选）", "全部可用条目", "不勾选"]} />
          </Item>
          <Item label="下载前弹出下载选项" desc="关闭后直接使用上次的选项下载；与下载选项对话框底部的“每次下载前弹出”是同一个开关">
            <Switch checked={!skipOptions} onChange={(_, d) => setDlOpts({ skipNextTime: !d.checked })} />
          </Item>
        </Section>
        <Section id="download" title="下载">
          <Item label="默认保存位置">
            <Input defaultValue="D:\Videos\Bili23" style={{ width: 260 }} contentAfter={<Folder20Regular />} />
          </Item>
          <Item label="同时下载的任务数">
            <SpinButton defaultValue={3} min={1} max={8} style={{ width: 100 }} />
          </Item>
          <Item label="限速" desc={speed ? `${speed} MB/s` : "不限速"}>
            <Slider min={0} max={50} value={speed} onChange={(_, d) => setSpeed(d.value)} style={{ width: 220 }} />
          </Item>
          <Item label="画质偏好" desc="只会选择当前账号能播放的清晰度">
            <Dd options={["最高可用", "1080P 高码率", "1080P", "720P"]} />
          </Item>
          <Item label="编码偏好">
            <Dd options={["自动（优先 AVC）", "HEVC", "AV1"]} />
          </Item>
          <Item label="下载完成后" desc="所有任务完成时">
            <Dd options={["不做任何事", "通知我", "打开下载文件夹"]} value="通知我" />
          </Item>
        </Section>
        <Section id="extras" title="附加内容">
          <Item label="弹幕" desc="可在播放器中显示" subOpen={dl.danmaku} subs={<Item label="格式"><Dd options={["ASS", "XML"]} /></Item>}>
            <Switch checked={dl.danmaku} onChange={(_, d) => dl.set({ danmaku: d.checked })} />
          </Item>
          <Item
            label="字幕"
            desc="UP 主上传的字幕与自动生成的字幕"
            subOpen={dl.subtitle}
            subs={
              <>
                <Item label="格式">
                  <Dd options={["SRT", "ASS", "VTT"]} />
                </Item>
                <Item label="语言">
                  <Dd options={["全部可用语言", "仅简体中文", "简体中文 + 英文"]} />
                </Item>
              </>
            }
          >
            <Switch checked={dl.subtitle} onChange={(_, d) => dl.set({ subtitle: d.checked })} />
          </Item>
          <Item label="封面图片" desc="与视频同名保存" subOpen={dl.cover} subs={<Item label="格式"><Dd options={["JPG", "PNG", "WebP"]} /></Item>}>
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
          <Item label="命名规则" desc="可视化编辑文件夹与文件名；为番剧、合集、多P视频等分别设置默认规则">
            <Button appearance="primary" icon={<ChevronRight16Regular />} iconPosition="after" onClick={() => setPage("naming")}>
              管理规则
            </Button>
          </Item>
          <Item label="文件名兼容性" desc="按三个平台中最严格的规则处理文件名，换系统也不会出错">
            <Switch defaultChecked />
          </Item>
        </Section>
        <Section id="library" title="媒体库">
          <Item label="媒体库文件夹" desc="D:\Videos\Bili23；E:\Archive（未接入）">
            <Button>管理文件夹</Button>
          </Item>
          <Item label="已经下载过时" desc="下载前会按媒体库查重">
            <Dd options={["每次询问", "跳过", "下载为新文件"]} />
          </Item>
          <Item label="启动时检查文件是否还在" desc="在后台进行，不影响启动速度；网络盘会自动跳过">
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
          <Item label={loggedIn ? "示例用户" : "未登录"} desc={loggedIn ? "登录信息保存在系统凭据库中" : "登录后可以下载账号有权限的更高清晰度"}>
            {loggedIn ? (
              <Button onClick={() => setLoggedIn(false)}>退出登录</Button>
            ) : (
              <Button appearance="primary" onClick={() => setLoginOpen(true)}>
                扫码登录
              </Button>
            )}
          </Item>
        </Section>
        <Section id="advanced" title="高级">
          <Item label="FFmpeg" desc="使用随应用附带的 FFmpeg">
            <Dd options={["随应用附带", "系统 PATH", "自定义路径"]} />
          </Item>
          <Item label="日志" desc="出现问题时，可以导出诊断信息（会自动去除登录凭据）">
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
