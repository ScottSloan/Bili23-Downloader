/**
 * 解析页起始页（新标签页）的下半部分：我的收藏 + 最近解析（02-ui-design D18）。
 *
 * 收藏是"解析的来源"，所以放在开始解析的地方，不在导航栏里单独做入口：
 * - 点"+"新建标签页、关掉最后一个标签页、首次进入解析页时显示；
 * - 点一张卡片，就在这个新标签页里解析；悬停或键盘聚焦时出现勾选框，勾选多项后可以放进同一个批量标签页一起解析；
 * - 未登录时给出扫码登录；其他页面里可以用全局搜索（Ctrl+K）直接搜收藏夹名字打开。
 *
 * 稍后再看、历史记录用 core 的程序内部伪链接（`bili23://watch_later`、`bili23://history`）解析；
 * 收藏夹与订阅的收藏夹、合集由 core 的 `account.folders` 列出（只读取登录账号自己的数据，ADR-000 R6），
 * 每一项带着可以直接解析的链接。追番、追剧见 `FollowSection`（`account.follows`）。
 * "最近解析"是本机界面偏好里记下的输入历史，没有记录时整块不显示。
 */
import { useEffect, useState, type ReactNode } from "react";
import { Button, Spinner, Text, useRestoreFocusTarget } from "@fluentui/react-components";
import { Clock20Regular, History20Regular, Star20Regular, Person20Regular, Folder20Regular, Stack20Regular, ArrowClockwise16Regular } from "@fluentui/react-icons";
import type { FolderKind } from "../../core/types.gen";
import { useAccount, useApp, useLoggedIn, useParse, useUi } from "../../store";
import { useNotify } from "../../components/notify";
import { FollowSection } from "./FollowSection";
import { HistoryDialog, HistoryRow } from "./HistoryDialog";
import { useStartStyles } from "./startStyles";
import { tr } from "../../i18n";

/** 起始页列出的解析记录条数，其余在"全部记录"里 */
const RECENT_SHOWN = 8;

/** 账号里固定有的两个列表（core 的伪链接） */
export const ACCOUNT_LISTS = [
  { id: "watch_later", title: tr`稍后再看`, url: "bili23://watch_later", icon: <Clock20Regular /> },
  { id: "history", title: tr`历史记录`, url: "bili23://history", icon: <History20Regular /> },
] as const;

const FOLDER_ICON: Record<FolderKind, ReactNode> = {
  favorites: <Star20Regular />,
  collected_favorites: <Folder20Regular />,
  season: <Stack20Regular />,
};
const FOLDER_KIND: Record<FolderKind, string> = { favorites: tr`收藏夹`, collected_favorites: tr`订阅的收藏夹`, season: tr`订阅的合集` };

export function StartSections() {
  const s = useStartStyles();
  const loggedIn = useLoggedIn();
  const setLoginOpen = useUi((x) => x.setLoginOpen);
  const returnFocus = useRestoreFocusTarget();
  const openUrl = useParse((x) => x.openUrl);
  const recent = useUi((x) => x.recentParses);
  const [historyOpen, setHistoryOpen] = useState(false);
  const notify = useNotify();
  const open = (url: string) => void openUrl(url).catch((e: unknown) => notify.error(e, tr`无法开始解析`));
  const folders = useAccount((x) => x.folders);
  const loading = useAccount((x) => x.foldersLoading);
  const error = useAccount((x) => x.foldersError);
  const loadFolders = useAccount((x) => x.loadFolders);
  const uid = useApp((x) => x.auth?.uid);
  useEffect(() => {
    if (loggedIn) void loadFolders();
  }, [loggedIn, uid, loadFolders]);

  return (
    <div className={s.root}>
      <section className={s.section} aria-label={tr`我的收藏`}>
        <div className={s.head}>
          <span className={s.headTitle}>{tr`我的收藏`}</span>
          {loading && <Spinner size="extra-tiny" />}
          <span style={{ flex: 1 }} />
          {loggedIn && !loading && (
            <Button size="small" appearance="subtle" icon={<ArrowClockwise16Regular />} onClick={() => void loadFolders(true)}>
              {tr`刷新`}
            </Button>
          )}
        </div>
        {!loggedIn ? (
          <div className={s.login}>
            <span className={s.icon}>
              <Person20Regular />
            </span>
            <div style={{ flex: 1 }}>
              <Text weight="semibold" block>
                {tr`登录后在这里打开你的收藏`}
              </Text>
              <span className={s.muted}>{tr`稍后再看、历史记录、收藏夹、订阅的合集、追番追剧`}</span>
            </div>
            <Button appearance="primary" onClick={() => setLoginOpen(true)} {...returnFocus}>
              {tr`扫码登录`}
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
              {folders?.map((f) => (
                <div key={`${f.kind}-${f.id}`} className={s.tile}>
                  <button className={s.tileBtn} onClick={() => open(f.url)} title={f.title}>
                    <span className={s.icon}>{FOLDER_ICON[f.kind]}</span>
                    <span className={s.text}>
                      <span className={s.title}>{f.title}</span>
                      <span className={s.sub}>
                        {tr`${FOLDER_KIND[f.kind]} · ${f.media_count} 个内容${f.owner ? ` · ${f.owner}` : ""}`}</span>
                    </span>
                  </button>
                </div>
              ))}
            </div>
            {error && (
              <div className={s.login}>
                <span className={s.icon}>
                  <Star20Regular />
                </span>
                <div style={{ flex: 1 }}>
                  <Text weight="semibold" block>
                    {tr`收藏夹列表没有取到`}
                  </Text>
                  <span className={s.muted}>{tr`${error}；也可以把收藏夹或合集的链接粘贴到上面解析`}</span>
                </div>
                <Button onClick={() => void loadFolders(true)}>{tr`重试`}</Button>
              </div>
            )}
          </>
        )}
      </section>

      {loggedIn && <FollowSection onOpen={open} />}

      {recent.length > 0 && (
        <section className={s.section} aria-label={tr`最近解析`}>
          <div className={s.head}>
            <span className={s.headTitle}>{tr`最近解析`}</span>
            <span style={{ flex: 1 }} />
            <Button size="small" appearance="subtle" onClick={() => setHistoryOpen(true)}>
              {tr`全部记录`}
            </Button>
          </div>
          <div className={s.recent}>
            {recent.slice(0, RECENT_SHOWN).map((r) => (
              <HistoryRow key={r.url} r={r} onOpen={() => open(r.url)} />
            ))}
          </div>
          <HistoryDialog open={historyOpen} onClose={() => setHistoryOpen(false)} onOpen={open} />
        </section>
      )}
    </div>
  );
}
