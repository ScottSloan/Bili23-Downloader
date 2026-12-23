/**
 * 解析完直接加入下载（2.x 的 auto_add_to_download_list）：批量解析多个链接、加载指定的几页时可以勾选。
 * 等操作结束后按默认设置建任务，不弹下载选项；操作被取消或失败时不建任务。
 */
import { useCallback } from "react";
import { useNotify } from "../../components/notify";
import { task } from "../../core/api";
import type { ParseSession } from "../../model/parse";
import { useParse, useUi } from "../../store";
import { DEFAULT_CREATE_OPTIONS } from "./DownloadOptionsDialog";

export function useDownloadAfter() {
  const notify = useNotify();
  return useCallback(
    async (sessionId: string, op: string, pick: (s: ParseSession) => string[]) => {
      const { settle, prepareDownload } = useParse.getState();
      try {
        const session = await settle(sessionId, op);
        const ids = session ? pick(session) : [];
        if (!ids.length) return;
        const report = await task.create(sessionId, await prepareDownload(sessionId, ids), DEFAULT_CREATE_OPTIONS);
        useUi.getState().pulseDownload();
        notify.info(`已加入下载队列：${report.tasks.length} 项`, undefined, "success");
      } catch (e) {
        notify.error(e, "没有自动加入下载");
      }
    },
    [notify.error, notify.info], // eslint-disable-line react-hooks/exhaustive-deps
  );
}
