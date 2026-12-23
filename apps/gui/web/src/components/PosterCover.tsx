/**
 * 海报（3:4）：竖版海报铺满；横版封面完整显示、不裁剪，上下用同一张图放大模糊后填充（P6 清单 Q4）。
 * 加载出来之前、加载失败或没有封面时显示占位图。
 */
import { memo, useState } from "react";
import { makeStyles } from "@fluentui/react-components";
import { coverUrl } from "../core/cover";
import { Cover } from "./Cover";

const useStyles = makeStyles({
  root: { position: "relative", width: "100%", height: "100%", overflow: "hidden" },
  fill: { position: "absolute", inset: 0 },
  // 用小图做底：模糊之后看不出差别，解码和合成都省得多
  back: { position: "absolute", inset: "-12%", width: "124%", height: "124%", objectFit: "cover", filter: "blur(14px) brightness(.82)" },
  img: { position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "contain" },
});

export const PosterCover = memo(function PosterCover({ url, dim }: { url?: string | null; dim?: boolean }) {
  const s = useStyles();
  const src = coverUrl(url, "poster");
  const [loaded, setLoaded] = useState<{ src: string; wide: boolean } | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const ready = loaded?.src === src ? loaded : null;
  return (
    <div className={s.root} style={{ opacity: dim ? 0.55 : 1 }} aria-hidden>
      <Cover ratio="poster" className={s.fill} />
      {src && failed !== src && (
        <>
          {ready?.wide && <img className={s.back} src={coverUrl(url, "small")} alt="" decoding="async" draggable={false} />}
          <img
            key={src}
            className={s.img}
            src={src}
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            style={{ opacity: ready ? 1 : 0, objectFit: ready && !ready.wide ? "cover" : "contain" }}
            // 接近 3:4 的铺满（最多裁掉一条细边），更宽的完整显示
            onLoad={(e) => setLoaded({ src, wide: e.currentTarget.naturalWidth / e.currentTarget.naturalHeight > 0.82 })}
            onError={() => setFailed(src)}
          />
        </>
      )}
    </div>
  );
});
