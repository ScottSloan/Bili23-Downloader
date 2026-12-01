/**
 * 设置：左侧分组导航（滚动联动）+ 右侧分组卡片，改动即时生效、不弹提示（避开竞品 A 每次弹"保存成功"的噪声）。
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
  Text,
  makeStyles,
  mergeClasses,
  tokens,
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
  CheckmarkCircle16Filled,
  Folder20Regular,
} from "@fluentui/react-icons";
import { useUi } from "../../store";
import { useSidebarLayout } from "../../theme/context";
import { useDownloadOptions } from "../parse/DownloadOptionsDialog";
import { AccentPicker, CardStylePicker, StylePicker } from "../../components/Appearance";

const useStyles = makeStyles({
  root: { display: "grid", gridTemplateColumns: "220px minmax(0,1fr)", height: "100%" },
  nav: { padding: "18px 10px", borderRight: "1px solid var(--b23-stroke)", display: "flex", flexDirection: "column", gap: "2px" },
  navItem: {
    display: "flex",
    alignItems: "center",
    gap: "10px",
    padding: "8px 12px",
    border: "none",
    background: "transparent",
    color: tokens.colorNeutralForeground2,
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase300,
    textAlign: "left",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  navOn: { background: "var(--b23-brand-softer)", color: tokens.colorNeutralForeground1, fontWeight: tokens.fontWeightSemibold },
  scroll: { overflow: "auto", padding: "18px 28px 60px", scrollBehavior: "smooth" },
  section: { maxWidth: "860px", marginBottom: "28px", scrollMarginTop: "12px" },
  sectionTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold, marginBottom: "10px", display: "block" },
  card: { borderRadius: "var(--b23-r-l)", background: "var(--b23-card)", border: "1px solid var(--b23-stroke)", overflow: "hidden" },
  item: {
    display: "grid",
    gridTemplateColumns: "minmax(0,1fr) auto",
    alignItems: "center",
    gap: "16px",
    padding: "14px 16px",
    borderTop: "1px solid var(--b23-stroke)",
    ":first-child": { borderTop: "none" },
  },
  label: { display: "grid", gap: "2px" },
  desc: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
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

function Item({ label, desc, children, stacked }: { label: string; desc?: string; children: React.ReactNode; stacked?: boolean }) {
  const s = useStyles();
  return (
    <div className={s.item} style={stacked ? { gridTemplateColumns: "1fr", gap: 10 } : undefined}>
      <div className={s.label}>
        <Text>{label}</Text>
        {desc && <span className={s.desc}>{desc}</span>}
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>{children}</div>
    </div>
  );
}

function Section({ id, title, children }: { id: string; title: string; children: React.ReactNode }) {
  const s = useStyles();
  return (
    <section id={`set-${id}`} className={s.section}>
      <Text className={s.sectionTitle}>{title}</Text>
      <div className={s.card}>{children}</div>
    </section>
  );
}

function Dd({ options, value }: { options: string[]; value?: string }) {
  const [v, setV] = useState(value ?? options[0]);
  return (
    <Dropdown value={v} selectedOptions={[v]} onOptionSelect={(_, d) => setV(d.optionValue ?? v)} style={{ minWidth: 200 }}>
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
  const sidebarLayout = useSidebarLayout();
  const [active, setActive] = useState("appearance");
  const scroller = useRef<HTMLDivElement>(null);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const navStyle = useUi((x) => x.navStyle);
  const defaultView = useUi((x) => x.defaultView);
  const setDefaultView = useUi((x) => x.setDefaultView);
  const skipOptions = useDownloadOptions((x) => x.skipNextTime);
  const setDlOpts = useDownloadOptions((x) => x.set);
  const setNavStyle = useUi((x) => x.setNavStyle);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const setPage = useUi((x) => x.setPage);
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoggedIn = useUi((x) => x.setLoggedIn);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const [speed, setSpeed] = useState(0);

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
    <div className={s.root}>
      <nav className={s.nav} aria-label="设置分组">
        {!sidebarLayout && (
          <Text size={500} weight="semibold" style={{ padding: "0 12px 12px" }}>
            设置
          </Text>
        )}
        {SECTIONS.map((x) => (
          <button
            key={x.id}
            className={mergeClasses(s.navItem, active === x.id && s.navOn)}
            onClick={() => document.getElementById(`set-${x.id}`)?.scrollIntoView()}
          >
            {x.icon}
            {x.title}
          </button>
        ))}
        <div style={{ flex: 1 }} />
        <span className={s.desc} style={{ display: "flex", gap: 6, alignItems: "center", padding: "0 12px" }}>
          <CheckmarkCircle16Filled color={tokens.colorPaletteGreenForeground1} /> 更改会自动保存
        </span>
      </nav>
      <div ref={scroller} className={s.scroll}>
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
          <Item label="默认勾选" desc="解析完成后自动勾选哪些条目">
            <Dd options={["链接指向的条目（没有时全选）", "全部可用条目", "不勾选"]} />
          </Item>
          <Item label="下载前弹出下载选项" desc="关闭后直接使用上次的选项下载；在下载选项对话框中勾选“下次不再弹出”等同于关闭这里">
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
          <Item label="弹幕" desc="保存为 ASS 字幕，可在播放器中显示">
            <Switch defaultChecked />
          </Item>
          <Item label="字幕语言">
            <Dd options={["全部可用语言", "仅简体中文", "简体中文 + 英文"]} />
          </Item>
          <Item label="封面图片">
            <Dd options={["不保存", "JPG", "PNG", "WebP"]} />
          </Item>
          <Item label="媒体服务器元数据（NFO）" desc="让 Jellyfin、Kodi 等识别标题、简介和海报">
            <Switch defaultChecked />
          </Item>
        </Section>
        <Section id="naming" title="命名">
          <Item label="命名规则" desc="为番剧、合集、多P视频等分别设置默认规则">
            <Button icon={<ChevronRight16Regular />} iconPosition="after" onClick={() => setPage("naming")}>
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
      </div>
    </div>
  );
}
