/**
 * 重新指定媒体库文件夹的位置（草案 03 §5.3）：选新位置 → core 抽样核对（`library.relocate_preview`）→
 * 确认后改写（`library.relocate_commit`）。核对没通过时说明情况，仍可强制改写；改写后可以撤销。
 */
import { useState } from "react";
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Spinner, Text, tokens } from "@fluentui/react-components";
import { library } from "../../core/api";
import { errorText } from "../../core/errors";
import type { RelocateReport, RootView } from "../../core/types.gen";
import { pickDirectory } from "../../components/DirPicker";
import { useSurfaceMotion } from "../../theme/context";
import { tr } from "../../i18n";

/** 已经核对过的报告（从"改用新位置"来、没有通过时）由 `initial` 传入 */
export function RelocateDialog({ root, initial, onClose, onDone }: { root: RootView; initial?: RelocateReport; onClose: () => void; onDone: () => void }) {
  const surfaceMotion = useSurfaceMotion();
  const [report, setReport] = useState<RelocateReport | null>(initial ?? null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const choose = async () => {
    const dir = await pickDirectory(tr`“${root.label ?? root.path}”现在在哪里？`, root.path);
    if (!dir) return;
    setBusy(true);
    setError(null);
    try {
      setReport(await library.relocatePreview(root.root_id, dir));
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const commit = async () => {
    if (!report) return;
    setBusy(true);
    try {
      await library.relocateCommit(root.root_id, report.new_path, !report.passed);
      onDone();
      onClose();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>{tr`重新指定位置`}</DialogTitle>
          <DialogContent style={{ display: "grid", gap: 12 }}>
            <Text>
              {tr`原来的位置：`}<span style={{ fontFamily: tokens.fontFamilyMonospace }}>{root.path}</span>
            </Text>
            {busy && <Spinner size="tiny" label={tr`正在核对…`} labelPosition="after" />}
            {report && (
              <Text style={{ color: report.passed ? tokens.colorNeutralForeground2 : tokens.colorStatusWarningForeground1 }}>
                {tr`新位置：`}<span style={{ fontFamily: tokens.fontFamilyMonospace }}>{report.new_path}</span>
                <br />
                {tr`抽查 ${report.sampled} 个文件，找到 ${report.matched} 个。${report.passed ? tr`可以改用这个位置。` : tr`大部分文件不在这里，确定要改用这个位置吗？`}`}</Text>
            )}
            {error && <Text style={{ color: tokens.colorStatusDangerForeground1 }}>{error}</Text>}
          </DialogContent>
          <DialogActions fluid>
            <Button onClick={onClose}>{tr`取消`}</Button>
            <Button disabled={busy} onClick={() => void choose()}>
              {report ? tr`换一个位置…` : tr`选择新位置…`}
            </Button>
            {report && (
              <Button appearance="primary" disabled={busy} onClick={() => void commit()}>
                {report.passed ? tr`改用这个位置` : tr`仍然改用`}
              </Button>
            )}
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
