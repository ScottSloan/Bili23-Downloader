/**
 * 互动视频的剧情分支：解析后还没有条目，要用户确认才逐个读取剧情节点（`parse.explore_interactive`，
 * 一个节点一次请求，分支多的要读一会儿）。读到的节点随时出现，可以取消，已读到的保留。
 * 状态与正在进行的操作来自 core 的来源摘要，刷新界面、恢复标签页之后仍然看得到、取消得了。
 */
import { useState } from "react";
import { Button, Spinner, Text, makeStyles, tokens } from "@fluentui/react-components";
import { BranchFork20Regular, BranchFork24Regular } from "@fluentui/react-icons";
import type { ParseSource } from "../../model/parse";
import { useParse } from "../../store";
import { EmptyHint } from "../../components/EmptyHint";
import { useNotify } from "../../components/notify";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  bar: { display: "flex", alignItems: "center", gap: "8px", flexShrink: 0 },
  muted: { color: tokens.colorNeutralForeground3, whiteSpace: "nowrap" },
});

function useExplore(src: ParseSource, sessionId: string) {
  const exploreInteractive = useParse((x) => x.exploreInteractive);
  const cancelOperation = useParse((x) => x.cancelOperation);
  const notify = useNotify();
  // 点了"取消"到 core 停下之间（正在等的请求要先返回），按钮不能再点
  const [cancelling, setCancelling] = useState<string>();
  const op = src.interactive?.operationId;
  return {
    start: () => void exploreInteractive(sessionId, src.id).catch((e: unknown) => notify.error(e, tr`没有读完剧情分支`)),
    cancel: () => {
      if (!op) return;
      setCancelling(op);
      void cancelOperation(op).catch((e: unknown) => {
        setCancelling(undefined);
        notify.error(e, tr`取消失败`);
      });
    },
    cancelling: !!op && cancelling === op,
  };
}

/** 一行的进度与操作：批量解析的来源行里、单个来源的结果区下方。已读完时不显示 */
export function InteractiveBar({ src, sessionId, compact = false }: { src: ParseSource; sessionId: string; compact?: boolean }) {
  const s = useStyles();
  const { start, cancel, cancelling } = useExplore(src, sessionId);
  const it = src.interactive;
  if (!it || it.status === "complete") return null;
  if (it.status === "exploring")
    return (
      <div className={s.bar} role="status" data-no-marquee>
        <Spinner size="tiny" label={cancelling ? tr`正在取消…` : tr`正在读取剧情分支，已找到 ${it.count} 个`} labelPosition="after" />
        <Button size="small" disabled={cancelling} onClick={cancel}>
          {tr`取消`}
        </Button>
      </div>
    );
  return (
    <div className={s.bar} data-no-marquee>
      {it.status === "partial" && !compact && (
        <Text size={200} className={s.muted}>
          {tr`剧情分支没有读完，已找到 ${it.count} 个`}
        </Text>
      )}
      <Button size="small" icon={<BranchFork20Regular />} onClick={start}>
        {it.status === "partial" ? tr`重新读取剧情分支` : tr`读取剧情分支`}
      </Button>
    </div>
  );
}

/** 单个互动视频、还没有读到节点时，占满结果区的提示 */
export function InteractiveHint({ src, sessionId }: { src: ParseSource; sessionId: string }) {
  const { start, cancel, cancelling } = useExplore(src, sessionId);
  if (src.interactive?.status === "exploring")
    return (
      <EmptyHint
        icon={<Spinner />}
        text={cancelling ? tr`正在取消…` : tr`正在读取剧情分支…`}
        action={
          <Button disabled={cancelling} onClick={cancel}>
            {tr`取消`}
          </Button>
        }
      />
    );
  return (
    <EmptyHint
      icon={<BranchFork24Regular />}
      text={tr`这是互动视频，要先读取剧情分支才能选择和下载。分支较多时需要一些时间，可以随时取消。`}
      action={
        <Button appearance="primary" onClick={start}>
          {tr`读取剧情分支`}
        </Button>
      }
    />
  );
}
