/**
 * 媒体库（主推功能）：海报墙 / 列表两种视图，文件状态（存在 / 缺失 / 无法访问）、变体、根目录离线提示与重新指定位置
 * （草案 03；L2 的海报墙与元数据刷新在 P6，demo 先把样子定下来）。
 */
import { useEffect, useMemo, useState } from "react";
import {
  Badge,
  Button,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  Input,
  MessageBar,
  MessageBarActions,
  MessageBarBody,
  MessageBarTitle,
  Menu,
  MenuItemRadio,
  MenuList,
  MenuPopover,
  MenuTrigger,
  OverlayDrawer,
  Tab,
  TabList,
  Text,
  Tooltip,
  makeStyles,
  tokens,
} from "@fluentui/react-components";
import {
  Add20Regular,
  ArrowSync20Regular,
  Dismiss24Regular,
  Filter20Regular,
  FolderOpen20Regular,
  Grid20Regular,
  List20Regular,
  Search20Regular,
  ArrowRouting20Regular,
} from "@fluentui/react-icons";
import { motion } from "motion/react";
import { FILE_STATE_LABEL, ROOTS, makeLibrary, workState, type FileState, type LibraryWork } from "../../mock/library";
import { fmtBytes } from "../../mock/rand";
import { Cover } from "../../components/Cover";
import { enter } from "../../theme/motion";
import { PAGE_PAD, PageTitle } from "../../components/PageTitle";
import { useUi } from "../../store";

const useStyles = makeStyles({
  // "检查文件"进行中：图标匀速旋转
  spin: {
    animationName: { from: { transform: "rotate(0deg)" }, to: { transform: "rotate(360deg)" } },
    animationDuration: "0.8s",
    animationTimingFunction: "linear",
    animationIterationCount: "infinite",
  },
  root: { display: "flex", flexDirection: "column", height: "100%" },
  head: { padding: `${PAGE_PAD.top}px 20px 8px ${PAGE_PAD.left}px`, display: "flex", alignItems: "baseline", gap: "12px" },
  bar: { display: "flex", alignItems: "center", gap: "8px", padding: "4px 16px 10px", flexWrap: "wrap" },
  scroll: { flex: 1, overflow: "auto", padding: "4px 20px 24px" },
  grid: { display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(150px, 1fr))", gap: "18px 16px" },
  poster: { cursor: "pointer", display: "grid", gap: "6px", background: "transparent", border: "none", padding: 0, textAlign: "left", color: "inherit", fontFamily: "inherit" },
  posterImg: { aspectRatio: "3 / 4", borderRadius: "var(--b23-r-l)", overflow: "hidden", boxShadow: "var(--b23-shadow)", position: "relative" },
  posterTitle: { fontSize: tokens.fontSizeBase300, fontWeight: tokens.fontWeightSemibold, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  muted: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  stateDot: { position: "absolute", top: "8px", right: "8px" },
  table: { width: "100%", borderCollapse: "separate", borderSpacing: "0 4px", fontSize: tokens.fontSizeBase300 },
  tr: { background: "var(--b23-card)", cursor: "pointer", ":hover": { background: "var(--b23-card-hover)" } },
  td: { padding: "8px 10px", ":first-child": { borderRadius: "var(--b23-r-m) 0 0 var(--b23-r-m)" }, ":last-child": { borderRadius: "0 var(--b23-r-m) var(--b23-r-m) 0" } },
  entry: { display: "grid", gap: "4px", padding: "10px 0", borderBottom: "1px solid var(--b23-stroke)" },
  variant: { display: "flex", alignItems: "center", gap: "8px", fontSize: tokens.fontSizeBase200 },
});

const STATE_COLOR: Record<FileState, "success" | "warning" | "informative" | "subtle"> = {
  present: "success",
  missing: "warning",
  unreachable: "informative",
  unknown: "subtle",
};

function StateBadge({ state }: { state: FileState }) {
  return (
    <Badge appearance={state === "present" ? "tint" : "filled"} color={STATE_COLOR[state]} size="small" shape="rounded">
      {FILE_STATE_LABEL[state]}
    </Badge>
  );
}

export function LibraryPage() {
  const s = useStyles();
  const works = useMemo(makeLibrary, []);
  const [view, setView] = useState<"wall" | "list">("wall");
  const [filter, setFilter] = useState<"all" | FileState>("all");
  const [q, setQ] = useState("");
  const [open, setOpen] = useState<LibraryWork | null>(null);
  const [checking, setChecking] = useState(false);
  const searchFocus = useUi((x) => x.searchFocus);
  const setSearchFocus = useUi((x) => x.setSearchFocus);
  // 全局搜索选中某个作品：直接打开它的详情
  useEffect(() => {
    if (searchFocus?.kind !== "library") return;
    const w = works.find((x) => x.id === searchFocus.id);
    setSearchFocus(null);
    if (w) setOpen(w);
  }, [searchFocus, setSearchFocus, works]);
  const offline = works.filter((w) => w.root === ROOTS[1].path).length;
  const shown = works.filter((w) => (filter === "all" || workState(w) === filter) && (!q || w.title.includes(q)));
  const totalSize = works.reduce((n, w) => n + w.entries.reduce((m, e) => m + e.variants.reduce((k, v) => k + v.size, 0), 0), 0);
  const missing = works.filter((w) => workState(w) === "missing").length;

  return (
    <div className={s.root}>
      <div className={s.head}>
        <PageTitle>媒体库</PageTitle>
        <span className={s.muted}>
          {works.length} 个作品 · {works.reduce((n, w) => n + w.entries.length, 0)} 个条目 · {fmtBytes(totalSize)}
        </span>
      </div>
      {offline > 0 && (
        <div style={{ padding: "0 16px 8px" }}>
          <MessageBar intent="warning">
            <MessageBarBody>
              <MessageBarTitle>{ROOTS[1].path}</MessageBarTitle>
              未找到，请检查路径是否存在或重新指定位置。
            </MessageBarBody>
            <MessageBarActions>
              <Button size="small" icon={<ArrowRouting20Regular />}>
                重新指定位置
              </Button>
            </MessageBarActions>
          </MessageBar>
        </div>
      )}
      <div className={s.bar}>
        <TabList size="small" selectedValue={view} onTabSelect={(_, d) => setView(d.value as "wall" | "list")}>
          <Tab value="wall" icon={<Grid20Regular />}>
            海报墙
          </Tab>
          <Tab value="list" icon={<List20Regular />}>
            列表
          </Tab>
        </TabList>
        <div style={{ flex: 1 }} />
        <Input size="small" value={q} onChange={(_, d) => setQ(d.value)} contentBefore={<Search20Regular />} placeholder="搜索作品" style={{ width: 200 }} />
        {/* 按文件状态筛选：收进一个按钮，选了条件时按钮上显示当前条件 */}
        <Menu
          checkedValues={{ state: [filter] }}
          onCheckedValueChange={(_, d) => setFilter((d.checkedItems[0] ?? "all") as typeof filter)}
          positioning={{ align: "end" }}
        >
          <MenuTrigger disableButtonEnhancement>
            {/* 只有图标；正在筛选时按钮变为强调色，悬停提示写明当前条件 */}
            <Tooltip content={filter === "all" ? "筛选" : `筛选：${filter === "missing" ? "缺失" : "无法访问"}`} relationship="label">
              <Button size="small" appearance={filter === "all" ? "secondary" : "primary"} icon={<Filter20Regular />} />
            </Tooltip>
          </MenuTrigger>
          <MenuPopover>
            <MenuList>
              <MenuItemRadio name="state" value="all" secondaryContent={works.length}>
                全部
              </MenuItemRadio>
              <MenuItemRadio name="state" value="missing" secondaryContent={missing}>
                缺失
              </MenuItemRadio>
              <MenuItemRadio name="state" value="unreachable" secondaryContent={offline}>
                无法访问
              </MenuItemRadio>
            </MenuList>
          </MenuPopover>
        </Menu>
        <Tooltip content={checking ? "正在检查文件…" : "检查文件"} relationship="label">
          <Button
            size="small"
            icon={<ArrowSync20Regular className={checking ? s.spin : undefined} />}
            aria-busy={checking}
            onClick={() => {
              // demo：模拟一次检查，图标旋转约 1.6 秒；P5 中旋转到 core 的文件检查结束
              if (checking) return;
              setChecking(true);
              setTimeout(() => setChecking(false), 1600);
            }}
          />
        </Tooltip>
        <Button size="small" appearance="primary" icon={<Add20Regular />}>
          添加文件夹
        </Button>
      </div>
      <div className={s.scroll}>
        {view === "wall" ? (
          <div className={s.grid}>
            {shown.map((w, i) => {
              const st = workState(w);
              return (
                <motion.button
                  key={w.id}
                  className={s.poster}
                  onClick={() => setOpen(w)}
                  initial={{ opacity: 0, y: 10 }}
                  animate={{ opacity: 1, y: 0, transition: { ...enter, delay: Math.min(i, 16) * 0.02 } }}
                  whileHover={{ y: -4 }}
                >
                  <div className={s.posterImg}>
                    <Cover seed={w.coverSeed} ratio="poster" dim={st === "unreachable"} />
                    {st !== "present" && (
                      <span className={s.stateDot}>
                        <StateBadge state={st} />
                      </span>
                    )}
                  </div>
                  <div className={s.posterTitle}>{w.title}</div>
                  <div className={s.muted}>
                    {w.kind} · {w.entries.length} 项 · {w.year}
                  </div>
                </motion.button>
              );
            })}
          </div>
        ) : (
          <table className={s.table}>
            <thead>
              <tr className={s.muted} style={{ textAlign: "left" }}>
                <th className={s.td}>作品</th>
                <th className={s.td}>类型</th>
                <th className={s.td}>条目</th>
                <th className={s.td}>状态</th>
                <th className={s.td}>位置</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((w) => (
                <tr key={w.id} className={s.tr} onClick={() => setOpen(w)}>
                  <td className={s.td}>
                    <span style={{ display: "flex", gap: 10, alignItems: "center" }}>
                      <span style={{ width: 30, height: 40, borderRadius: 4, overflow: "hidden", flexShrink: 0 }}>
                        <Cover seed={w.coverSeed} ratio="poster" />
                      </span>
                      <Text weight="semibold">{w.title}</Text>
                    </span>
                  </td>
                  <td className={s.td}>{w.kind}</td>
                  <td className={s.td}>{w.entries.length}</td>
                  <td className={s.td}>
                    <StateBadge state={workState(w)} />
                  </td>
                  <td className={s.td}>
                    <span className={s.muted}>{w.root}</span>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <OverlayDrawer open={!!open} onOpenChange={(_, d) => !d.open && setOpen(null)} position="end" size="medium">
        {open && (
          <>
            <DrawerHeader>
              <DrawerHeaderTitle action={<Button appearance="subtle" icon={<Dismiss24Regular />} onClick={() => setOpen(null)} aria-label="关闭" />}>
                {open.title}
              </DrawerHeaderTitle>
            </DrawerHeader>
            <DrawerBody>
              <div style={{ display: "flex", gap: 16, marginBottom: 16 }}>
                <div style={{ width: 120, borderRadius: 10, overflow: "hidden", flexShrink: 0, aspectRatio: "3 / 4" }}>
                  <Cover seed={open.coverSeed} ratio="poster" />
                </div>
                <div style={{ display: "grid", gap: 6, alignContent: "start" }}>
                  <Text>
                    {open.kind} · {open.up} · {open.year}
                  </Text>
                  <span className={s.muted}>{open.root}</span>
                  <StateBadge state={workState(open)} />
                  <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 6 }}>
                    <Button size="small" icon={<FolderOpen20Regular />}>
                      打开文件夹
                    </Button>
                    <Button size="small" icon={<ArrowSync20Regular />}>
                      检查文件
                    </Button>
                    <Button size="small" icon={<ArrowRouting20Regular />}>
                      重新指定位置
                    </Button>
                  </div>
                </div>
              </div>
              <Text weight="semibold">条目与文件</Text>
              {open.entries.map((e) => (
                <div key={e.id} className={s.entry}>
                  <Text>{e.title}</Text>
                  {e.variants.map((v) => (
                    <div key={v.label} className={s.variant}>
                      <Badge appearance="outline" size="small" shape="rounded">
                        {v.label}
                      </Badge>
                      <StateBadge state={v.state} />
                      <span className={s.muted}>{fmtBytes(v.size)}</span>
                      <span className={s.muted} style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", flex: 1 }}>
                        {v.path}
                      </span>
                      {v.state === "missing" && (
                        <Button size="small" appearance="subtle">
                          查找文件
                        </Button>
                      )}
                    </div>
                  ))}
                </div>
              ))}
            </DrawerBody>
          </>
        )}
      </OverlayDrawer>
    </div>
  );
}
