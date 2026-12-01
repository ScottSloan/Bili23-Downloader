/**
 * 下载前查重：多个条目同时命中时汇总在一个对话框里，按情形分组，可统一选择也可展开逐条看
 * （草案 03 §6.2；取代 2.x 逐个排队弹窗）。判定由 core 完成，这里只是展示。
 */
import { useState } from "react";
import {
  Accordion,
  AccordionHeader,
  AccordionItem,
  AccordionPanel,
  Button,
  Checkbox,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  Radio,
  RadioGroup,
  Text,
  tokens,
} from "@fluentui/react-components";
import type { ParseItem } from "../../mock/parse";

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
      desc: "媒体库里已经有相同画质的文件。",
      options: [
        { value: "skip", label: "跳过" },
        { value: "again", label: "仍然下载（另存一份）" },
        { value: "replace", label: "覆盖（旧文件移入回收站）" },
      ],
      defaultValue: "skip",
      items: by("complete"),
    },
    {
      key: "missing",
      title: "下载过，但文件缺失",
      desc: "文件已不在原来的位置，可能被移动或删除。",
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
      desc: "这些条目正在下载或排队，再加一次会重复下载。",
      options: [
        { value: "skip", label: "跳过" },
        { value: "again", label: "仍然再下载一份" },
      ],
      defaultValue: "skip",
      items: by("downloading", "queued"),
    },
    {
      key: "offline",
      title: "文件在未接入的磁盘上",
      desc: "无法确认文件是否还在。",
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
  const [choice, setChoice] = useState<Record<string, string>>({});
  const value = (c: DupCase) => choice[c.key] ?? c.defaultValue;
  const skipped = cases.reduce((n, c) => n + (value(c) === "skip" ? c.items.length : 0), 0);
  const hits = cases.reduce((n, c) => n + c.items.length, 0);
  return (
    <Dialog open={open} onOpenChange={(_, d) => !d.open && onCancel()}>
      <DialogSurface style={{ maxWidth: 560 }}>
        <DialogBody>
          <DialogTitle>有 {hits} 项可能已经下载过</DialogTitle>
          <DialogContent>
            <Text block style={{ marginBottom: 12, color: tokens.colorNeutralForeground3 }}>
              其余 {total - hits} 项会直接加入下载队列。请为下面每种情况选择处理方式：
            </Text>
            <Accordion multiple collapsible defaultOpenItems={cases.map((c) => c.key)}>
              {cases.map((c) => (
                <AccordionItem key={c.key} value={c.key} style={{ marginBottom: 8, border: "1px solid var(--b23-stroke)", borderRadius: "var(--b23-r-l)" }}>
                  <AccordionHeader expandIconPosition="end">
                    <Text weight="semibold">
                      {c.title}（{c.items.length}）
                    </Text>
                  </AccordionHeader>
                  <AccordionPanel>
                    <Text size={200} block style={{ color: tokens.colorNeutralForeground3 }}>
                      {c.desc}
                    </Text>
                    <RadioGroup layout="horizontal" value={value(c)} onChange={(_, d) => setChoice({ ...choice, [c.key]: d.value })}>
                      {c.options.map((o) => (
                        <Radio key={o.value} value={o.value} label={o.label} />
                      ))}
                    </RadioGroup>
                    <ul style={{ margin: "4px 0 8px", paddingLeft: 20, maxHeight: 96, overflow: "auto", fontSize: 12, color: tokens.colorNeutralForeground2 }}>
                      {c.items.map((i) => (
                        <li key={i.id}>
                          {i.title}
                          {i.libNote && <span style={{ opacity: 0.6 }}> · {i.libNote}{i.quality ? ` · ${i.quality}` : ""}</span>}
                        </li>
                      ))}
                    </ul>
                  </AccordionPanel>
                </AccordionItem>
              ))}
            </Accordion>
            <Checkbox label="以后遇到同样的情况都这样处理（可以在设置中修改）" />
          </DialogContent>
          <DialogActions>
            <Button appearance="secondary" onClick={onCancel}>
              取消
            </Button>
            <Button appearance="primary" onClick={() => onConfirm(new Set(cases.filter((c) => value(c) === "skip").flatMap((c) => c.items.map((i) => i.id))))}>
              下载 {total - skipped} 项
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
