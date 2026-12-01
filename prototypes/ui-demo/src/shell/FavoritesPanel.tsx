/**
 * 导航栏"收藏"弹出面板（延续 2.x 的收藏夹 Flyout，并增强）：
 * - 直接列出账号自己的稍后再看、历史记录、创建的每个收藏夹（带数量）、订阅的合集；
 * - 点一项立即在新标签中解析（两次点击）；勾选多项可以放进同一个批量标签一起解析；
 * - 可以搜索；未登录时直接给出扫码登录。
 *
 * 不把这些拆成导航栏里的多个入口：它们是"解析来源"而不是页面，拆开会让导航栏混入多个动作，
 * 且每个入口还要再选具体收藏夹（02-ui-design D15）。
 *
 * demo 数据是虚构的；P5 由 core 的账号相关用例提供列表（只读取登录账号自己的数据，ADR-000 R6）。
 */
import { useMemo, useState } from "react";
import { Button, Checkbox, Input, Text, Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import {
  ArrowClockwise16Regular,
  Clock20Regular,
  History20Regular,
  LockClosed12Regular,
  Search16Regular,
  Star20Regular,
  Stack20Regular,
} from "@fluentui/react-icons";
import { MY_COLLECTIONS, type MyCollection } from "../mock/parse";
import { useParse, useUi } from "../store";

const useStyles = makeStyles({
  root: { width: "340px", display: "grid", gap: "8px" },
  head: { display: "flex", alignItems: "center", gap: "8px" },
  list: { maxHeight: "min(420px, calc(100vh - 220px))", overflowY: "auto", display: "grid", gap: "1px", margin: "0 -6px", padding: "0 6px" },
  section: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontWeight: tokens.fontWeightSemibold, padding: "8px 6px 4px" },
  row: {
    display: "grid",
    gridTemplateColumns: "20px 20px minmax(0,1fr) auto",
    alignItems: "center",
    gap: "8px",
    padding: "6px",
    borderRadius: "var(--b23-r-m)",
    cursor: "pointer",
    border: "none",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    textAlign: "left",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
    ":hover .b23-favcheck": { opacity: 1 },
  },
  rowOn: { background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  check: { opacity: 0, transitionProperty: "opacity", transitionDuration: tokens.durationFast, display: "grid", placeItems: "center" },
  checkShow: { opacity: 1 },
  count: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums" },
  foot: { display: "flex", alignItems: "center", gap: "8px", paddingTop: "8px", borderTop: "1px solid var(--b23-stroke)" },
});

const ICON: Record<MyCollection["kind"], React.ReactElement> = {
  稍后再看: <Clock20Regular />,
  历史记录: <History20Regular />,
  收藏夹: <Star20Regular />,
  订阅合集: <Stack20Regular />,
};

export function FavoritesPanel({ onDone }: { onDone: () => void }) {
  const s = useStyles();
  const loggedIn = useUi((x) => x.loggedIn);
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const setPage = useUi((x) => x.setPage);
  const openCollections = useParse((x) => x.openCollections);
  const [q, setQ] = useState("");
  const [checked, setChecked] = useState<Set<string>>(new Set());

  const shown = useMemo(() => MY_COLLECTIONS.filter((c) => !q || c.title.includes(q)), [q]);
  const open = (list: MyCollection[]) => {
    openCollections(list);
    setPage("parse");
    setChecked(new Set());
    onDone();
  };
  const toggle = (id: string) =>
    setChecked((x) => {
      const n = new Set(x);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });

  if (!loggedIn)
    return (
      <div className={s.root} style={{ padding: "8px 4px", textAlign: "center", justifyItems: "center" }}>
        <Star20Regular style={{ width: 32, height: 32, color: "var(--b23-brand)" }} />
        <Text weight="semibold">登录后查看你的收藏</Text>
        <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
          可以直接打开稍后再看、历史记录、收藏夹和订阅的合集
        </Text>
        <Button
          appearance="primary"
          onClick={() => {
            onDone();
            setLoginOpen(true);
          }}
        >
          扫码登录
        </Button>
      </div>
    );

  const sections: { title: string; kinds: MyCollection["kind"][] }[] = [
    { title: "快捷", kinds: ["稍后再看", "历史记录"] },
    { title: "我创建的收藏夹", kinds: ["收藏夹"] },
    { title: "订阅的合集", kinds: ["订阅合集"] },
  ];
  const any = checked.size > 0;

  return (
    <div className={s.root}>
      <div className={s.head}>
        <Text weight="semibold" style={{ flex: 1 }}>
          我的收藏
        </Text>
        <Tooltip content="刷新列表" relationship="label">
          <Button size="small" appearance="subtle" icon={<ArrowClockwise16Regular />} />
        </Tooltip>
      </div>
      <Input size="small" value={q} onChange={(_, d) => setQ(d.value)} contentBefore={<Search16Regular />} placeholder="搜索收藏夹" />
      <div className={s.list}>
        {sections.map((sec) => {
          const items = shown.filter((c) => sec.kinds.includes(c.kind));
          if (!items.length) return null;
          return (
            <div key={sec.title} style={{ display: "contents" }}>
              <div className={s.section}>{sec.title}</div>
              {items.map((c) => {
                const on = checked.has(c.id);
                return (
                  <button key={c.id} className={mergeClasses(s.row, on && s.rowOn)} onClick={() => (any ? toggle(c.id) : open([c]))} title={any ? "勾选 / 取消勾选" : "在新标签中解析"}>
                    <span
                      className={mergeClasses("b23-favcheck", s.check, (any || on) && s.checkShow)}
                      onClick={(e) => {
                        e.stopPropagation();
                        toggle(c.id);
                      }}
                    >
                      <Checkbox checked={on} size="medium" tabIndex={-1} aria-label={`勾选 ${c.title}`} />
                    </span>
                    <span style={{ display: "grid", color: tokens.colorNeutralForeground2 }}>{ICON[c.kind]}</span>
                    <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {c.title}
                      {c.private && <LockClosed12Regular style={{ marginLeft: 4, verticalAlign: "-1px", color: tokens.colorNeutralForeground3 }} />}
                    </span>
                    <span className={s.count}>{c.count}</span>
                  </button>
                );
              })}
            </div>
          );
        })}
        {!shown.length && (
          <Text size={200} style={{ color: tokens.colorNeutralForeground3, padding: 8 }}>
            没有匹配的收藏夹
          </Text>
        )}
      </div>
      <div className={s.foot}>
        {any ? (
          <>
            <Text size={200} style={{ flex: 1 }}>
              已选 {checked.size} 项
            </Text>
            <Button size="small" appearance="subtle" onClick={() => setChecked(new Set())}>
              清除
            </Button>
            <Button size="small" appearance="primary" onClick={() => open(MY_COLLECTIONS.filter((c) => checked.has(c.id)))}>
              在一个标签中解析
            </Button>
          </>
        ) : (
          <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
            点一项在新标签中解析；勾选多项可以一起解析
          </Text>
        )}
      </div>
    </div>
  );
}
