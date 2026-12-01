/**
 * 配置项的统一样式（设置页、下载选项对话框等所有"选项列表"共用）：
 *
 * - OptionGroup：一张卡片，可带分组标题；卡片内的配置项之间用横线分隔；
 * - OptionRow：左边标题、标题下方描述、右边控件；
 *   - stacked：控件放到标题下方整行（例如主题风格选择器、路径预览）；
 *   - children：子选项（也是 OptionRow），向内缩进一格，一个子选项一行，同样用横线分隔；
 *     subOpen=false 时收起（例如总开关关闭时）。
 */
import { Children } from "react";
import { Text, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { AnimatePresence, motion } from "motion/react";
import { enter, exit } from "../theme/motion";

const INDENT = 28;

const useStyles = makeStyles({
  group: { display: "grid", gap: "8px" },
  groupTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold },
  card: { borderRadius: "var(--b23-r-l)", background: "var(--b23-card)", border: "1px solid var(--b23-stroke)", overflow: "hidden" },
  // 卡片内相邻的配置项之间画横线
  item: { borderTop: "1px solid var(--b23-stroke)", ":first-child": { borderTop: "none" } },
  row: {
    display: "grid",
    gridTemplateColumns: "minmax(0,1fr) auto",
    alignItems: "center",
    gap: "10px 16px",
    padding: "14px 16px",
  },
  rowStacked: { gridTemplateColumns: "minmax(0,1fr)" },
  label: { display: "grid", gap: "2px", minWidth: 0 },
  desc: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  control: { display: "flex", alignItems: "center", gap: "8px", justifyContent: "flex-end", minWidth: 0 },
  controlStacked: { justifyContent: "flex-start" },
  below: { padding: "0 16px 14px", display: "grid", gap: "6px" },
  // 子选项：整体缩进一格，彼此之间、与父项之间都用横线分隔
  subs: { marginLeft: `${INDENT}px`, borderTop: "1px solid var(--b23-stroke)" },
  sub: { borderTop: "1px solid var(--b23-stroke)", ":first-child": { borderTop: "none" } },
});

export function OptionGroup({ title, id, className, children }: { title?: string; id?: string; className?: string; children: React.ReactNode }) {
  const s = useStyles();
  return (
    <section id={id} className={mergeClasses(s.group, className)}>
      {title && <Text className={s.groupTitle}>{title}</Text>}
      <div className={s.card}>
        {Children.toArray(children)
          .filter(Boolean)
          .map((c, i) => (
            <div key={i} className={s.item}>
              {c}
            </div>
          ))}
      </div>
    </section>
  );
}

interface RowProps {
  label: React.ReactNode;
  desc?: React.ReactNode;
  /** 右侧控件（stacked 时放在标题下方） */
  control?: React.ReactNode;
  stacked?: boolean;
  /** 放在本行下方、整行宽度的附加内容（例如预览），不缩进 */
  below?: React.ReactNode;
  /** 子选项（OptionRow） */
  children?: React.ReactNode;
  /** 子选项是否展开；默认展开 */
  subOpen?: boolean;
  /** 全局搜索定位用的锚点 */
  anchor?: string;
  className?: string;
}

export function OptionRow({ label, desc, control, stacked, below, children, subOpen = true, anchor, className }: RowProps) {
  const s = useStyles();
  const subs = Children.toArray(children).filter(Boolean);
  return (
    <div data-setting={anchor} className={className}>
      <div className={mergeClasses(s.row, stacked && s.rowStacked)}>
        <div className={s.label}>
          <Text>{label}</Text>
          {desc && <span className={s.desc}>{desc}</span>}
        </div>
        {control && <div className={mergeClasses(s.control, stacked && s.controlStacked)}>{control}</div>}
      </div>
      {below && <div className={s.below}>{below}</div>}
      <AnimatePresence initial={false}>
        {subs.length > 0 && subOpen && (
          <motion.div
            className={s.subs}
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto", transition: enter }}
            exit={{ opacity: 0, height: 0, transition: exit }}
            style={{ overflow: "hidden" }}
          >
            {subs.map((c, i) => (
              <div key={i} className={s.sub}>
                {c}
              </div>
            ))}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/**
 * 配置项里的下拉框：弹出的列表按内容定宽（尽量不折行），右对齐到下拉框，而不是跟下拉框一样宽。
 * 用法：<Dropdown {...fitListbox} …>
 */
export const fitListbox = {
  positioning: { position: "below" as const, align: "end" as const, matchTargetSize: undefined },
  listbox: { style: { width: "max-content", minWidth: "160px", maxWidth: "min(560px, calc(100vw - 32px))", whiteSpace: "nowrap" as const } },
};
