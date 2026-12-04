/**
 * 动效规范（demo 版）：时长与缓动对齐 Fluent 的 motion token，
 * 只在"帮助理解"的地方使用：视图切换时元素的去向、列表增删、面板进出、状态变化。
 *
 * - 减少动态效果时：位移、缩放立即到位，淡入淡出照常（Motion 的 reducedMotion="always" 行为）。
 */
import type { Transition } from "motion/react";

/** 对应 Fluent 的 durationFaster / Fast / Normal / Gentle / Slow */
export const DUR = {
  faster: 0.1,
  fast: 0.15,
  normal: 0.2,
  gentle: 0.25,
  slow: 0.3,
} as const;

/** 对应 Fluent 的 curveDecelerateMid / curveAccelerateMid / curveEasyEase */
export const EASE = {
  decelerate: [0.1, 0.9, 0.2, 1] as [number, number, number, number],
  accelerate: [0.9, 0.1, 1, 0.2] as [number, number, number, number],
  easy: [0.33, 0, 0.67, 1] as [number, number, number, number],
};

/** 进场：减速曲线 */
export const enter: Transition = { duration: DUR.normal, ease: EASE.decelerate };
/** 离场：加速曲线，比进场更短 */
export const exit: Transition = { duration: DUR.fast, ease: EASE.accelerate };
/** 布局 / 共享元素：弹簧，无明显回弹 */
export const layoutSpring: Transition = { type: "spring", stiffness: 520, damping: 42, mass: 0.9 };
/** 强调用的弹跳：只用在"任务已加入下载"时导航上的下载入口 */
export const popSpring: Transition = { type: "spring", stiffness: 420, damping: 14 };

export const pageVariants = {
  initial: { opacity: 0, y: 8 },
  animate: { opacity: 1, y: 0, transition: enter },
  exit: { opacity: 0, y: -4, transition: exit },
};
