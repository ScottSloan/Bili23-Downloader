/**
 * Demo 控制台：只存在于 demo 中，用来切换视觉方向、明暗与动效偏好，以及打开几个不常见的界面。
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
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import { Dismiss24Regular } from "@fluentui/react-icons";
import { DIRECTIONS, brandRamp } from "../theme/directions";
import { useUi } from "../store";

const useStyles = makeStyles({
  card: {
    display: "grid",
    gap: "6px",
    padding: "12px",
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    borderRadius: tokens.borderRadiusLarge,
    cursor: "pointer",
    textAlign: "left",
    background: tokens.colorNeutralBackground1,
    color: "inherit",
    fontFamily: "inherit",
    ":hover": { background: tokens.colorNeutralBackground1Hover },
  },
  cardOn: { outline: `2px solid ${tokens.colorBrandStroke1}`, outlineOffset: "-1px" },
  swatches: { display: "flex", gap: "4px" },
  sw: { width: "22px", height: "22px", borderRadius: "6px", border: "1px solid rgba(0,0,0,.08)" },
  section: { display: "grid", gap: "10px", marginBottom: "18px" },
});

export function DemoPanel() {
  const s = useStyles();
  const open = useUi((x) => x.demoPanelOpen);
  const setOpen = useUi((x) => x.setDemoPanelOpen);
  const direction = useUi((x) => x.direction);
  const setDirection = useUi((x) => x.setDirection);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoggedIn = useUi((x) => x.setLoggedIn);
  const setFirstRunOpen = useUi((x) => x.setFirstRunOpen);
  const setLoginOpen = useUi((x) => x.setLoginOpen);

  return (
    <OverlayDrawer open={open} onOpenChange={(_, d) => setOpen(d.open)} position="end" size="small">
      <DrawerHeader>
        <DrawerHeaderTitle
          action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={() => setOpen(false)} aria-label="关闭" />}
        >
          Demo 控制台
        </DrawerHeaderTitle>
      </DrawerHeader>
      <DrawerBody>
        <div className={s.section}>
          <Text weight="semibold">视觉方向</Text>
          {DIRECTIONS.map((d) => {
            const r = brandRamp(d.brand.hue, d.brand.sat);
            return (
              <button key={d.id} className={mergeClasses(s.card, direction === d.id && s.cardOn)} onClick={() => setDirection(d.id)}>
                <Text weight="semibold">{d.name}</Text>
                <Text size={200}>{d.tagline}</Text>
                <div className={s.swatches}>
                  {[r[60], r[80], r[120], r[150], d.accent2, d.surfaces.light.canvas, d.surfaces.dark.canvas].map((c, i) => (
                    <span key={i} className={s.sw} style={{ background: c }} />
                  ))}
                </div>
              </button>
            );
          })}
        </div>
        <div className={s.section}>
          <Text weight="semibold">明暗</Text>
          <RadioGroup layout="horizontal" value={mode} onChange={(_, d) => setMode(d.value as typeof mode)}>
            <Radio value="system" label="跟随系统" />
            <Radio value="light" label="浅色" />
            <Radio value="dark" label="深色" />
          </RadioGroup>
        </div>
        <div className={s.section}>
          <Text weight="semibold">动态效果</Text>
          <RadioGroup value={motionPref} onChange={(_, d) => setMotion(d.value as typeof motionPref)}>
            <Radio value="system" label="跟随系统（prefers-reduced-motion）" />
            <Radio value="reduce" label="减少动态效果" />
            <Radio value="full" label="完整动效" />
          </RadioGroup>
        </div>
        <Divider />
        <div className={s.section} style={{ marginTop: 16 }}>
          <Text weight="semibold">其他界面</Text>
          <Switch checked={loggedIn} onChange={(_, d) => setLoggedIn(d.checked)} label="模拟已登录" />
          <Button onClick={() => { setOpen(false); setLoginOpen(true); }}>打开扫码登录</Button>
          <Button onClick={() => { setOpen(false); setFirstRunOpen(true); }}>打开首次启动告知</Button>
        </div>
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
          以上开关只存在于 demo。所有数据均为虚构，封面为本地生成的占位图。
        </Text>
      </DrawerBody>
    </OverlayDrawer>
  );
}
