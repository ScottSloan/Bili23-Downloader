/**
 * 外观抽屉：外观设置的快捷入口（与"设置 › 外观"同步）。
 */
import {
  Button,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  OverlayDrawer,
  Radio,
  RadioGroup,
  Text,
  makeStyles,
} from "@fluentui/react-components";
import { Dismiss24Regular } from "@fluentui/react-icons";
import { AccentPicker, CardStylePicker, StylePicker } from "../components/Appearance";
import { useUi } from "../store";
import { useSurfaceMotion } from "../theme/context";
import { tr } from "../i18n";

const useStyles = makeStyles({
  // 放得下三张并排的风格卡片
  drawer: { width: "min(400px, 100vw)" },
  section: { display: "grid", gap: "10px", marginBottom: "18px" },
  // 选项的文字不折行，放不下时整个选项换到下一行；抵消控件自己的外边距，圆圈与小标题对齐
  radios: { flexWrap: "wrap", whiteSpace: "nowrap", marginLeft: "-8px" },
});

export function AppearanceDrawer() {
  const s = useStyles();
  const open = useUi((x) => x.appearanceOpen);
  const setOpen = useUi((x) => x.setAppearanceOpen);
  const mode = useUi((x) => x.mode);
  const setMode = useUi((x) => x.setMode);
  const motionPref = useUi((x) => x.motion);
  const setMotion = useUi((x) => x.setMotion);
  const surfaceMotion = useSurfaceMotion(open);

  return (
    <OverlayDrawer open={open} onOpenChange={(_, d) => setOpen(d.open)} position="end" size="small" className={s.drawer} {...surfaceMotion}>
      <DrawerHeader>
        <DrawerHeaderTitle
          action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={() => setOpen(false)} aria-label={tr`关闭`} />}
        >
          {tr`外观`}
        </DrawerHeaderTitle>
      </DrawerHeader>
      <DrawerBody>
        <div className={s.section}>
          <Text weight="semibold">{tr`主题风格`}</Text>
          <StylePicker />
        </div>
        <div className={s.section}>
          <Text weight="semibold">{tr`明暗`}</Text>
          <RadioGroup className={s.radios} layout="horizontal" aria-label={tr`明暗`} value={mode} onChange={(_, d) => setMode(d.value as typeof mode)}>
            <Radio value="system" label={tr`跟随系统`} />
            <Radio value="light" label={tr`浅色`} />
            <Radio value="dark" label={tr`深色`} />
          </RadioGroup>
        </div>
        <div className={s.section}>
          <Text weight="semibold">{tr`强调色`}</Text>
          <AccentPicker />
        </div>
        <div className={s.section}>
          <Text weight="semibold">{tr`卡片样式`}</Text>
          <CardStylePicker />
        </div>
        <div className={s.section}>
          <Text weight="semibold">{tr`减少动态效果`}</Text>
          <RadioGroup className={s.radios} layout="horizontal" aria-label={tr`减少动态效果`} value={motionPref} onChange={(_, d) => setMotion(d.value as typeof motionPref)}>
            <Radio value="system" label={tr`跟随系统`} />
            <Radio value="reduce" label={tr`开`} />
            <Radio value="full" label={tr`关`} />
          </RadioGroup>
        </div>
      </DrawerBody>
    </OverlayDrawer>
  );
}
