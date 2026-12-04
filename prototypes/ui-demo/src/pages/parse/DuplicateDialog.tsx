/**
 * 下载前查重：多个条目同时命中时汇总在一个对话框里，按情形分组，每种情形选一种处理方式，条目列在下面
 * （草案 03 §6.2；取代 2.x 逐个排队弹窗）。判定由 core 完成，这里只是展示。
 */
import { useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Dropdown,
  Link,
  Option,
  Text,
  tokens,
} from "@fluentui/react-components";
import type { ParseItem } from "../../mock/parse";
import { useSurfaceMotion } from "../../theme/context";
import { CONTROL_WIDTH_WIDE, OptionGroup, OptionRow, fitListbox } from "../../components/OptionList";

export interface DupCase {
  key: "complete" | "missing" | "offline" | "downloading";
  title: string;
  desc: string;
  options: { value: string; label: string }[];
  defaultValue: string;
  items: ParseItem[];
}

export function buildCases(items: ParseItem[]): DupCase[] {
  const by = (...k: ParseItem["lib"][]) => items.filter((i) => k.includes(i.lib));
  const cases: DupCase[] = [
    {
      key: "complete",
      title: "已下载，文件存在",
      desc: "媒体库里已经有这些条目",
      options: [
        { value: "skip", label: "跳过" },
        { value: "again", label: "另存一份" },
        { value: "replace", label: "覆盖（旧文件移入回收站）" },
      ],
      defaultValue: "skip",
      items: by("complete"),
    },
    {
      key: "missing",
      title: "下载过，但文件缺失",
      desc: "文件已不在原来的位置，可能被移动或删除",
      options: [
        { value: "redownload", label: "重新下载" },
        { value: "skip", label: "跳过" },
      ],
      defaultValue: "redownload",
      items: by("missing"),
    },
    {
      key: "downloading",
      title: "已在下载队列中",
      desc: "这些条目正在下载或排队，再加一次会重复下载",
      options: [
        { value: "skip", label: "跳过" },
        { value: "again", label: "另存一份" },
      ],
      defaultValue: "skip",
      items: by("downloading", "queued"),
    },
    {
      key: "offline",
      title: "文件在未接入的磁盘上",
      desc: "无法确认文件是否还在",
      options: [
        { value: "skip", label: "跳过" },
        { value: "here", label: "下载到当前保存位置" },
      ],
      defaultValue: "skip",
      items: by("offline"),
    },
  ];
  return cases.filter((c) => c.items.length);
}

/** 先列出的条目数，其余的点"展开"再看 */
const PREVIEW = 3;

function CaseItems({ items }: { items: ParseItem[] }) {
  const [open, setOpen] = useState(false);
  const more = items.length - PREVIEW;
  return (
    <>
      <ul style={{ margin: 0, paddingLeft: 20, fontSize: 12, lineHeight: "18px", color: tokens.colorNeutralForeground2 }}>
        {(open ? items : items.slice(0, PREVIEW)).map((i) => (
          <li key={i.id}>
            {i.title}
            {i.quality && <span style={{ marginLeft: 8, color: tokens.colorNeutralForeground3 }}>{i.quality}</span>}
          </li>
        ))}
      </ul>
      {more > 0 && (
        <Link onClick={() => setOpen(!open)} aria-expanded={open} style={{ justifySelf: "start", marginLeft: 20, fontSize: 12 }}>
          {open ? "收起" : `展开其余 ${more} 项`}
        </Link>
      )}
    </>
  );
}

export function DuplicateDialog({
  open,
  cases,
  total,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  cases: DupCase[];
  total: number;
  onCancel: () => void;
  onConfirm: (skipIds: Set<string>) => void;
}) {
  const surfaceMotion = useSurfaceMotion();
  const [choice, setChoice] = useState<Record<string, string>>({});
  const value = (c: DupCase) => choice[c.key] ?? c.defaultValue;
  const skipped = cases.reduce((n, c) => n + (value(c) === "skip" ? c.items.length : 0), 0);
  const hits = cases.reduce((n, c) => n + c.items.length, 0);
  const confirm = () => onConfirm(new Set(cases.filter((c) => value(c) === "skip").flatMap((c) => c.items.map((i) => i.id))));
  // Ctrl+Enter 与主按钮相同。在捕获阶段拦下，免得焦点所在的下拉框同时被 Enter 打开；按住不放时不连续触发
  const onKeyDownCapture = (e: React.KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey) || e.key !== "Enter") return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) confirm();
  };
  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onCancel()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 600 }} onKeyDownCapture={onKeyDownCapture}>
        {/* 条目多时内容区滚动；上下各留 20px，不顶到窗口边缘（48px 是对话框自己的内边距） */}
        <DialogBody style={{ maxHeight: "calc(100vh - 88px)" }}>
          <DialogTitle>有 {hits} 项可能已经下载过</DialogTitle>
          <DialogContent>
            {total > hits && (
              <Text block style={{ marginBottom: 12, color: tokens.colorNeutralForeground3 }}>
                其余 {total - hits} 项会直接加入下载队列
              </Text>
            )}
            <OptionGroup>
              {cases.map((c) => (
                <OptionRow
                  key={c.key}
                  label={`${c.title}（${c.items.length}）`}
                  desc={c.desc}
                  control={
                    <Dropdown {...fitListbox}
                      value={c.options.find((o) => o.value === value(c))?.label}
                      selectedOptions={[value(c)]}
                      onOptionSelect={(_, d) => d.optionValue && setChoice({ ...choice, [c.key]: d.optionValue })}
                      style={{ minWidth: 0, width: CONTROL_WIDTH_WIDE }}
                    >
                      {c.options.map((o) => (
                        <Option key={o.value} value={o.value}>
                          {o.label}
                        </Option>
                      ))}
                    </Dropdown>
                  }
                  below={<CaseItems items={c.items} />}
                />
              ))}
            </OptionGroup>
          </DialogContent>
          <DialogActions fluid position="start" style={{ gridColumn: "1 / -1", width: "100%", justifyContent: "space-between", alignItems: "center" }}>
            <Checkbox label="以后都这样处理" style={{ marginLeft: -8 }} />
            <span style={{ display: "flex", gap: 8 }}>
              <Button appearance="secondary" onClick={onCancel}>
                取消
              </Button>
              <Button appearance="primary" onClick={confirm}>
                {total === skipped ? "全部跳过" : `下载 ${total - skipped} 项`}
              </Button>
            </span>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
