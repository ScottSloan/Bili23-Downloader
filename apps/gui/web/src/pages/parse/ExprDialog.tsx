/**
 * 用表达式选择（从"选择"菜单的二级入口打开）：输入时即时预览会选中多少项或哪里写错，
 * 下方列出常用写法，点一下追加到输入框。回车或"选择"生效，替换当前选择。
 */
import { useEffect, useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Input,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import { Code20Regular } from "@fluentui/react-icons";
import type { ParseSession } from "../../model/parse";
import { useSurfaceMotion } from "../../theme/context";
import { EXPR_HINTS, useResolvedExpr } from "./selectExpr";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  body: { display: "grid", gap: "12px" },
  status: { fontSize: tokens.fontSizeBase200, minHeight: "18px" },
  hints: { display: "flex", flexWrap: "wrap", gap: "6px" },
  hint: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    padding: "4px 8px",
    borderRadius: "var(--b23-r-m)",
    border: "1px solid var(--b23-stroke)",
    background: "transparent",
    color: tokens.colorNeutralForeground2,
    cursor: "pointer",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase200,
    ":hover": { background: tokens.colorSubtleBackgroundHover, color: tokens.colorNeutralForeground1 },
  },
  code: { fontFamily: tokens.fontFamilyMonospace, color: "var(--b23-brand-fg)" },
  label: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
});

export function ExprDialog({
  open,
  session,
  onCancel,
  onApply,
}: {
  open: boolean;
  session: ParseSession;
  onCancel: () => void;
  onApply: (ids: Set<string>) => void;
}) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  const [expr, setExpr] = useState("");
  const ref = useRef<HTMLInputElement>(null);
  const r = useResolvedExpr(session.id, expr) ?? { ids: new Set<string>() };
  const ok = !r.error && r.ids.size > 0;
  const note = [r.needsLoading && tr`还有未加载的页，只按已加载的部分选择`, r.libraryUnavailable && tr`媒体库查不了，未按库内状态过滤`].filter(Boolean).join(tr`；`);
  const status = !expr.trim()
    ? tr`多个条件用空格分隔，! 表示排除`
    : (r.error ?? (r.ids.size ? tr`将选中 ${r.ids.size} 项，替换当前选择${note ? tr`（${note}）` : ""}` : tr`没有符合条件的条目`));

  useEffect(() => {
    if (open) setTimeout(() => ref.current?.focus(), 0);
  }, [open]);

  const apply = () => ok && onApply(r.ids);

  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onCancel()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 520 }}>
        <DialogBody>
          <DialogTitle>{tr`用表达式选择`}</DialogTitle>
          <DialogContent className={s.body}>
            <Input
              ref={ref}
              value={expr}
              onChange={(_, d) => setExpr(d.value)}
              onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), apply())}
              contentBefore={<Code20Regular />}
              placeholder={tr`例如 1-12 !5`}
              aria-label={tr`选择表达式`}
              style={{ fontFamily: tokens.fontFamilyMonospace }}
            />
            <div className={s.status} role="status" style={{ color: r.error ? tokens.colorStatusDangerForeground1 : tokens.colorNeutralForeground3 }}>
              {status}
            </div>
            <div className={s.label}>{tr`常用写法`}</div>
            <div className={s.hints}>
              {EXPR_HINTS.map((h) => (
                <button
                  key={h.expr}
                  className={s.hint}
                  onClick={() => {
                    setExpr((v) => (v.trim() ? `${v.trim()} ${h.expr}` : h.expr));
                    ref.current?.focus();
                  }}
                >
                  <span className={s.code}>{h.expr}</span>
                  {h.desc}
                </button>
              ))}
            </div>
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" onClick={onCancel}>
              {tr`取消`}
            </Button>
            <Button appearance="primary" disabled={!ok} onClick={apply}>
              {tr`选择`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
