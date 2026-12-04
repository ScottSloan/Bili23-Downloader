/**
 * 页面左上角的大标题（媒体库、下载、命名规则、设置共用），保证字号、行高、位置一致：
 * 20px 半粗、行高 28px；位置由各页统一的边距 PAGE_PAD 决定。
 * 侧栏贯通布局（简约）时页面标题已显示在顶部标题栏，这里不显示。
 */
import { makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { useSidebarLayout } from "../theme/context";

/** 页面的边距：距页面顶部 18px，左右各 20px */
export const PAGE_PAD = { top: 18, x: 20 } as const;
/**
 * 滚动区右侧的内边距：滚动条占 10px（global.css），加起来仍是 20px，内容的右端与页头对齐。
 * 用到它的滚动区要写 scrollbarGutter: "stable"，内容少、没有滚动条时也留着那 10px。
 */
export const SCROLL_PAD_RIGHT = PAGE_PAD.x - 10;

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
