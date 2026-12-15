/**
 * 解析页起始页（新标签页）的下半部分：我的收藏 + 最近解析（02-ui-design D18）。
 *
 * 收藏是"解析的来源"，所以放在开始解析的地方，不在导航栏里单独做入口：
 * - 点"+"新建标签页、关掉最后一个标签页、首次进入解析页时显示；
 * - 点一张卡片，就在这个新标签页里解析；悬停或键盘聚焦时出现勾选框，勾选多项后可以放进同一个批量标签页一起解析；
 * - 未登录时给出扫码登录；其他页面里可以用全局搜索（Ctrl+K）直接搜收藏夹名字打开。
 *
 * 稍后再看、历史记录用 core 的程序内部伪链接（`bili23://watch_later`、`bili23://history`）解析；
 * 收藏夹与订阅合集的列表要由 core 的账号用例提供（只读取登录账号自己的数据，ADR-000 R6），core 还没有这个用例
 * （P5-08，见 docs/phases/P5-backend-gaps.md），这里先说明，可以把收藏夹链接粘贴到上面解析。
 * "最近解析"是本机界面偏好里记下的输入历史，没有记录时整块不显示。
 */
import { Button, Text, makeStyles, mergeClasses, tokens, useRestoreFocusTarget } from "@fluentui/react-components";
import { Clock20Regular, History20Regular, Star20Regular, Person20Regular } from "@fluentui/react-icons";
import { fmtWhen } from "../../util/format";
import { useLoggedIn, useParse, useUi } from "../../store";
import { useNotify } from "../../components/notify";
import { kindIcon } from "./kindIcon";

const useStyles = makeStyles({
  root: { width: "min(920px, 100%)", display: "grid", gap: "28px" },
  section: { display: "grid", gap: "10px" },
  head: { display: "flex", alignItems: "center", gap: "8px", minHeight: "28px" },
  headTitle: { fontSize: tokens.fontSizeBase400, fontWeight: tokens.fontWeightSemibold },
  muted: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  grid: { display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(190px, 1fr))", gap: "10px" },
  tile: {
    position: "relative",
    display: "grid",
    // 右侧留出勾选框的位置，长标题不会被盖住
    padding: "10px 36px 10px 12px",
    borderRadius: "var(--b23-r-l)",
    border: "1px solid var(--b23-stroke)",
    background: "var(--b23-card)",
    boxShadow: "var(--b23-shadow)",
    transitionProperty: "background, border-color, transform",
    transitionDuration: tokens.durationFast,
    ":hover": { background: "var(--b23-card-hover)", transform: "translateY(-1px)" },
    ":hover .b23-startcheck": { opacity: 1 },
    ":focus-within .b23-startcheck": { opacity: 1 },
  },
  // 卡片里的按钮：点击区域用 ::after 铺满整张卡片，勾选框与它并列、叠在上面
  tileBtn: {
    display: "grid",
    gridTemplateColumns: "36px minmax(0,1fr)",
    alignItems: "center",
    gap: "10px",
    minWidth: 0,
    padding: 0,
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    textAlign: "left",
    cursor: "pointer",
    "::after": { content: '""', position: "absolute", inset: 0, borderRadius: "var(--b23-r-l)" },
    ":focus-visible": { outline: "none" },
    ":focus-visible::after": { outline: `2px solid ${tokens.colorStrokeFocus2}`, outlineOffset: "1px" },
  },
  tileOn: { border: "1px solid var(--b23-brand)", background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  icon: { width: "36px", height: "36px", borderRadius: "var(--b23-r-m)", display: "grid", placeItems: "center", background: "var(--b23-brand-softer)", color: "var(--b23-brand-fg)" },
  title: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  // 叠在按钮的点击层上面，才看得到自己的悬停提示
  lock: { position: "relative", zIndex: 1, marginLeft: "4px", verticalAlign: "-1px", color: tokens.colorNeutralForeground3 },
  check: { position: "absolute", top: "4px", right: "4px", zIndex: 1, opacity: 0, transitionProperty: "opacity", transitionDuration: tokens.durationFast },
  checkShow: { opacity: 1 },
  recent: { display: "grid", gap: "2px" },
  recentRow: {
    display: "grid",
    gridTemplateColumns: "20px minmax(0,1fr) auto auto",
    alignItems: "center",
    gap: "10px",
    padding: "8px 10px",
    borderRadius: "var(--b23-r-m)",
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    textAlign: "left",
    cursor: "pointer",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  recentIcon: { display: "grid", placeItems: "center", color: tokens.colorNeutralForeground3 },
  login: { display: "flex", alignItems: "center", gap: "12px", padding: "14px 16px", borderRadius: "var(--b23-r-l)", border: "1px dashed var(--b23-stroke)" },
});

/** 账号里固定有的两个列表（core 的伪链接） */
export const ACCOUNT_LISTS = [
  { id: "watch_later", title: "稍后再看", url: "bili23://watch_later", icon: <Clock20Regular /> },
  { id: "history", title: "历史记录", url: "bili23://history", icon: <History20Regular /> },
] as const;

export function StartSections() {
  const s = useStyles();
  const loggedIn = useLoggedIn();
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const returnFocus = useRestoreFocusTarget();
  const openUrl = useParse((x) => x.openUrl);
  const recent = useUi((x) => x.recentParses);
  const clearRecent = useUi((x) => x.clearRecentParses);
  const notify = useNotify();
  const open = (url: string) => void openUrl(url).catch((e: unknown) => notify.error(e, "无法开始解析"));

  return (
    <div className={s.root}>
      <section className={s.section} aria-label="我的收藏">
        <div className={s.head}>
          <span className={s.headTitle}>我的收藏</span>
        </div>
        {!loggedIn ? (
          <div className={s.login}>
            <span className={s.icon}>
              <Person20Regular />
            </span>
            <div style={{ flex: 1 }}>
              <Text weight="semibold" block>
                登录后在这里打开你的收藏
              </Text>
              <span className={s.muted}>稍后再看、历史记录</span>
            </div>
            <Button appearance="primary" onClick={() => setLoginOpen(true)} {...returnFocus}>
              扫码登录
            </Button>
          </div>
        ) : (
          <>
            <div className={s.grid}>
              {ACCOUNT_LISTS.map((c) => (
                <div key={c.id} className={s.tile}>
                  <button className={s.tileBtn} onClick={() => open(c.url)} title={c.title}>
                    <span className={s.icon}>{c.icon}</span>
                    <span className={s.title}>{c.title}</span>
                  </button>
                </div>
              ))}
            </div>
            <div className={mergeClasses(s.login)} style={{ boxShadow: "none" }}>
              <span className={s.icon}>
                <Star20Regular />
              </span>
              <div style={{ flex: 1 }}>
                <Text weight="semibold" block>
                  收藏夹与订阅的合集暂时不能在这里列出
                </Text>
                <span className={s.muted}>可以把收藏夹或合集的链接粘贴到上面解析</span>
              </div>
            </div>
          </>
        )}
      </section>

      {recent.length > 0 && (
        <section className={s.section} aria-label="最近解析">
          <div className={s.head}>
            <span className={s.headTitle}>最近解析</span>
            <span style={{ flex: 1 }} />
            <Button size="small" appearance="subtle" onClick={clearRecent}>
              清除记录
            </Button>
          </div>
          <div className={s.recent}>
            {recent.map((r, i) => (
              <button key={`${i}-${r.url}`} className={s.recentRow} onClick={() => open(r.url)} title={r.title}>
                <span className={s.recentIcon}>{kindIcon(r.kind)}</span>
                <span className={s.title}>{r.title}</span>
                <span className={s.muted}>{r.kind}</span>
                <span className={s.muted} style={{ minWidth: 72, textAlign: "right", fontVariantNumeric: "tabular-nums" }}>
                  {fmtWhen(r.time)}
                </span>
              </button>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
