import { createContext, useContext } from "react";
import type { ColorMode } from "./directions";

/** 实际生效的明暗与动效设置（已把"跟随系统"解析成具体值） */
export const EffectiveCtx = createContext<{ mode: ColorMode; reduceMotion: boolean }>({ mode: "light", reduceMotion: false });
export const useEffective = () => useContext(EffectiveCtx);
