/**
 * 解析页起始页（新标签页）的下半部分：我的收藏 + 最近解析（02-ui-design D18）。
 *
 * 收藏是"解析的来源"，所以放在开始解析的地方，不在导航栏里单独做入口：
 * - 点"+"新建标签页、关掉最后一个标签页、首次进入解析页时显示；
 * - 点一张卡片，就在这个新标签页里解析；悬停或键盘聚焦时出现勾选框，勾选多项后可以放进同一个批量标签页一起解析；
 * - 未登录时给出扫码登录；其他页面里可以用全局搜索（Ctrl+K）直接搜收藏夹名字打开。
 *
 * demo 数据是虚构的；P5 由 core 的账号相关用例提供列表（只读取登录账号自己的数据，ADR-000 R6），
 * "最近解析"来自本机的解析历史，没有记录时整块不显示。
 */
import { useState } from "react";
import { Button, Checkbox, Text, Tooltip, makeStyles, mergeClasses, tokens, useRestoreFocusTarget } from "@fluentui/react-components";
import {
  ArrowClockwise16Regular,
  Clock20Regular,
  History20Regular,
  LockClosed12Regular,
  Star20Regular,
  Stack20Regular,
  Person20Regular,
} from "@fluentui/react-icons";
import { MY_COLLECTIONS, type MyCollection } from "../../mock/parse";
import { fmtWhen } from "../../mock/rand";
import { useLoggedIn, useParse, useUi } from "../../store";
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

const ICON: Record<MyCollection["kind"], React.ReactElement> = {
  稍后再看: <Clock20Regular />,
  历史记录: <History20Regular />,
  收藏夹: <Star20Regular />,
  订阅合集: <Stack20Regular />,
};

export function StartSections() {
  const s = useStyles();
  const loggedIn = useLoggedIn();
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const returnFocus = useRestoreFocusTarget();
  const openCollections = useParse((x) => x.openCollections);
  const openUrl = useParse((x) => x.openUrl);
  const recent = useParse((x) => x.recent);
  const clearRecent = useParse((x) => x.clearRecent);
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const any = checked.size > 0;

  const toggle = (id: string) =>
    setChecked((x) => {
      const n = new Set(x);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const open = (list: MyCollection[]) => {
    openCollections(list);
    setChecked(new Set());
  };

  const groups: { title?: string; kinds: MyCollection["kind"][] }[] = [
    { kinds: ["稍后再看", "历史记录"] },
    { title: "我创建的收藏夹", kinds: ["收藏夹"] },
    { title: "订阅的合集", kinds: ["订阅合集"] },
  ];

  return (
    <div className={s.root}>
      <section className={s.section} aria-label="我的收藏">
        <div className={s.head}>
          <span className={s.headTitle}>我的收藏</span>
          {loggedIn && (
            <>
              {any && <span className={s.muted}>已选 {checked.size} 项</span>}
              <span style={{ flex: 1 }} />
              {any ? (
                <>
                  <Button size="small" appearance="subtle" onClick={() => setChecked(new Set())}>
                    取消选择
                  </Button>
                  <Button size="small" appearance="primary" onClick={() => open(MY_COLLECTIONS.filter((c) => checked.has(c.id)))}>
                    {checked.size > 1 ? "一起解析" : "解析"}
                  </Button>
                </>
              ) : (
                <Tooltip content="刷新列表" relationship="label">
                  <Button size="small" appearance="subtle" icon={<ArrowClockwise16Regular />} />
                </Tooltip>
              )}
            </>
          )}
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
              <span className={s.muted}>稍后再看、历史记录、收藏夹和订阅的合集</span>
            </div>
            <Button appearance="primary" onClick={() => setLoginOpen(true)} {...returnFocus}>
              扫码登录
            </Button>
          </div>
        ) : (
          groups.map((g) => (
            <div key={g.kinds[0]} style={{ display: "grid", gap: 8 }}>
              {g.title && <span className={s.muted}>{g.title}</span>}
              <div className={s.grid}>
                {MY_COLLECTIONS.filter((c) => g.kinds.includes(c.kind)).map((c) => {
                  const on = checked.has(c.id);
                  return (
                    <div key={c.id} className={mergeClasses(s.tile, on && s.tileOn)}>
                      {/* 已经勾选了其他卡片时，点卡片也是勾选 */}
                      <button className={s.tileBtn} onClick={() => (any ? toggle(c.id) : open([c]))} aria-pressed={any ? on : undefined} title={c.title}>
                        <span className={s.icon}>{ICON[c.kind]}</span>
                        <span style={{ display: "grid", gap: 2, minWidth: 0 }}>
                          <span className={s.title}>
                            {c.title}
                            {c.private && (
                              <span className={s.lock} role="img" aria-label="仅自己可见" title="仅自己可见">
                                <LockClosed12Regular />
                              </span>
                            )}
                          </span>
                          <span className={s.muted}>{c.count} 个视频</span>
                        </span>
                      </button>
                      <Checkbox
                        className={mergeClasses("b23-startcheck", s.check, any && s.checkShow)}
                        checked={on}
                        onChange={() => toggle(c.id)}
                        aria-label={`勾选 ${c.title}`}
                      />
                    </div>
                  );
                })}
              </div>
            </div>
          ))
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
              <button key={`${i}-${r.url}`} className={s.recentRow} onClick={() => openUrl(r.url, { title: r.title, kind: r.kind })} title={r.title}>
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
