/** 桌面环境支持什么（宿主的 `desktop_status`）：托盘、云母效果。取到之前是 null，相关的设置项先不显示或停用。 */
import { create } from "zustand";
import type { DesktopStatus } from "../core/types.gen";

export const useDesktop = create<{ status: DesktopStatus | null }>()(() => ({ status: null }));

export const useMicaSupported = () => useDesktop((x) => x.status?.mica ?? false);
