/** 把粘贴进来的一条 2.x 规则转换成 3.x 规则（`naming.import_v2`，草案 02 §9.1）。不读取 2.x 的任何文件。 */
import { useState } from "react";
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Field, Text, Textarea, tokens } from "@fluentui/react-components";
import { naming } from "../../core/api";
import type { ImportResult, Template } from "../../core/types.gen";
import { useNotify } from "../../components/notify";
import { useSurfaceMotion } from "../../theme/context";
import { Hint } from "./PreviewCard";
import { importIssueText } from "./rules";
import { tr } from "../../i18n";

export function ImportDialog({ open, onClose, onImport }: { open: boolean; onClose: () => void; onImport: (t: Template) => void }) {
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const [source, setSource] = useState("");
  const [result, setResult] = useState<ImportResult | null>(null);
  const close = () => {
    setSource("");
    setResult(null);
    onClose();
  };
  const convert = () => naming.importV2(source.trim()).then(setResult).catch((e: unknown) => notify.error(e, tr`转换失败`));
  const template = result?.template;
  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && close()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>{tr`从 2.x 规则转换`}</DialogTitle>
          <DialogContent style={{ display: "grid", gap: 12 }}>
            <Field label={tr`2.x 的命名规则`} hint={tr`在 2.x 的命名规则设置里复制，一次一条`}>
              <Textarea
                value={source}
                onChange={(_, d) => {
                  setSource(d.value);
                  setResult(null);
                }}
                placeholder="{season_title}/{episode_title}"
                resize="vertical"
                spellCheck={false}
                textarea={{ style: { fontFamily: tokens.fontFamilyMonospace } }}
              />
            </Field>
            {result && (
              <div aria-live="polite" style={{ display: "grid", gap: 6 }}>
                <Text weight="semibold">{template ? tr`转换结果` : tr`这条规则不能自动转换`}</Text>
                {result.text && <Text style={{ fontFamily: tokens.fontFamilyMonospace, wordBreak: "break-all" }}>{result.text}</Text>}
                {result.issues.map((i, n) => (
                  <Hint key={n} {...importIssueText(i)} />
                ))}
              </div>
            )}
          </DialogContent>
          <DialogActions>
            <Button onClick={close}>{tr`取消`}</Button>
            {template ? (
              <Button
                appearance="primary"
                onClick={() => {
                  onImport(template);
                  close();
                }}
              >
                {tr`新建为规则`}
              </Button>
            ) : (
              <Button appearance="primary" disabled={!source.trim()} onClick={() => void convert()}>
                {tr`转换`}
              </Button>
            )}
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
