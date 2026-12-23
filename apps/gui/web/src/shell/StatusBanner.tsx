/**
 * 内容区顶部的状态提示（浮在页面之上）：
 * - core 启动失败：说明原因，其他功能都不可用；
 * - 任务服务启动失败：通常是命令行 bili23 正在使用同一个数据目录（引擎持有者锁，P4 报告 §7）；
 * - 风控暂停：B 站返回 412 后解析的自动加载与下载派发都已停止，给“继续”入口（`task.run`）。
 */
import { useState } from "react";
import { Button, MessageBar, MessageBarActions, MessageBarBody, MessageBarTitle, makeStyles } from "@fluentui/react-components";
import { describeError, errorText } from "../core/errors";
import { useApp } from "../store";
import { tr } from "../i18n";

const useStyles = makeStyles({
  wrap: {
    position: "absolute",
    top: "10px",
    left: "50%",
    transform: "translateX(-50%)",
    width: "min(720px, calc(100% - 32px))",
    zIndex: 10,
    display: "grid",
    gap: "8px",
  },
});

export function StatusBanner() {
  const s = useStyles();
  const status = useApp((x) => x.status);
  const resume = useApp((x) => x.resume);
  const retryEngine = useApp((x) => x.retryTaskService);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!status) return null;

  const bars: React.ReactNode[] = [];
  if (status.start_error) {
    bars.push(
      <MessageBar key="start" intent="error" layout="multiline">
        <MessageBarBody>
          <MessageBarTitle>{tr`程序没有正常启动`}</MessageBarTitle>
          {tr`${describeError(status.start_error)}。请检查配置文件与数据目录，或查看日志。`}
        </MessageBarBody>
      </MessageBar>,
    );
  } else if (status.engine === "failed" && status.engine_error) {
    const holder = status.engine_holder;
    bars.push(
      <MessageBar key="engine" intent="warning" layout="multiline">
        <MessageBarBody>
          <MessageBarTitle>{tr`下载功能暂不可用`}</MessageBarTitle>
          {describeError(status.engine_error)}
          {holder && status.engine_error.code === "IO_ENGINE_BUSY" ? tr`。请先退出 ${holder.program}（PID ${holder.pid}），然后点“重试”。` : tr`。`}
        </MessageBarBody>
        <MessageBarActions>
          <Button
            disabled={busy}
            onClick={() => {
              setBusy(true);
              void retryEngine()
                .catch((e: unknown) => setError(errorText(e)))
                .finally(() => setBusy(false));
            }}
          >
            {tr`重试`}
          </Button>
        </MessageBarActions>
      </MessageBar>,
    );
  }
  if (status.risk_paused) {
    bars.push(
      <MessageBar key="risk" intent="warning" layout="multiline">
        <MessageBarBody>
          <MessageBarTitle>{tr`请求被 B 站风控拦截`}</MessageBarTitle>
          {tr`自动加载与新下载已暂停，正在进行的下载不受影响。可以稍后再试，或更换网络环境后点“继续”。`}
          {error && <div>{error}</div>}
        </MessageBarBody>
        <MessageBarActions>
          <Button
            appearance="primary"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              setError(null);
              resume()
                .catch((e) => setError(errorText(e)))
                .finally(() => setBusy(false));
            }}
          >
            {tr`继续`}
          </Button>
        </MessageBarActions>
      </MessageBar>,
    );
  }
  return bars.length ? <div className={s.wrap}>{bars}</div> : null;
}
