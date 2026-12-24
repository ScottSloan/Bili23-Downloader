/** 解析记录（2.x 的历史记录窗口）：按标题或链接搜索，按来源类型筛选，可以逐条删除或全部清除。 */
import { useMemo, useState } from "react";
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Dropdown,
  Input,
  Option,
  Text,
  Tooltip,
  tokens,
} from "@fluentui/react-components";
import { Delete16Regular, Search16Regular } from "@fluentui/react-icons";
import { kindLabelOf } from "../../model/parse";
import { useUi } from "../../store";
import type { RecentParse } from "../../store/ui";
import { useSurfaceMotion } from "../../theme/context";
import { fmtWhen } from "../../util/format";
import { kindIcon } from "./kindIcon";
import { useStartStyles } from "./startStyles";
import { tr } from "../../i18n";

const ALL = "all";

export function HistoryRow({ r, onOpen }: { r: RecentParse; onOpen: () => void }) {
  const s = useStartStyles();
  return (
    <button className={s.recentRow} onClick={onOpen} title={`${r.title}
${r.url}`}>
      <span className={s.recentIcon}>{kindIcon(r.kind)}</span>
      <span className={s.title}>{r.title}</span>
      <span className={s.muted}>{kindLabelOf(r.kind)}</span>
      <span className={s.muted} style={{ minWidth: 72, textAlign: "right", fontVariantNumeric: "tabular-nums" }}>
        {fmtWhen(r.time)}
      </span>
    </button>
  );
}

export function HistoryDialog({ open, onClose, onOpen }: { open: boolean; onClose: () => void; onOpen: (url: string) => void }) {
  const surfaceMotion = useSurfaceMotion();
  const items = useUi((x) => x.recentParses);
  const remove = useUi((x) => x.removeRecentParse);
  const clear = useUi((x) => x.clearRecentParses);
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState(ALL);
  const kinds = useMemo(() => [...new Set(items.map((r) => kindLabelOf(r.kind)))], [items]);
  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    return items.filter((r) => (kind === ALL || kindLabelOf(r.kind) === kind) && (!q || r.title.toLowerCase().includes(q) || r.url.toLowerCase().includes(q)));
  }, [items, query, kind]);

  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 720 }}>
        <DialogBody>
          <DialogTitle>{tr`解析记录`}</DialogTitle>
          <DialogContent style={{ display: "grid", gap: 10, gridTemplateRows: "auto minmax(0,1fr)" }}>
            <div style={{ display: "flex", gap: 8 }}>
              <Input
                style={{ flex: 1 }}
                contentBefore={<Search16Regular />}
                placeholder={tr`搜索标题或链接`}
                aria-label={tr`搜索解析记录`}
                value={query}
                onChange={(_, d) => setQuery(d.value)}
              />
              <Dropdown
                aria-label={tr`来源类型`}
                style={{ minWidth: 130 }}
                value={kind === ALL ? tr`全部类型` : kind}
                selectedOptions={[kind]}
                onOptionSelect={(_, d) => setKind(d.optionValue ?? ALL)}
              >
                <Option value={ALL}>{tr`全部类型`}</Option>
                {kinds.map((k) => (
                  <Option key={k} value={k}>
                    {k}
                  </Option>
                ))}
              </Dropdown>
            </div>
            <div style={{ height: "min(420px, 55vh)", overflowY: "auto" }}>
              {shown.map((r) => (
                <div key={r.url} style={{ display: "grid", gridTemplateColumns: "minmax(0,1fr) auto", alignItems: "center" }}>
                  <HistoryRow
                    r={r}
                    onOpen={() => {
                      onClose();
                      onOpen(r.url);
                    }}
                  />
                  <Tooltip content={tr`删除这条记录`} relationship="label">
                    <Button size="small" appearance="subtle" icon={<Delete16Regular />} onClick={() => remove(r.url)} />
                  </Tooltip>
                </div>
              ))}
              {!shown.length && (
                <Text block align="center" style={{ padding: 32, color: tokens.colorNeutralForeground3 }}>
                  {tr`没有符合条件的记录`}
                </Text>
              )}
            </div>
          </DialogContent>
          <DialogActions>
            <Button
              onClick={() => {
                clear();
                onClose();
              }}
            >
              {tr`清除全部记录`}
            </Button>
            <Button appearance="primary" onClick={onClose}>
              {tr`关闭`}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
