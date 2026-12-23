/** 右下角的提示（Fluent Toast）：错误按 core 的错误码给出文案，详情里带诊断信息。 */
import { useCallback, useMemo } from "react";
import { Toast, ToastBody, ToastTitle, useToastController } from "@fluentui/react-components";
import { errorDetail, errorText } from "../core/errors";
import { TOASTER_ID } from "./toaster";

export function useNotify() {
  const { dispatchToast } = useToastController(TOASTER_ID);
  const error = useCallback(
    (e: unknown, title?: string) => {
      console.warn(title ?? "操作失败", e);
      const detail = errorDetail(e);
      dispatchToast(
        <Toast>
          <ToastTitle>{title ?? errorText(e)}</ToastTitle>
          {(title || detail) && <ToastBody subtitle={detail}>{title ? errorText(e) : undefined}</ToastBody>}
        </Toast>,
        { intent: "error", timeout: 6000 },
      );
    },
    [dispatchToast],
  );
  const info = useCallback(
    (title: string, body?: string, intent: "info" | "success" | "warning" | "error" = "info") => {
      dispatchToast(
        <Toast>
          <ToastTitle>{title}</ToastTitle>
          {body && <ToastBody>{body}</ToastBody>}
        </Toast>,
        { intent },
      );
    },
    [dispatchToast],
  );
  return useMemo(() => ({ error, info }), [error, info]);
}
