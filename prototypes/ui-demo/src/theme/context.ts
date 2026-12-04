import { createContext, useContext, useState } from "react";
import { getDirection, type ColorMode } from "./directions";
import { useUi } from "../store";

/** 实际生效的明暗与动效设置（已把"跟随系统"解析成具体值） */
export const EffectiveCtx = createContext<{ mode: ColorMode; reduceMotion: boolean }>({ mode: "light", reduceMotion: false });
export const useEffective = () => useContext(EffectiveCtx);

/**
 * 对话框、抽屉的进出场：Fluent 用 Web Animations 播放，只看系统的"减少动态效果"，不看应用里的设置，global.css 也管不到，
 * 所以要减少动态效果时直接去掉。用法：<Dialog {...useSurfaceMotion()}>
 *
 * 里面就有这项设置的抽屉要传入 open：打开期间保持不变，否则一切换内容就会重新挂载，焦点也丢了。
 */
export function useSurfaceMotion(open = false) {
  const { reduceMotion } = useEffective();
  const [held, setHeld] = useState(reduceMotion);
  if (!open && held !== reduceMotion) setHeld(reduceMotion);
  return held ? { surfaceMotion: null } : {};
}

/** 当前主题风格是否为侧栏贯通布局（此时页面标题显示在顶部标题栏，页面内不再重复大标题） */
export function useSidebarLayout(): boolean {
  return getDirection(useUi((x) => x.direction)).layout === "sidebar";
}
