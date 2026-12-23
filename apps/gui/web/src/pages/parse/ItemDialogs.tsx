/** 从条目的右键菜单打开的两个对话框：查看封面（可以另存）、查看详细信息。 */
import { useEffect, useState } from "react";
import { Button, Dialog, DialogActions, DialogBody, DialogContent, DialogSurface, DialogTitle, Spinner, Text, makeStyles, tokens } from "@fluentui/react-components";
import { save } from "@tauri-apps/plugin-dialog";
import { media, parse as parseApi } from "../../core/api";
import { coverUrl } from "../../core/cover";
import { errorText } from "../../core/errors";
import type { NodeDetail } from "../../core/types.gen";
import type { ParseItem } from "../../model/parse";
import { useParse } from "../../store";
import { useNotify } from "../../components/notify";
import { useSurfaceMotion } from "../../theme/context";
import { fmtDuration, fmtTime } from "../../util/format";

const useStyles = makeStyles({
  imgBox: { display: "grid", placeItems: "center", minHeight: "240px", background: "var(--b23-inset)", borderRadius: "var(--b23-r-m)", overflow: "hidden" },
  img: { display: "block", maxWidth: "100%", maxHeight: "min(70vh, 720px)", objectFit: "contain" },
  list: { display: "grid", gridTemplateColumns: "max-content minmax(0, 1fr)", columnGap: "16px", rowGap: "8px", margin: 0, userSelect: "text" },
  label: { color: tokens.colorNeutralForeground3, whiteSpace: "nowrap" },
  value: { margin: 0, overflowWrap: "anywhere", whiteSpace: "pre-wrap" },
  note: { display: "block", marginBottom: "12px", color: tokens.colorNeutralForeground3 },
});

/** 文件名里不能用的字符换掉，作为另存对话框里的默认名字 */
const fileName = (title: string) => title.replace(/[\\/:*?"<>|\u0000-\u001f]/g, "_").trim().slice(0, 120) || "封面";

export function CoverDialog({ it, onClose }: { it: ParseItem; onClose: () => void }) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  const notify = useNotify();
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [saving, setSaving] = useState(false);
  const onSave = async () => {
    if (!it.cover) return;
    try {
      const path = await save({
        title: "封面另存为",
        defaultPath: `${fileName(it.title)}.jpg`,
        filters: [
          { name: "JPEG 图片", extensions: ["jpg"] },
          { name: "PNG 图片", extensions: ["png"] },
          { name: "WebP 图片", extensions: ["webp"] },
        ],
      });
      if (!path) return;
      setSaving(true);
      await media.saveCover(it.cover, path);
      notify.info("封面已保存", path, "success");
    } catch (e) {
      notify.error(e, "封面没有保存");
    } finally {
      setSaving(false);
    }
  };
  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: "min(960px, 90vw)" }}>
        <DialogBody>
          <DialogTitle>封面</DialogTitle>
          <DialogContent>
            <div className={s.imgBox}>
              {state === "loading" && <Spinner label="正在加载…" />}
              {state === "failed" ? (
                <Text>封面没有加载出来</Text>
              ) : (
                <img className={s.img} src={coverUrl(it.cover, "original")} alt={`${it.title} 的封面`} style={{ display: state === "ready" ? undefined : "none" }} onLoad={() => setState("ready")} onError={() => setState("failed")} />
              )}
            </div>
          </DialogContent>
          <DialogActions>
            <Button onClick={onClose}>关闭</Button>
            <Button appearance="primary" disabled={saving || !it.cover} onClick={() => void onSave()}>
              {saving ? "正在保存…" : "另存为…"}
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}

const text = (v: unknown): string => (typeof v === "string" ? v.trim() : typeof v === "number" && v ? String(v) : Array.isArray(v) ? v.map(text).filter(Boolean).join("、") : "");
const time = (sec: number) => (sec > 0 ? fmtTime(sec * 1000) : "");

/** 要显示的各行；没有内容的不列。parent 是多P稿件本身，不列分P自己的信息 */
function detailRows({ node, meta }: NodeDetail, tags: string[] | undefined, parent: ParseItem | undefined): [string, string][] {
  const it = node.item;
  if (!it) return [];
  const m = meta ?? {};
  const up = it.uploader?.name || text(m.uploader);
  const uid = it.uploader?.uid || Number(m.uploader_uid) || 0;
  const rows: [string, string][] = [
    ["UP 主", up && uid ? `${up}（UID ${uid}）` : up],
    ["发布时间", time(it.pubtime)],
    ["首播时间", time(Number(m.premiered) || 0)],
    ["收藏时间", time(it.favtime)],
    ["观看时间", time(it.viewtime)],
    ["时长", parent ? `${fmtDuration(parent.duration)}（${parent.parts!.length} 个分P）` : it.duration > 0 ? fmtDuration(it.duration) : ""],
    ["合集", it.titles.collection_title ?? ""],
    ["所属视频", parent ? "" : (it.titles.parent_title ?? "")],
    ["剧集", it.titles.season_title ?? it.titles.series_title ?? ""],
    ["章节", it.titles.section_title ?? ""],
    ["标签", tags?.join("、") ?? ""],
    ["风格", text(m.styles)],
    ["演员", text(m.actors)],
    ["评分", text(m.rating)],
    ["简介", text(m.description)],
    ["BV 号", it.bvid],
    ["AV 号", it.aid ? `av${it.aid}` : ""],
    ["CID", !parent && it.cid ? String(it.cid) : ""],
    ["EP 号", it.ep_id ? `ep${it.ep_id}` : ""],
    ["音频号", it.sid ? `au${it.sid}` : ""],
    ["链接", parent?.url ?? it.url],
  ];
  return rows.filter(([, v]) => v);
}

export function DetailDialog({ it, sessionId, onClose }: { it: ParseItem; sessionId: string; onClose: () => void }) {
  const s = useStyles();
  const surfaceMotion = useSurfaceMotion();
  const prepareDownload = useParse((x) => x.prepareDownload);
  const [detail, setDetail] = useState<NodeDetail>();
  const [tags, setTags] = useState<string[]>();
  const [note, setNote] = useState<string>();
  const [error, setError] = useState<string>();
  useEffect(() => {
    let live = true;
    const load = async () => {
      let id = it.parts?.[0]?.id ?? it.id;
      if (it.unresolved) {
        // 收藏夹等列表只给出标题与封面：先展开（与下载前的展开相同），展开不了就显示列表里已有的
        try {
          id = (await prepareDownload(sessionId, [it.id]))[0] ?? id;
        } catch (e) {
          if (live) setNote(`没有读到完整的信息：${errorText(e)}`);
        }
      }
      const d = await parseApi.nodeDetail(sessionId, id);
      if (!live) return;
      setDetail(d);
      // 标签另要一次请求，取不到只是不显示
      const t = await parseApi.nodeTags(sessionId, id).catch(() => []);
      if (live) setTags(t);
    };
    load().catch((e: unknown) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
    // 打开时读一次，之后的刷新不影响正在看的内容
  }, [it, sessionId, prepareDownload]);

  return (
    <Dialog open onOpenChange={(_, d) => !d.open && onClose()} {...surfaceMotion}>
      <DialogSurface style={{ maxWidth: 640 }}>
        <DialogBody>
          <DialogTitle>{it.title}</DialogTitle>
          <DialogContent>
            {note && (
              <Text size={200} className={s.note}>
                {note}
              </Text>
            )}
            {error ? (
              <Text>{error}</Text>
            ) : !detail ? (
              <Spinner label="正在读取…" />
            ) : (
              <dl className={s.list}>
                {detailRows(detail, tags, it.parts ? it : undefined).map(([k, v]) => (
                  <div key={k} style={{ display: "contents" }}>
                    <dt className={s.label}>{k}</dt>
                    <dd className={s.value}>{v}</dd>
                  </div>
                ))}
              </dl>
            )}
          </DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={onClose}>
              关闭
            </Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
