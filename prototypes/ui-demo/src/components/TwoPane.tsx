/**
 * "左侧栏 + 右侧主内容"页面模板：设置、命名规则共用，保证两页的侧栏宽度、页面标题、条目样式、主内容宽度一致。
 * 侧栏贯通布局（简约）时页面标题已显示在顶部标题栏，这里不再重复。
 */
import { forwardRef } from "react";
import { Text, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { useSidebarLayout } from "../theme/context";

/** 侧栏宽度与主内容最大宽度（两页共用） */
export const PANE_SIDE_WIDTH = 220;
export const PANE_CONTENT_MAX = 860;

const useStyles = makeStyles({
  root: { display: "grid", gridTemplateColumns: `${PANE_SIDE_WIDTH}px minmax(0,1fr)`, height: "100%" },
  side: { padding: "18px 10px", borderRight: "1px solid var(--b23-stroke)", display: "flex", flexDirection: "column", gap: "2px", overflowY: "auto" },
  title: { padding: "0 12px 12px" },
  main: { overflow: "auto", padding: "18px 28px 60px" },
  smooth: { scrollBehavior: "smooth" },
  content: { maxWidth: `${PANE_CONTENT_MAX}px` },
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
}

export const TwoPane = forwardRef<HTMLDivElement, Props>(function TwoPane({ title, sideLabel, side, children, smooth, contentClassName }, mainRef) {
  const s = useStyles();
  const sidebarLayout = useSidebarLayout();
  return (
    <div className={s.root}>
      <nav className={s.side} aria-label={sideLabel}>
        {!sidebarLayout && (
          <Text size={500} weight="semibold" className={s.title}>
            {title}
          </Text>
        )}
        {side}
      </nav>
      <div ref={mainRef} className={mergeClasses(s.main, smooth && s.smooth)}>
        <div className={mergeClasses(s.content, contentClassName)}>{children}</div>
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
