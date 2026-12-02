/**
 * 页面左上角的大标题（媒体库、下载、命名规则、设置共用），保证字号、行高、位置一致：
 * 20px 半粗、行高 28px；所在区域统一为距页面顶部 18px、左侧 20px（见 PAGE_PAD）。
 * 侧栏贯通布局（简约）时页面标题已显示在顶部标题栏，这里不显示。
 */
import { makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { useSidebarLayout } from "../theme/context";

/** 页面头部的上、左内边距 */
export const PAGE_PAD = { top: 18, left: 20 } as const;

const useStyles = makeStyles({
  title: {
    margin: 0,
    fontSize: tokens.fontSizeBase500,
    lineHeight: "28px",
    fontWeight: tokens.fontWeightSemibold,
    whiteSpace: "nowrap",
    flexShrink: 0,
  },
});

export function PageTitle({ children, className }: { children: React.ReactNode; className?: string }) {
  const s = useStyles();
  if (useSidebarLayout()) return null;
  return <h1 className={mergeClasses(s.title, className)}>{children}</h1>;
}
