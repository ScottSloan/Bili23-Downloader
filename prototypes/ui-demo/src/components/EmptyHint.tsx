/**
 * 列表里没有内容时的提示（解析结果、媒体库、下载共用）：图标 + 一句话说明现状 + 可选的下一步。
 * 下一步要对题：是搜索或筛选造成的，就给"清除筛选"；确实还没有内容，才引导去别处添加。
 */
import { Text, makeStyles, tokens } from "@fluentui/react-components";

const useStyles = makeStyles({
  root: {
    height: "100%",
    display: "grid",
    justifyItems: "center",
    alignContent: "center",
    gap: "10px",
    padding: "24px",
    color: tokens.colorNeutralForeground3,
    textAlign: "center",
  },
  icon: { display: "grid", "& svg": { width: "40px", height: "40px" } },
  text: { overflowWrap: "anywhere" },
});

export function EmptyHint({ icon, text, action }: { icon?: React.ReactElement; text: React.ReactNode; action?: React.ReactNode }) {
  const s = useStyles();
  return (
    <div className={s.root} role="status">
      {icon && <span className={s.icon}>{icon}</span>}
      <Text className={s.text}>{text}</Text>
      {action}
    </div>
  );
}
