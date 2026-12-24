/** 一个条目的各版本与文件：状态、大小、媒体信息（ffprobe 读一次后由 core 缓存）。 */
import { useCallback, useEffect, useState } from "react";
import { Badge, Button, Spinner, Text, Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { FolderOpen20Regular } from "@fluentui/react-icons";
import { library as libApi } from "../../core/api";
import { describeError, errorText } from "../../core/errors";
import type { FileView, ItemDetail, MediaInfoEntry, MediaItemId } from "../../core/types.gen";
import { useNotify } from "../../components/notify";
import { useLibrary } from "../../store/library";
import { fmtBytes, fmtWhen } from "../../util/format";
import { FILE_STATE_LABEL, mediaLines, StateBadge, variantLabel } from "./labels";
import { tr } from "../../i18n";

const useStyles = makeStyles({
  variant: { display: "grid", gap: "4px", padding: "8px 0", borderTop: "1px solid var(--b23-stroke)", ":first-child": { borderTop: "none" } },
  line: { display: "flex", alignItems: "center", gap: "8px", minWidth: 0, fontSize: tokens.fontSizeBase200 },
  badge: { flexShrink: 0, whiteSpace: "nowrap" },
  muted: { fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground3 },
  path: { flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  media: { display: "grid", gap: "2px", fontSize: tokens.fontSizeBase200, color: tokens.colorNeutralForeground2 },
});

const MAIN = new Set(["main", "original_video", "original_audio"]);
const readable = (f: FileView) => MAIN.has(f.role) && (f.state === "present" || f.state === "changed");

export function FileLine({ f, onChanged }: { f: FileView; onChanged: () => void }) {
  const s = useStyles();
  const notify = useNotify();
  const bad = f.state !== "present";
  return (
    <div className={s.line}>
      {bad && (
        <Badge className={s.badge} appearance="tint" color={f.state === "missing" ? "warning" : "subtle"} size="small" shape="rounded">
          {FILE_STATE_LABEL[f.state]}
        </Badge>
      )}
      <span className={mergeClasses(s.muted, s.badge)}>{fmtBytes(f.size)}</span>
      <span className={mergeClasses(s.muted, s.path)} title={f.path}>
        {f.rel_path}
      </span>
      {f.state === "changed" && (
        <Tooltip content={tr`文件的内容和登记时不一样。如果是你改的，接受后不再提示`} relationship="description">
          <Button
            size="small"
            appearance="subtle"
            onClick={() =>
              void libApi
                .acceptChanged([f.file_id])
                .then(onChanged)
                .catch((e: unknown) => notify.error(e, tr`操作失败`))
            }
          >
            {tr`接受改动`}
          </Button>
        </Tooltip>
      )}
      {(f.state === "present" || f.state === "changed") && (
        <Tooltip content={tr`在文件夹中显示`} relationship="label">
          <Button
            size="small"
            appearance="subtle"
            icon={<FolderOpen20Regular />}
            onClick={() => void libApi.reveal({ target: "file", file_id: f.file_id }).catch((e: unknown) => notify.error(e, tr`无法打开所在文件夹`))}
          />
        </Tooltip>
      )}
    </div>
  );
}

function MediaLines({ entry }: { entry: MediaInfoEntry | undefined }) {
  const s = useStyles();
  if (!entry) return null;
  if (!entry.info) return entry.error ? <span className={s.muted}>{tr`没有读到媒体信息：${describeError(entry.error)}`}</span> : null;
  return (
    <div className={s.media}>
      {mediaLines(entry.info).map((l) => (
        <span key={l}>{l}</span>
      ))}
      {entry.info.damaged && <Text size={200} style={{ color: tokens.colorStatusWarningForeground1 }}>{tr`文件可能不完整或已损坏，建议播放确认，必要时重新下载`}</Text>}
    </div>
  );
}

export function ItemFiles({ itemId }: { itemId: MediaItemId }) {
  const s = useStyles();
  const revision = useLibrary((x) => x.revision);
  const [detail, setDetail] = useState<ItemDetail | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [media, setMedia] = useState<ReadonlyMap<number, MediaInfoEntry>>(new Map());
  const load = useCallback(() => {
    let live = true;
    void libApi
      .item(itemId)
      .then(async (d) => {
        if (!live) return;
        setDetail(d);
        setError(null);
        const ids = d.variants.flatMap((v) => v.files.filter(readable).map((f) => f.file_id));
        if (!ids.length) return;
        const got = await libApi.mediaInfo(ids);
        if (live) setMedia(new Map(got.map((m) => [m.file_id, m])));
      })
      .catch((e: unknown) => live && setError(e));
    return () => {
      live = false;
    };
  }, [itemId]);
  useEffect(() => load(), [load, revision]);

  if (error && !detail) return <span className={s.muted}>{tr`读取条目详情失败：${errorText(error)}`}</span>;
  if (!detail) return <Spinner size="tiny" label={tr`正在读取…`} labelPosition="after" style={{ justifySelf: "start" }} />;
  return (
    <div>
      {detail.variants.map((v) => (
        <div key={v.variant_id} className={s.variant}>
          <span className={s.line}>
            <Tooltip
              content={v.profile.inferred ? tr`画质是按文件内容推断的，1080P 与 1080P 高码率分不出来，记为 1080P` : tr`下载时选定的画质`}
              relationship="description"
            >
              <Badge className={s.badge} appearance="outline" color="informative" size="small" shape="rounded">
                {variantLabel(v)}
              </Badge>
            </Tooltip>
            <StateBadge state={v.status} />
            <span className={s.muted}>{tr`${fmtWhen(v.completed_at_ms)} 完成`}</span>
          </span>
          {v.files.map((f) => (
            <div key={f.file_id} style={{ display: "grid", gap: 2, minWidth: 0 }}>
              <FileLine f={f} onChanged={load} />
              <MediaLines entry={media.get(f.file_id)} />
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}
