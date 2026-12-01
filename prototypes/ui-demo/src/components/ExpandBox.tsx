/**
 * 可收起的输入框：默认是一个带图标（可选带文字）的按钮，点开后展开成输入框并自动聚焦；
 * 失去焦点且没有内容时自动收回，Esc 清空并收回。用于解析页的"筛选"和"选择表达式"，
 * 避免两个常驻输入框并排、被误认为同一种搜索框。
 */
import { useEffect, useRef } from "react";
import { Button, Input, Tooltip } from "@fluentui/react-components";
import { Dismiss12Regular } from "@fluentui/react-icons";
import { AnimatePresence, motion } from "motion/react";
import { enter, exit } from "../theme/motion";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  value: string;
  onChange: (v: string) => void;
  onEnter?: () => void;
  icon: React.ReactElement;
  label: string;
  placeholder: string;
  width?: number;
  tooltip?: string;
  ariaLabel: string;
  /** 收起时只显示图标（文字放进悬停提示） */
  iconOnly?: boolean;
}

export function ExpandBox({ open, onOpenChange, value, onChange, onEnter, icon, label, placeholder, width = 240, tooltip, ariaLabel, iconOnly }: Props) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (open) ref.current?.focus();
  }, [open]);
  return (
    <AnimatePresence mode="popLayout" initial={false}>
      {open ? (
        <motion.span
          key="box"
          initial={{ width: 0, opacity: 0 }}
          animate={{ width, opacity: 1, transition: enter }}
          exit={{ width: 0, opacity: 0, transition: exit }}
          style={{ display: "inline-flex", overflow: "hidden" }}
        >
          <Input
            ref={ref}
            size="small"
            style={{ width }}
            value={value}
            aria-label={ariaLabel}
            placeholder={placeholder}
            contentBefore={icon}
            contentAfter={
              <Button
                size="small"
                appearance="transparent"
                icon={<Dismiss12Regular />}
                aria-label="清空并收起"
                onClick={() => {
                  onChange("");
                  onOpenChange(false);
                }}
              />
            }
            onChange={(_, d) => onChange(d.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") onEnter?.();
              if (e.key === "Escape") {
                onChange("");
                onOpenChange(false);
              }
            }}
            onBlur={() => !value && onOpenChange(false)}
          />
        </motion.span>
      ) : (
        <motion.span key="btn" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: enter }} exit={{ opacity: 0, transition: exit }}>
          <Tooltip content={tooltip ?? label} relationship={iconOnly ? "label" : "description"}>
            <Button size="small" appearance="subtle" icon={icon} onClick={() => onOpenChange(true)}>
              {iconOnly ? undefined : label}
            </Button>
          </Tooltip>
        </motion.span>
      )}
    </AnimatePresence>
  );
}
