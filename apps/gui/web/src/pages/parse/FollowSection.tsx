/** 起始页"追番追剧"：登录账号自己的列表（`account.follows`），点一项就在当前标签页解析整季。 */
import { useEffect, useState } from "react";
import { Button, Spinner, Tab, TabList, Text } from "@fluentui/react-components";
import { ArrowClockwise16Regular, MoviesAndTv20Regular } from "@fluentui/react-icons";
import type { FollowKind } from "../../core/types.gen";
import { useAccount } from "../../store";
import { useStartStyles } from "./startStyles";
import { tr } from "../../i18n";

const KINDS: readonly (readonly [FollowKind, string])[] = [["bangumi", tr`追番`], ["cinema", tr`追剧`]];

export function FollowSection({ onOpen }: { onOpen: (url: string) => void }) {
  const s = useStartStyles();
  const [kind, setKind] = useState<FollowKind>("bangumi");
  const data = useAccount((x) => x.follows[kind]);
  const load = useAccount((x) => x.loadFollows);
  const more = useAccount((x) => x.loadMoreFollows);
  const missing = !data;
  useEffect(() => {
    if (missing) void load(kind);
  }, [kind, load, missing]);
  const label = KINDS.find(([k]) => k === kind)![1];

  return (
    <section className={s.section} aria-label={tr`追番追剧`}>
      <div className={s.head}>
        <TabList size="small" selectedValue={kind} onTabSelect={(_, d) => setKind(d.value as FollowKind)} style={{ marginLeft: -8 }}>
          {KINDS.map(([k, t]) => (
            <Tab key={k} value={k}>
              {t}
            </Tab>
          ))}
        </TabList>
        {data?.loading && <Spinner size="extra-tiny" />}
        <span style={{ flex: 1 }} />
        <Button size="small" appearance="subtle" icon={<ArrowClockwise16Regular />} disabled={!data || data.loading} onClick={() => void load(kind, true)}>
          {tr`刷新`}
        </Button>
      </div>
      {!!data?.entries.length && (
        <div className={s.grid}>
          {data.entries.map((f) => (
            <div key={f.season_id} className={s.tile}>
              <button className={s.tileBtn} onClick={() => onOpen(f.url)} title={f.title}>
                <span className={s.icon}>
                  <MoviesAndTv20Regular />
                </span>
                <span className={s.text}>
                  <span className={s.title}>{f.title}</span>
                  <span className={s.sub}>{[f.season_type, f.progress ?? f.latest].filter(Boolean).join(" · ")}</span>
                </span>
              </button>
            </div>
          ))}
        </div>
      )}
      {data && !data.loading && !data.error && !data.entries.length && <span className={s.muted}>{tr`还没有${label}`}</span>}
      {data?.error && (
        <div className={s.login}>
          <div style={{ flex: 1 }}>
            <Text weight="semibold" block>
              {tr`${label}列表没有取到`}
            </Text>
            <span className={s.muted}>{data.error}</span>
          </div>
          <Button onClick={() => void (data.page ? more(kind) : load(kind, true))}>{tr`重试`}</Button>
        </div>
      )}
      {data?.hasMore && !data.error && (
        <Button disabled={data.loading} onClick={() => void more(kind)} style={{ justifySelf: "center" }}>
          {tr`加载更多（${data.entries.length} / ${data.total}）`}
        </Button>
      )}
    </section>
  );
}
