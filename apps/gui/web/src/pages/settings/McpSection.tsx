/**
 * 设置 › AI 助手（MCP）（ADR-010）：界面内的端点、AI 能做什么、给客户端用的配置。
 * 令牌不经过网页：显示的配置用圆点代替，复制由宿主写剪贴板。
 */
import { useCallback, useEffect, useState } from "react";
import { Button, Switch, makeStyles, tokens } from "@fluentui/react-components";
import { ask } from "@tauri-apps/plugin-dialog";
import { OptionGroup, OptionRow } from "../../components/OptionList";
import { useNotify } from "../../components/notify";
import { mcp } from "../../core/api";
import { describeError } from "../../core/errors";
import { onMcpState } from "../../core/events";
import type { CoreError, McpProgramProblem, McpStatus } from "../../core/types.gen";
import { useConfig, useConfigValue } from "../../store/config";
import { NumberItem, type SaveConfig } from "./ConfigItems";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  code: {
    margin: 0,
    padding: "10px 12px",
    borderRadius: "var(--b23-r-m)",
    border: "1px solid var(--b23-stroke)",
    background: tokens.colorNeutralBackground3,
    fontFamily: tokens.fontFamilyMonospace,
    fontSize: tokens.fontSizeBase200,
    lineHeight: tokens.lineHeightBase300,
    whiteSpace: "pre-wrap",
    overflowWrap: "anywhere",
    userSelect: "text",
  },
  failed: { color: tokens.colorPaletteRedForeground1 },
});

const PROGRAM_PROBLEM: Record<McpProgramProblem, string> = {
  app_image: tr`AppImage 每次运行的路径都不一样，不能写进配置。请从发布页下载单独的命令行包，在客户端里填写其中 bili23 的完整路径，参数填 mcp`,
  translocated: tr`请先把程序移到“应用程序”文件夹，再重新打开`,
  missing: tr`没有找到命令行程序 bili23，它应该和本程序在同一个文件夹`,
};

function failure(e: CoreError, port: number): string {
  const reason = e.context?.reason;
  if (reason === "port_in_use") return tr`端口 ${port} 已被其他程序占用，请换一个端口，或退出那个程序后重试`;
  if (reason === "port_denied") return tr`系统不允许使用端口 ${port}，请换一个端口`;
  return describeError(e);
}

function Toggle({ configKey, label, desc, onSave }: { configKey: string; label: string; desc?: string; onSave: SaveConfig }) {
  const loaded = useConfig((x) => x.values !== null);
  const on = useConfigValue(configKey, false);
  return <OptionRow label={label} desc={desc} anchor={label} control={<Switch disabled={!loaded} checked={on} onChange={(_, d) => onSave(configKey, d.checked)} />} />;
}

export function McpSection({ className, onSave }: { className?: string; onSave: SaveConfig }) {
  const s = useStyles();
  const notify = useNotify();
  const loaded = useConfig((x) => x.values !== null);
  const enabled = useConfigValue("mcp.enabled", false);
  const port = useConfigValue("mcp.port", 23360);
  const [status, setStatus] = useState<McpStatus | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => void mcp.status().then(setStatus).catch((e: unknown) => console.warn("读取 MCP 状态失败", e)), []);
  useEffect(() => {
    load();
    return onMcpState(load);
  }, [load]);

  const copy = (what: "stdio" | "http" | "token") =>
    mcp
      .copy(what)
      .then(() => notify.info(what === "token" ? tr`令牌已复制` : tr`配置已复制`, undefined, "success"))
      .catch((e: unknown) => notify.error(e, tr`没有复制成功`));
  const retry = async () => {
    setBusy(true);
    try {
      setStatus(await mcp.retry());
    } catch (e) {
      notify.error(e);
    } finally {
      setBusy(false);
    }
  };
  const resetToken = async () => {
    try {
      const ok = await ask(tr`旧的令牌立即失效。直接连接的客户端要换上新的配置；用 bili23 mcp 的不受影响。`, {
        title: tr`重新生成令牌`,
        kind: "warning",
        okLabel: tr`重新生成`,
        cancelLabel: tr`取消`,
      });
      if (!ok) return;
      await mcp.resetToken();
      notify.info(tr`令牌已重新生成`, undefined, "success");
    } catch (e) {
      notify.error(e, tr`令牌没有重新生成`);
    }
  };

  const running = status?.state === "running";
  const failed = status?.state === "failed" && status.error;
  const stateText = failed ? failure(failed, port) : running && status.port ? tr`正在运行，端口 ${status.port}` : tr`正在启动…`;

  return (
    <OptionGroup id="set-mcp" title={tr`AI 助手（MCP）`} className={className}>
      <OptionRow
        label={tr`允许 AI 客户端连接正在运行的程序`}
        desc={tr`实验性功能。打开后，AI 新建的下载直接出现在下载列表里；关闭时，程序打开期间 AI 只能解析和查询。只接受这台电脑上的连接`}
        anchor={tr`允许 AI 客户端连接正在运行的程序`}
        control={<Switch disabled={!loaded} checked={enabled} onChange={(_, d) => onSave("mcp.enabled", d.checked)} />}
        subOpen={enabled}
      >
        <OptionRow
          label={tr`运行状态`}
          desc={
            <span role="status" className={failed ? s.failed : undefined}>
              {stateText}
            </span>
          }
          control={
            failed ? (
              <Button disabled={busy} onClick={() => void retry()}>
                {tr`重试`}
              </Button>
            ) : undefined
          }
        />
        <NumberItem configKey="mcp.port" fallback={23360} min={1024} max={65535} label={tr`端口`} desc={tr`改过之后，直接连接的客户端要换上新的配置`} onSave={onSave} />
        <OptionRow
          label={tr`访问令牌`}
          desc={tr`保存在系统凭据库中。拿到它的程序可以在这台电脑上管理你的下载`}
          anchor={tr`访问令牌`}
          control={
            <>
              <Button disabled={!running} onClick={() => void copy("token")}>{tr`复制令牌`}</Button>
              <Button disabled={!running} onClick={() => void resetToken()}>{tr`重新生成`}</Button>
            </>
          }
        />
      </OptionRow>
      <Toggle configKey="mcp.read_only" label={tr`只允许 AI 查看`} desc={tr`不能新建、暂停、继续、重试或取消下载`} onSave={onSave} />
      <Toggle configKey="mcp.allow_history" label={tr`允许 AI 读取历史记录和稍后再看`} onSave={onSave} />
      <OptionRow
        label={tr`客户端配置`}
        desc={status?.stdio_problem ? PROGRAM_PROBLEM[status.stdio_problem] : tr`粘贴到 AI 客户端的 MCP 设置里，不含令牌。程序没有打开时也能用`}
        anchor={tr`客户端配置`}
        control={status?.stdio_config ? <Button onClick={() => void copy("stdio")}>{tr`复制配置`}</Button> : undefined}
        below={status?.stdio_config ? <pre className={s.code}>{status.stdio_config}</pre> : undefined}
      />
      {enabled && status?.http_config && (
        <OptionRow
          label={tr`直接连接的配置`}
          desc={tr`给不能启动本机程序、但支持 HTTP 的客户端用，只在程序打开时可用。复制的内容含令牌，不要发给别人`}
          anchor={tr`直接连接的配置`}
          control={<Button onClick={() => void copy("http")}>{tr`复制配置`}</Button>}
          below={<pre className={s.code}>{status.http_config}</pre>}
        />
      )}
      <OptionRow label={tr`会发给 AI 服务的内容`} desc={tr`解析结果、任务列表和文件路径会发给你使用的 AI 服务。登录信息和播放地址不会发出`} />
    </OptionGroup>
  );
}
