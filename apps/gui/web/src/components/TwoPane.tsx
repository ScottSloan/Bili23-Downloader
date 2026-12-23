/**
 * "左侧栏 + 右侧主内容"页面模板：设置、命名规则共用，保证两页的侧栏宽度、页面标题、条目样式、主内容宽度一致。
 * 侧栏贯通布局（简约）时页面标题已显示在顶部标题栏，这里不再重复。
 */
import { forwardRef } from "react";
import { Button } from "@fluentui/react-components";
import { ArrowLeft16Regular } from "@fluentui/react-icons";
import { makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { PAGE_PAD, PageTitle, SCROLL_PAD_RIGHT } from "./PageTitle";

/** 侧栏宽度（两页共用） */
export const PANE_SIDE_WIDTH = 220;

const useStyles = makeStyles({
  root: { display: "grid", gridTemplateColumns: `${PANE_SIDE_WIDTH}px minmax(0,1fr)`, height: "100%" },
  side: { padding: `${PAGE_PAD.top}px 10px`, borderRight: "1px solid var(--b23-stroke)", display: "flex", flexDirection: "column", gap: "2px", overflowY: "auto", /* 条目多时滚动，不压扁 */ "& > *": { flexShrink: 0 } },
  // 侧栏左内边距 10px + 10px = 页面统一的 20px
  title: { padding: `0 ${PAGE_PAD.x - 10}px 12px` },
  // 内容区拉通到右边（与下载页一致），不限制最大宽度
  main: { overflow: "auto", scrollbarGutter: "stable", padding: `${PAGE_PAD.top}px ${SCROLL_PAD_RIGHT}px 60px ${PAGE_PAD.x}px` },
  smooth: { scrollBehavior: "smooth" },
  item: {
    display: "flex",
    alignItems: "center",
    gap: "10px",
    padding: "8px 12px",
    border: "none",
    background: "transparent",
    color: tokens.colorNeutralForeground2,
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase300,
    textAlign: "left",
    flexShrink: 0,
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  itemOn: {
    background: "var(--b23-brand-softer)",
    color: tokens.colorNeutralForeground1,
    fontWeight: tokens.fontWeightSemibold,
    ":hover": { background: "var(--b23-brand-soft)" },
  },
});

interface Props {
  title: string;
  /** 侧栏的无障碍名称 */
  sideLabel: string;
  /** 侧栏条目（用 PaneItem） */
  side: React.ReactNode;
  children: React.ReactNode;
  /** 主内容滚动时平滑滚动（设置页点侧栏跳转用） */
  smooth?: boolean;
  /** 主内容的额外样式（例如命名页的网格间距） */
  contentClassName?: string;
  /** 子页面的返回入口（例如命名规则返回设置），显示在侧栏标题上方 */
  back?: { label: string; onClick: () => void };
}

export const TwoPane = forwardRef<HTMLDivElement, Props>(function TwoPane({ title, sideLabel, side, children, smooth, contentClassName, back }, mainRef) {
  const s = useStyles();
  return (
    <div className={s.root}>
      <nav className={s.side} aria-label={sideLabel}>
        {back && (
          <Button appearance="subtle" size="small" icon={<ArrowLeft16Regular />} onClick={back.onClick} style={{ alignSelf: "flex-start", marginBottom: 6 }}>
            {back.label}
          </Button>
        )}
        <PageTitle className={s.title}>{title}</PageTitle>
        {side}
      </nav>
      <div ref={mainRef} className={mergeClasses(s.main, smooth && s.smooth)}>
        <div className={contentClassName}>{children}</div>
      </div>
    </div>
  );
});

/** 侧栏条目：图标可选；内容可以是一行文字，也可以是"名称 + 说明"两行 */
export function PaneItem({ active, icon, onClick, children }: { active?: boolean; icon?: React.ReactElement; onClick?: () => void; children: React.ReactNode }) {
  const s = useStyles();
  return (
    <button className={mergeClasses(s.item, active && s.itemOn)} onClick={onClick} aria-current={active ? "true" : undefined}>
      {icon}
      {children}
    </button>
  );
}
