/**
 * 从媒体库移除（草案 03 §7）：默认只移除记录，可以选择把文件一起移入回收站。不提供永久删除。
 *
 * 移除的是所选作品里的全部条目。按“文件缺失”等状态筛选时，列出的作品里往往还有文件完好的条目，
 * 所以先写明一共多少、其中多少是完好的（core 统计）。
 */
import { useEffect, useState } from "react";
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, MessageBar, MessageBarBody, Radio, RadioGroup, Text } from "@fluentui/react-components";
import { library } from "../../core/api";
import { errorText } from "../../core/errors";
import type { ItemStatus, MediaItemId, RemoveFiles, RemovePreview } from "../../core/types.gen";
import { useNotify } from "../../components/notify";
import { useSurfaceMotion } from "../../theme/context";
import { tr } from "../../i18n";
import { STATE_LABEL } from "./labels";

export interface RemoveTarget {
  ids: MediaItemId[];
  /** 只移除一部作品或一个条目时写出名字 */
  title?: string;
  /** 从按状态筛选的作品列表里选出来的：筛选的是作品，移除的是其中的全部条目 */
  status?: ItemStatus | null;
}

export function RemoveDialog({ target, onClose, onDone }: { target: RemoveTarget; onClose: () => void; onDone: () => void }) {
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const [files, setFiles] = useState<RemoveFiles>("none");
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<RemovePreview | null>(null);
  const [error, setError] = useState<unknown>(null);
  const n = target.ids.length;
  useEffect(() => {
    let live = true;
    void library
      .removePreview(target.ids)
      .then((p) => live && setPreview(p))
      .catch((e: unknown) => live && setError(e));
    return () => {
      live = false;
    };
  }, [target.ids]);

  const confirm = async () => {
    setBusy(true);
    try {
      const r = await library.removeRecords(target.ids, files);
      if (r.failed.length) notify.info(tr`${r.failed.length} 个条目没有移除`, errorText(r.failed[0][1]), "warning");
      else notify.info(tr`已移除 ${r.removed.length} 个条目的记录`, files === "trash" ? tr`${r.deleted_files.length} 个文件已移入回收站` : undefined, "success");
      onDone();
      onClose();
    } catch (e) {
      notify.error(e, tr`移除记录失败`);
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(_, d) => !d.open && !busy && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 480 }}>
        <DialogBody>
          <DialogTitle>{tr`从媒体库中移除`}</DialogTitle>
          <DialogContent style={{ display: "grid", gap: 12 }}>
            <Text style={{ overflowWrap: "anywhere" }}>
              {target.title ? (n > 1 ? tr`“${target.title}”，共 ${n} 个条目` : tr`“${target.title}”`) : tr`选中的 ${n} 个条目`}
            </Text>
            {preview ? (
              <Text style={{ overflowWrap: "anywhere" }}>
                {target.title
                  ? tr`共 ${preview.files} 个文件，其中 ${preview.files_intact} 个完好`
                  : tr`来自 ${preview.works} 部作品，共 ${preview.files} 个文件，其中 ${preview.files_intact} 个完好`}
              </Text>
            ) : error ? (
              <Text>{tr`没能统计文件：${errorText(error)}`}</Text>
            ) : (
              <Text>{tr`正在统计…`}</Text>
            )}
            {target.status && target.status !== "complete" && !!preview?.files_intact && (
              <MessageBar intent="warning" layout="multiline">
                <MessageBarBody>
                  {tr`筛选的是作品，移除的是作品里的全部条目，包括文件完好的。只想移除“${STATE_LABEL[target.status]}”的条目时，先在排序菜单里改为“按单个条目”显示，再选择。`}
                </MessageBarBody>
              </MessageBar>
            )}
            <RadioGroup value={files} onChange={(_, d) => setFiles(d.value as RemoveFiles)} aria-label={tr`文件`}>
              <Radio value="none" label={tr`只移除记录，保留已下载的文件`} />
              <Radio value="trash" label={tr`移除记录，并把文件移入回收站`} />
            </RadioGroup>
          </DialogContent>
          <DialogActions>
            <Button disabled={busy} onClick={onClose}>{tr`取消`}</Button>
            <Button appearance="primary" disabled={busy || !n || (!preview && !error)} onClick={() => void confirm()}>
              {files === "trash" ? tr`移除并放入回收站` : tr`移除记录`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
