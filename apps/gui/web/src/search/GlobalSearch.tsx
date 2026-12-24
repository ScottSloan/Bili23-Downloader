/**
 * 标题栏的全局搜索框：搜索媒体库、下载任务、收藏、已打开的标签页与解析结果、设置项和功能；
 * 粘贴链接 / BV 号时回车直接在新标签页中解析。
 * 结果面板按需加载（React.lazy），第一次聚焦时才下载。Ctrl+K 或 Ctrl+L 聚焦。
 */
import { Suspense, lazy, useEffect, useId, useRef, useState } from "react";
import { Input, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { Search20Regular } from "@fluentui/react-icons";
import { usePlatform } from "../shell/WindowControls";
import { useEffective } from "../theme/context";
import type { PanelHandle } from "./SearchPanel";
import { tr } from "../i18n";

const SearchPanel = lazy(() => import("./SearchPanel"));

const useStyles = makeStyles({
  wrap: { position: "relative", width: "100%" },
  box: {
    width: "100%",
    backgroundColor: "var(--b23-inset)",
    border: "1px solid var(--b23-stroke)",
    borderRadius: "var(--b23-r-m)",
    ":hover": { backgroundColor: "var(--b23-inset-hover)" },
    ":focus-within": { backgroundColor: "var(--b23-card)" },
  },
});

export function GlobalSearch({ className, compact }: { className?: string; compact?: boolean }) {
  const s = useStyles();
  const [q, setQ] = useState("");
  const [open, setOpen] = useState(false);
  // 面板代码只在第一次聚焦后加载
  const [loaded, setLoaded] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const panel = useRef<PanelHandle>(null);
  const dark = useEffective().mode === "dark";
  const mac = usePlatform() === "mac";
  // 键盘焦点一直在输入框里，读屏靠 aria-activedescendant 知道当前高亮的是哪一项
  const listId = useId();
  const [activeId, setActiveId] = useState<string>();

  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && (k === "k" || k === "l")) {
        e.preventDefault();
        // 有对话框或抽屉开着时，搜索框在它后面，不去抢焦点
        if (document.querySelector('[aria-modal="true"]')) return;
        inputRef.current?.focus();
        inputRef.current?.select();
      }
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  }, []);

  const close = () => {
    setOpen(false);
    setQ("");
    inputRef.current?.blur();
  };

  return (
    <div className={mergeClasses(s.wrap, className)}>
      <Input
        ref={inputRef}
        className={s.box}
        value={q}
        onChange={(_, d) => {
          setQ(d.value);
          setOpen(true);
        }}
        onFocus={() => {
          setLoaded(true);
          setOpen(true);
        }}
        onBlur={() => setOpen(false)}
        onPaste={(e) => {
          // 单行输入框会直接去掉换行，几条链接会粘成一条，所以先换成空格
          const text = e.clipboardData.getData("text").trim();
          if (!/[\r\n]/.test(text)) return;
          e.preventDefault();
          // 用 insertText 插入：光标位置、撤销都与普通粘贴一样
          document.execCommand("insertText", false, text.replace(/\s*[\r\n]+\s*/g, " "));
        }}
        onKeyDown={(e) => {
          // 输入法正在选词：回车、方向键、Esc 归输入法
          if (e.nativeEvent.isComposing) return;
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            setOpen(true);
            panel.current?.move(e.key === "ArrowDown" ? 1 : -1);
          } else if (e.key === "Enter") {
            e.preventDefault();
            panel.current?.run();
          } else if (e.key === "Escape") {
            e.preventDefault();
            close();
          }
        }}
        contentBefore={<Search20Regular />}
        contentAfter={open || q ? undefined : <span style={{ fontSize: 11, opacity: 0.6, whiteSpace: "nowrap" }}>{mac ? "⌘K" : "Ctrl+K"}</span>}
        placeholder={compact ? tr`搜索或粘贴链接` : tr`搜索功能、媒体，或粘贴链接解析`}
        appearance="filled-darker"
        size="medium"
        // 简约侧栏里的窄框：字小一号，占位文字才放得下
        input={compact ? { style: { fontSize: tokens.fontSizeBase200 } } : undefined}
        role="combobox"
        aria-label={tr`全局搜索`}
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-activedescendant={open ? activeId : undefined}
        aria-autocomplete="list"
      />
      {loaded && open && (
        <Suspense fallback={null}>
          <SearchPanel ref={panel} q={q} ctx={{ dark }} listId={listId} onActive={setActiveId} onDone={close} />
        </Suspense>
      )}
    </div>
  );
}
