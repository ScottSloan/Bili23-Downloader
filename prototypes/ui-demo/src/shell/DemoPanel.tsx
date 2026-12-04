/**
 * 外观抽屉：外观设置的快捷入口（与"设置 › 外观"同步）；分隔线下面是只存在于 demo 的几个开关。
 */
import {
  Button,
  Divider,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  OverlayDrawer,
  Radio,
  RadioGroup,
  Switch,
  Text,
  makeStyles,
} from "@fluentui/react-components";
import { Dismiss24Regular } from "@fluentui/react-icons";
import { AccentPicker, CardStylePicker, StylePicker } from "../components/Appearance";
import { useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";

const useStyles = makeStyles({
  // 放得下三张并排的风格卡片
  drawer: { width: "min(400px, 100vw)" },
  section: { display: "grid", gap: "10px", marginBottom: "18px" },
  // 选项的文字不折行，放不下时整个选项换到下一行；抵消控件自己的外边距，圆圈与小标题对齐
  radios: { flexWrap: "wrap", whiteSpace: "nowrap", marginLeft: "-8px" },
  switch: { marginLeft: "-8px" },
});

export function DemoPanel() {
  const s = useStyles();
  const open = useUi((x) => x.demoPanelOpen);
  const setOpen = useUi((x) => x.setDemoPanelOpen);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoggedIn = useUi((x) => x.setLoggedIn);
  const setFirstRunOpen = useUi((x) => x.setFirstRunOpen);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const windowControls = useUi((x) => x.windowControls);
  const setWindowControls = useUi((x) => x.setWindowControls);
  const surfaceMotion = useSurfaceMotion(open);

  return (
    <OverlayDrawer open={open} onOpenChange={(_, d) => setOpen(d.open)} position="end" size="small" className={s.drawer} {...surfaceMotion}>
      <DrawerHeader>
        <DrawerHeaderTitle
          action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={() => setOpen(false)} aria-label="关闭" />}
        >
          外观
        </DrawerHeaderTitle>
      </DrawerHeader>
      <DrawerBody>
        <div className={s.section}>
          <Text weight="semibold">主题风格</Text>
          <StylePicker />
        </div>
        <div className={s.section}>
          <Text weight="semibold">明暗</Text>
          <RadioGroup className={s.radios} layout="horizontal" aria-label="明暗" value={mode} onChange={(_, d) => setMode(d.value as typeof mode)}>
            <Radio value="system" label="跟随系统" />
            <Radio value="light" label="浅色" />
            <Radio value="dark" label="深色" />
          </RadioGroup>
        </div>
        <div className={s.section}>
          <Text weight="semibold">强调色</Text>
          <AccentPicker />
        </div>
        <div className={s.section}>
          <Text weight="semibold">卡片样式</Text>
          <CardStylePicker />
        </div>
        <div className={s.section}>
          <Text weight="semibold">减少动态效果</Text>
          <RadioGroup className={s.radios} layout="horizontal" aria-label="减少动态效果" value={motionPref} onChange={(_, d) => setMotion(d.value as typeof motionPref)}>
            <Radio value="system" label="跟随系统" />
            <Radio value="reduce" label="开启" />
            <Radio value="full" label="关闭" />
          </RadioGroup>
        </div>
        <Divider />
        <div className={s.section} style={{ marginTop: 16 }}>
          <Text weight="semibold">仅用于演示</Text>
          <div>
            <Text>窗口按钮</Text>
            <RadioGroup className={s.radios} layout="horizontal" aria-label="窗口按钮" value={windowControls} onChange={(_, d) => setWindowControls(d.value as typeof windowControls)}>
              <Radio value="auto" label="自动" />
              <Radio value="windows" label="Windows" />
              <Radio value="mac" label="macOS" />
            </RadioGroup>
          </div>
          <Switch className={s.switch} checked={loggedIn} onChange={(_, d) => setLoggedIn(d.checked)} label="模拟已登录" />
          <Button onClick={() => { setOpen(false); setLoginOpen(true); }}>打开扫码登录</Button>
          <Button onClick={() => { setOpen(false); setFirstRunOpen(true); }}>打开首次启动告知</Button>
        </div>
      </DrawerBody>
    </OverlayDrawer>
  );
}
