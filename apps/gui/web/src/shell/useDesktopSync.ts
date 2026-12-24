/** 把桌面偏好（托盘、置顶、通知、云母效果）告诉宿主：界面偏好读进来之后一次，以后每次改动都立即生效。 */
import { useEffect } from "react";
import { desktop } from "../core/api";
import { inTauri } from "../core/invoke";
import { useDesktop, useUi } from "../store";
import { useEffective } from "../theme/context";

export function useDesktopSync(hydrated: boolean) {
  const prefs = useUi((x) => x.desktop);
  const dark = useEffective().mode === "dark";

  useEffect(() => {
    if (!inTauri) return;
    desktop
      .status()
      .then((status) => useDesktop.setState({ status }))
      .catch((e: unknown) => console.warn("读取桌面环境失败", e));
  }, []);

  useEffect(() => {
    if (!inTauri || !hydrated) return;
    desktop.apply(prefs, dark).catch((e: unknown) => console.warn("桌面设置没有生效", e));
  }, [hydrated, prefs, dark]);
}
