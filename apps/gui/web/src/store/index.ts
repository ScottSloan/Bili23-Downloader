/**
 * 前端状态（Zustand）。按 ADR-008，前端只持有视图状态、选中状态、表单草稿和动画状态；
 * 业务数据（解析结果、任务、媒体库、配置）都来自 core。
 */
export * from "./ui";
export * from "./app";
export * from "./config";
export * from "./parse";
export * from "./tasks";
export * from "./naming";
export * from "./library";
export * from "./notices";
export * from "./account";
export * from "./desktop";
