/**
 * 标题栏的全局搜索框：搜索媒体库、下载任务、收藏、已打开的解析标签与条目、设置项和功能；
 * 粘贴链接 / BV 号时回车直接在新标签解析（保留原来"标题栏粘贴即解析"的用法）。
 * 结果面板按需加载（React.lazy），第一次聚焦时才下载。Ctrl+K 或 Ctrl+L 聚焦。
 */
import { Suspense, lazy, useEffect, useRef, useState } from "react";
import { Input, makeStyles, mergeClasses } from "@fluentui/react-components";
import { Search20Regular } from "@fluentui/react-icons";
import { useEffective } from "../theme/context";
import type { PanelHandle } from "./SearchPanel";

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

  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && (k === "k" || k === "l")) {
        e.preventDefault();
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
        onKeyDown={(e) => {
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
        contentAfter={<span style={{ fontSize: 11, opacity: 0.6, whiteSpace: "nowrap" }}>Ctrl+K</span>}
        placeholder={compact ? "搜索或粘贴链接" : "搜索功能、媒体，或粘贴链接解析"}
        appearance="filled-darker"
        size="medium"
        role="combobox"
        aria-expanded={open}
        aria-autocomplete="list"
      />
      {loaded && open && (
        <Suspense fallback={null}>
          <SearchPanel ref={panel} q={q} ctx={{ dark }} onDone={close} />
        </Suspense>
      )}
    </div>
  );
}
