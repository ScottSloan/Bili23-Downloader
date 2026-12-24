/**
 * 查重问题（草案 03 §6.2；取代 2.x 逐个排队弹窗）：core 按设置里的策略查重，策略为"每次询问"的任务停在
 * "等待决定"（`awaiting_decision`），这里把它们按情形汇总在一个对话框里，每种情形选一种处理方式，
 * 交给 `task.resolve_conflicts`。判定与可选动作的校验都在 core。
 */
import { useState } from "react";
import { Button, Checkbox, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Dropdown, Link, Option, tokens } from "@fluentui/react-components";
import type { ConflictDecision, DedupAction } from "../../core/types.gen";
import type { Task } from "../../model/task";
import { DEDUP_ACTION_LABEL, type DedupCaseDef, useDedupCases } from "../../model/dedup";
import { useConfig } from "../../store";
import { useSurfaceMotion } from "../../theme/context";
import { useNotify } from "../../components/notify";
import { CONTROL_WIDTH_WIDE, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";
import { tr } from "../../i18n";

/** 先列出的条目数，其余的点"展开"再看 */
const PREVIEW = 3;

function CaseItems({ items }: { items: Task[] }) {
  const [open, setOpen] = useState(false);
  const more = items.length - PREVIEW;
  return (
    <>
      <ul style={{ margin: 0, paddingLeft: 20, fontSize: 12, lineHeight: "18px", color: tokens.colorNeutralForeground2 }}>
        {(open ? items : items.slice(0, PREVIEW)).map((t) => (
          <li key={t.id}>{t.title}</li>
        ))}
      </ul>
      {more > 0 && (
        <Link onClick={() => setOpen(!open)} aria-expanded={open} style={{ justifySelf: "start", marginLeft: 20, fontSize: 12 }}>
          {open ? tr`收起` : tr`展开其余 ${more} 项`}
        </Link>
      )}
    </>
  );
}

/** 能回答的动作：该情形允许的动作，去掉"每次询问" */
const answers = (c: DedupCaseDef) => c.actions.filter((a) => a !== "ask");

export function ConflictDialog({ tasks, onClose, onResolve }: { tasks: Task[]; onClose: () => void; onResolve: (d: ConflictDecision[]) => Promise<unknown> }) {
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const setConfig = useConfig((x) => x.set);
  const [choice, setChoice] = useState<Record<string, DedupAction>>({});
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState(false);
  const cases = useDedupCases();
  const groups = cases.map((c) => ({ c, items: tasks.filter((t) => t.question?.case === c.case) })).filter((g) => g.items.length);
  const value = (c: DedupCaseDef) => choice[c.case] ?? answers(c)[0];

  const confirm = async () => {
    setBusy(true);
    try {
      const decisions = groups.flatMap(({ c, items }) => items.map((t) => ({ id: t.id, choice: value(c) })));
      await onResolve(decisions);
      if (remember) for (const { c } of groups) await setConfig(`library.dedup.${c.key}`, value(c));
      onClose();
    } catch (e) {
      notify.error(e, tr`没有完成处理`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 600 }}>
        <DialogBody style={{ maxHeight: "calc(100vh - 88px)" }}>
          <DialogTitle>{tr`有 ${tasks.length} 项可能已经下载过`}</DialogTitle>
          <DialogContent>
            <OptionGroup>
              {groups.map(({ c, items }) => (
                <OptionRow
                  key={c.case}
                  label={tr`${c.label}（${items.length}）`}
                  desc={c.desc}
                  control={
                    <Dropdown
                      {...fitListbox}
                      value={DEDUP_ACTION_LABEL[value(c)]}
                      selectedOptions={[value(c)]}
                      onOptionSelect={(_, d) => d.optionValue && setChoice({ ...choice, [c.case]: d.optionValue as DedupAction })}
                      style={{ minWidth: 0, width: CONTROL_WIDTH_WIDE }}
                    >
                      {answers(c).map((a) => (
                        <Option key={a} value={a}>
                          {DEDUP_ACTION_LABEL[a]}
                        </Option>
                      ))}
                    </Dropdown>
                  }
                  below={<CaseItems items={items} />}
                />
              ))}
            </OptionGroup>
          </DialogContent>
          <DialogActions fluid position="start" style={{ gridColumn: "1 / -1", width: "100%", justifyContent: "space-between", alignItems: "center" }}>
            <Checkbox label={tr`以后都这样处理`} checked={remember} onChange={(_, d) => setRemember(!!d.checked)} style={{ marginLeft: -8 }} />
            <span style={{ display: "flex", gap: 8 }}>
              <Button appearance="secondary" onClick={onClose}>
                {tr`稍后处理`}
              </Button>
              <Button appearance="primary" disabled={busy || !groups.length} onClick={() => void confirm()}>
                {tr`确定`}
              </Button>
            </span>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
