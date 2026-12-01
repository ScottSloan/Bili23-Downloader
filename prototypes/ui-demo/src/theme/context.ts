import { createContext, useContext } from "react";
import { getDirection, type ColorMode } from "./directions";
import { useUi } from "../store";

/** 实际生效的明暗与动效设置（已把"跟随系统"解析成具体值） */
export const EffectiveCtx = createContext<{ mode: ColorMode; reduceMotion: boolean }>({ mode: "light", reduceMotion: false });
export const useEffective = () => useContext(EffectiveCtx);

/** 当前主题风格是否为侧栏贯通布局（此时页面标题显示在顶部标题栏，页面内不再重复大标题） */
export function useSidebarLayout(): boolean {
  return getDirection(useUi((x) => x.direction)).layout === "sidebar";
}
