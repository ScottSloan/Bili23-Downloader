/**
 * 通知收件箱（标题栏的铃铛）：列出没有处理的通知，可以逐条或全部关闭；原因消除后 core 会自己撤回。
 * 新通知到达时另外弹一次提示；风控暂停已经有顶部横幅（StatusBanner），不重复弹。
 */
import { useEffect, useState } from "react";
import {
  Button,
  CounterBadge,
  Popover,
  PopoverSurface,
  PopoverTrigger,
  Text,
  Tooltip,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import { Alert20Regular, Dismiss16Regular, ErrorCircle20Filled, Info20Filled, Warning20Filled } from "@fluentui/react-icons";
import { useNotify } from "../components/notify";
import { describeNotice } from "../core/errors";
import { onEvent } from "../core/events";
import type { Notice, NoticeSeverity } from "../core/types.gen";
import { useNotices, useUi } from "../store";
import { fmtWhen } from "../util/format";
import { tr } from "../i18n";

const useStyles = makeStyles({
  trigger: { position: "relative" },
  badge: { position: "absolute", top: "2px", right: "2px", pointerEvents: "none" },
  surface: { width: "min(380px, calc(100vw - 32px))", padding: "14px 8px 8px", display: "grid", gap: "8px" },
  head: { display: "flex", alignItems: "center", justifyContent: "space-between", padding: "0 8px", minHeight: "32px" },
  list: { display: "grid", gap: "2px", maxHeight: "min(420px, calc(100vh - 160px))", overflowY: "auto", margin: 0, padding: 0, listStyle: "none" },
  row: {
    display: "grid",
    gridTemplateColumns: "20px minmax(0,1fr) auto",
    gap: "10px",
    alignItems: "start",
    padding: "8px",
    borderRadius: "var(--b23-r-m)",
  },
  body: { display: "grid", gap: "4px", justifyItems: "start", overflowWrap: "anywhere" },
  meta: { color: tokens.colorNeutralForeground3 },
  empty: { padding: "20px 8px 24px", textAlign: "center", color: tokens.colorNeutralForeground3 },
});

const ICON: Record<NoticeSeverity, React.ReactElement> = {
  info: <Info20Filled color={tokens.colorNeutralForeground3} />,
  warning: <Warning20Filled color={tokens.colorStatusWarningForeground1} />,
  error: <ErrorCircle20Filled color={tokens.colorStatusDangerForeground1} />,
};

/** 能在设置里解决的通知：对应的设置项 */
function settingOf(n: Notice): { section: string; label: string } | null {
  if (n.code === "MEDIA_FFMPEG_MISSING") return { section: "advanced", label: "FFmpeg" };
  if (n.context?.field === "output_dir") return { section: "download", label: tr`默认保存位置` };
  return null;
}

export function NoticeCenter() {
  const s = useStyles();
  const items = useNotices((x) => x.items);
  const dismiss = useNotices((x) => x.dismiss);
  const [open, setOpen] = useState(false);
  const { error, info } = useNotify();

  useEffect(
    () =>
      onEvent("notice", (n) => {
        // 同类通知再次发生时只更新次数，不反复打扰
        if (n.code !== "RISK_412" && n.count === 1) info(describeNotice(n), undefined, n.severity);
      }),
    [info],
  );

  const close = (ids: string[]) => void dismiss(ids).catch((e: unknown) => error(e, tr`无法关闭通知`));
  const label = items.length ? tr`通知（${items.length}）` : tr`通知`;

  return (
    <Popover open={open} onOpenChange={(_, d) => setOpen(d.open)} positioning="below-end" trapFocus>
      <PopoverTrigger disableButtonEnhancement>
        <Tooltip content={label} relationship="label">
          <Button
            appearance="subtle"
            className={s.trigger}
            icon={
              <>
                <Alert20Regular />
                {items.length > 0 && <CounterBadge className={s.badge} count={items.length} size="small" color="danger" aria-hidden />}
              </>
            }
          />
        </Tooltip>
      </PopoverTrigger>
      <PopoverSurface className={s.surface} aria-label={tr`通知`}>
        <div className={s.head}>
          <Text weight="semibold" size={400}>
            {tr`通知`}
          </Text>
          {items.length > 1 && (
            <Button appearance="subtle" size="small" onClick={() => close(items.map((n) => n.notice_id))}>
              {tr`全部关闭`}
            </Button>
          )}
        </div>
        {items.length ? (
          <ul className={s.list}>
            {items.map((n) => {
              const setting = settingOf(n);
              return (
                <li key={n.notice_id} className={s.row}>
                  {ICON[n.severity]}
                  <div className={s.body}>
                    <Text>{describeNotice(n)}</Text>
                    <Text size={200} className={s.meta}>
                      {fmtWhen(n.at_ms)}
                      {n.count > 1 && tr` · ${n.count} 次`}
                    </Text>
                    {setting && (
                      <Button
                        size="small"
                        onClick={() => {
                          setOpen(false);
                          useUi.getState().setSearchFocus({ kind: "setting", ...setting });
                          useUi.getState().setPage("settings");
                        }}
                      >
                        {tr`前往设置`}
                      </Button>
                    )}
                  </div>
                  <Tooltip content={tr`关闭`} relationship="label">
                    <Button appearance="subtle" size="small" icon={<Dismiss16Regular />} onClick={() => close([n.notice_id])} />
                  </Tooltip>
                </li>
              );
            })}
          </ul>
        ) : (
          <Text className={s.empty}>{tr`没有新通知`}</Text>
        )}
      </PopoverSurface>
    </Popover>
  );
}
