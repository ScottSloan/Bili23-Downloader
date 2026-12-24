/** 收编、刷新结束后的结果：各有多少，没有成功的列出原因。 */
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Text, makeStyles, tokens } from "@fluentui/react-components";
import { describeError } from "../../core/errors";
import type { AdoptReport, RefreshReport } from "../../core/types.gen";
import { useSurfaceMotion } from "../../theme/context";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  content: { display: "grid", gap: "12px" },
  counts: { display: "grid", gridTemplateColumns: "auto minmax(0,1fr)", gap: "6px 16px", alignItems: "baseline", margin: 0 },
  n: { margin: 0, fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold, fontVariantNumeric: "tabular-nums", textAlign: "right" },
  what: { color: tokens.colorNeutralForeground2 },
  list: { margin: 0, padding: 0, listStyleType: "none", display: "grid", gap: "4px", fontSize: tokens.fontSizeBase200, overflowWrap: "anywhere" },
  muted: { color: tokens.colorNeutralForeground3 },
  warn: { color: tokens.colorStatusWarningForeground1 },
});

export type Report = { kind: "adopt"; dir: string; r: AdoptReport } | { kind: "refresh"; r: RefreshReport };

/** 最多列出这么多行，其余写数量 */
const SHOWN = 50;

function Lines({ title, items }: { title: string; items: { key: string; text: string; why?: string }[] }) {
  const s = useStyles();
  if (!items.length) return null;
  return (
    <div style={{ display: "grid", gap: 4 }}>
      <Text weight="semibold">{title}</Text>
      <ul className={s.list}>
        {items.slice(0, SHOWN).map((x) => (
          <li key={x.key}>
            {x.text}
            {x.why && <span className={s.muted}>{tr`：${x.why}`}</span>}
          </li>
        ))}
        {items.length > SHOWN && <li className={s.muted}>{tr`另外还有 ${items.length - SHOWN} 项`}</li>}
      </ul>
    </div>
  );
}

function Counts({ rows }: { rows: [number, string][] }) {
  const s = useStyles();
  return (
    <dl className={s.counts}>
      {rows.map(([n, what]) => (
        <div key={what} style={{ display: "contents" }}>
          <dd className={s.n}>{n}</dd>
          <dt className={s.what}>{what}</dt>
        </div>
      ))}
    </dl>
  );
}

function AdoptResult({ r, dir }: { r: AdoptReport; dir: string }) {
  const s = useStyles();
  const nothing = !r.registered && !r.already_known;
  const rows: [number, string][] = [
    [r.registered, tr`新登记`],
    [r.already_known, tr`已经在媒体库中`],
    [r.unrecognized, tr`没有认出来源`],
  ];
  if (r.part_unresolved) rows.push([r.part_unresolved, tr`只认出是哪个稿件，不确定是第几个分P`]);
  return (
    <>
      <Text className={s.muted} style={{ overflowWrap: "anywhere" }}>
        {dir}
      </Text>
      {r.cancelled && <Text>{tr`已取消，取消之前读完的照常登记。`}</Text>}
      <Counts rows={rows} />
      {nothing && r.unrecognized > 0 && <Text>{tr`只能认出本程序或 2.x 下载的文件：视频里带有来源标记，或者旁边有它写的 JSON、NFO。`}</Text>}
      <Lines title={tr`可能损坏的文件`} items={(r.damaged ?? []).map((p) => ({ key: p, text: p }))} />
    </>
  );
}

function RefreshResult({ r }: { r: RefreshReport }) {
  const s = useStyles();
  const rest = r.total - r.refreshed - r.failed;
  const rows: [number, string][] = [[r.refreshed, tr`已更新`]];
  if (r.failed) rows.push([r.failed, tr`没有更新，保留原来的信息`]);
  if (rest > 0) rows.push([rest, tr`还没有处理`]);
  if (r.files_written) rows.push([r.files_written, tr`个 NFO、JSON 文件已重写`]);
  return (
    <>
      {r.stopped && <Text className={s.warn}>{tr`提前停下：${describeError(r.stopped)}`}</Text>}
      {r.cancelled && <Text>{tr`已取消，已经更新的保留。`}</Text>}
      <Counts rows={rows} />
      <Lines title={tr`没有更新的条目`} items={r.problems.map((p) => ({ key: p.item_id, text: p.title, why: describeError(p.error) }))} />
      <Lines title={tr`没能写入的 NFO、JSON`} items={r.files_failed.map((e, i) => ({ key: String(i), text: describeError(e) }))} />
      <Lines title={tr`没有重写的 NFO、JSON（改过，或者不是本程序写的）`} items={r.files_skipped.map((p) => ({ key: p, text: p }))} />
    </>
  );
}

export function ReportDialog({ report, onClose }: { report: Report; onClose: () => void }) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 600 }}>
        <DialogBody style={{ maxHeight: "calc(100vh - 88px)" }}>
          <DialogTitle>{report.kind === "adopt" ? tr`文件夹已读完` : tr`刷新结束`}</DialogTitle>
          <DialogContent className={s.content}>{report.kind === "adopt" ? <AdoptResult r={report.r} dir={report.dir} /> : <RefreshResult r={report.r} />}</DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={onClose}>{tr`知道了`}</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
