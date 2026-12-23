/**
 * 视图切换：只有图标的分段按钮（解析结果的"卡片 / 列表"、媒体库的"海报墙 / 列表"共用），名称放在悬停提示里。
 * 下划线页签表示"看哪一类内容"，这个控件表示"同一批内容怎么显示"，两者不要混用。
 */
import { Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { tr } from "../i18n";

const useStyles = makeStyles({
  seg: {
    display: "inline-flex",
    flexShrink: 0,
    padding: "2px",
    gap: "2px",
    borderRadius: "var(--b23-r-m)",
    border: "1px solid var(--b23-stroke)",
    background: "var(--b23-inset)",
  },
  btn: {
    width: "30px",
    height: "24px",
    padding: 0,
    display: "grid",
    placeItems: "center",
    border: "none",
    borderRadius: "calc(var(--b23-r-m) - 2px)",
    background: "transparent",
    color: tokens.colorNeutralForeground3,
    cursor: "pointer",
    ":hover": { color: tokens.colorNeutralForeground1, background: tokens.colorSubtleBackgroundHover },
    ":focus-visible": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "1px" },
  },
  on: {
    background: "var(--b23-card)",
    color: "var(--b23-brand-fg)",
    boxShadow: tokens.shadow2,
    ":hover": { background: "var(--b23-card)", color: "var(--b23-brand-fg)" },
  },
});

interface Props<V extends string> {
  value: V;
  onChange: (v: V) => void;
  options: { value: V; label: string; icon: React.ReactElement }[];
}

export function ViewSwitch<V extends string>({ value, onChange, options }: Props<V>) {
  const s = useStyles();
  return (
    <div
      className={s.seg}
      role="radiogroup"
      aria-label={tr`视图`}
      onKeyDown={(e) => {
        // 与单选组的习惯一致：左右方向键切换，焦点跟到新的一项
        const d = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
        if (!d) return;
        e.preventDefault();
        const i = (options.findIndex((o) => o.value === value) + d + options.length) % options.length;
        onChange(options[i].value);
        // 按角色找：悬停提示显示时，按钮之间会多出一个占位元素
        e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')[i]?.focus();
      }}
    >
      {options.map((o) => (
        <Tooltip key={o.value} content={o.label} relationship="label">
          <button
            type="button"
            className={mergeClasses(s.btn, value === o.value && s.on)}
            role="radio"
            aria-checked={value === o.value}
            tabIndex={value === o.value ? 0 : -1}
            onClick={() => onChange(o.value)}
          >
            {o.icon}
          </button>
        </Tooltip>
      ))}
    </div>
  );
}
