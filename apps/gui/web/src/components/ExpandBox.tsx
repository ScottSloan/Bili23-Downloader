/**
 * 可收起的输入框：默认是一个只有图标的按钮，点开后展开成输入框并自动聚焦；
 * 失去焦点且没有内容时自动收回，Esc 清空并收回。用于解析页的筛选。
 */
import { useEffect, useRef } from "react";
import { Button, Input, Tooltip, useMergedRefs } from "@fluentui/react-components";
import { Dismiss12Regular } from "@fluentui/react-icons";
import { AnimatePresence, motion } from "motion/react";
import { enter, exit } from "../theme/motion";
import { tr } from "../i18n";

interface Props {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  value: string;
  onChange: (v: string) => void;
  icon: React.ReactElement;
  /** 按钮的悬停提示，也是输入框的占位文字与可访问名称 */
  label: string;
  width?: number;
  /** 收起时的按钮：在别处清除内容后，焦点可以放到它上面 */
  buttonRef?: React.Ref<HTMLButtonElement>;
}

export function ExpandBox({ open, onOpenChange, value, onChange, icon, label, width = 240, buttonRef }: Props) {
  const ref = useRef<HTMLInputElement>(null);
  const btnRef = useRef<HTMLButtonElement>(null);
  const btnRefs = useMergedRefs(btnRef, buttonRef);
  // 点按钮打开时把焦点移进来，清空并收起时把焦点还给按钮；
  // 切回一个本来就有筛选词的标签页、失去焦点自动收起时不动焦点
  const moveFocus = useRef(false);
  useEffect(() => {
    if (moveFocus.current) (open ? ref.current : btnRef.current)?.focus();
    moveFocus.current = false;
  }, [open]);
  const clear = () => {
    moveFocus.current = true;
    onChange("");
    onOpenChange(false);
  };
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
            aria-label={label}
            placeholder={label}
            contentBefore={icon}
            contentAfter={<Button size="small" appearance="transparent" icon={<Dismiss12Regular />} aria-label={tr`清空并收起`} onClick={clear} />}
            onChange={(_, d) => onChange(d.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && !e.nativeEvent.isComposing) clear();
            }}
            onBlur={() => !value && onOpenChange(false)}
          />
        </motion.span>
      ) : (
        <motion.span key="btn" initial={{ opacity: 0 }} animate={{ opacity: 1, transition: enter }} exit={{ opacity: 0, transition: exit }}>
          <Tooltip content={label} relationship="label">
            <Button
              ref={btnRefs}
              size="small"
              appearance="subtle"
              icon={icon}
              onClick={() => {
                moveFocus.current = true;
                onOpenChange(true);
              }}
            />
          </Tooltip>
        </motion.span>
      )}
    </AnimatePresence>
  );
}
