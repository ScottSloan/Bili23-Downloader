/**
 * 通知收件箱：没有处理的通知由 core 保存（`notice.pending`），这里只是它的副本。
 * 启动时取一次，之后按 `notice` / `notice.dismissed` 事件更新。
 */
import { create } from "zustand";
import { notice as noticeApi } from "../core/api";
import { onEvent } from "../core/events";
import type { Notice } from "../core/types.gen";

interface NoticesState {
  /** 最新的在前 */
  items: Notice[];
  init: () => Promise<void>;
  dismiss: (ids: string[]) => Promise<void>;
}

let started = false;

export const useNotices = create<NoticesState>((set) => {
  const reload = async () => set({ items: await noticeApi.pending() });
  return {
    items: [],
    init: async () => {
      if (started) return;
      started = true;
      // 先订阅再取：中间到达的通知不会漏掉
      onEvent("notice", (n) => {
        if (n.sticky) set((s) => ({ items: [n, ...s.items.filter((x) => x.notice_id !== n.notice_id)] }));
      });
      onEvent("notice.dismissed", ({ notice_ids }) => set((s) => ({ items: s.items.filter((x) => !notice_ids.includes(x.notice_id)) })));
      onEvent("system.resync", () => void reload().catch((e: unknown) => console.warn("读取通知失败", e)));
      await reload();
    },
    // 由 `notice.dismissed` 事件从列表中移除
    dismiss: (ids) => noticeApi.dismiss(ids),
  };
});
