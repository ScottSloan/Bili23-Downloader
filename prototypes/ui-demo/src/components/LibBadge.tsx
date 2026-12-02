/** 库内状态与结构化标记的徽标（草案 01 §1-7、草案 03 §6.3） */
import { Badge, Tooltip } from "@fluentui/react-components";
import {
  ArrowCircleDown12Regular,
  ArrowDownload16Filled,
  CheckmarkCircle12Filled,
  CircleHalfFill12Regular,
  DocumentDismiss16Regular,
  PlugDisconnected16Regular,
} from "@fluentui/react-icons";
import type { Access, LibStatus } from "../mock/parse";

const LIB: Record<Exclude<LibStatus, "none">, { color: "success" | "warning" | "informative" | "brand"; tip: string }> = {
  complete: { color: "success", tip: "媒体库中已有这个条目，文件存在" },
  partial: { color: "brand", tip: "已下载部分分P" },
  missing: { color: "warning", tip: "曾经下载过，但文件已不在原位置（可以在媒体库中查找或重新下载）" },
  offline: { color: "informative", tip: "文件所在的磁盘目前未接入" },
  queued: { color: "informative", tip: "排队中" },
  downloading: { color: "brand", tip: "正在下载" },
};

export function LibBadge({ status, note, size = "small" }: { status: LibStatus; note?: string; size?: "small" | "medium" }) {
  if (status === "none") return null;
  const m = LIB[status];
  return (
    <Tooltip content={m.tip} relationship="description">
      <Badge appearance="tint" color={m.color} size={size} shape="rounded">
        {note}
      </Badge>
    </Tooltip>
  );
}

export function FlagBadges({ flags, access }: { flags: string[]; access: Access }) {
  return (
    <>
      {access === "vip" && (
        <Tooltip content="当前账号无法播放这一集，不能下载" relationship="description">
          <Badge appearance="outline" color="subtle" size="small" shape="rounded">
            无权限
          </Badge>
        </Tooltip>
      )}
      {flags.map((f) => (
        <Badge key={f} appearance="tint" color={f === "已失效" ? "danger" : f === "会员" ? "important" : "subtle"} size="small" shape="rounded">
          {f}
        </Badge>
      ))}
    </>
  );
}

/**
 * 解析页用的库内状态图标（只显示图标，文字放在悬停提示里）：
 * 已下载 / 部分下载 / 未下载 / 文件缺失 / 磁盘未接入。
 */
const LIB_ICON: Record<LibStatus, { icon: React.ReactElement; color: "success" | "warning" | "informative" | "brand" | "subtle"; label: string; tip: string }> = {
  complete: { icon: <CheckmarkCircle12Filled />, color: "success", label: "已下载", tip: "已下载：媒体库中已有这个条目，文件存在" },
  partial: { icon: <CircleHalfFill12Regular />, color: "brand", label: "部分下载", tip: "部分下载" },
  none: { icon: <ArrowCircleDown12Regular />, color: "subtle", label: "未下载", tip: "未下载" },
  missing: { icon: <DocumentDismiss16Regular style={{ width: 12, height: 12 }} />, color: "warning", label: "文件缺失", tip: "文件缺失：曾经下载过，但文件已不在原位置（可以在媒体库中查找或重新下载）" },
  offline: { icon: <PlugDisconnected16Regular style={{ width: 12, height: 12 }} />, color: "informative", label: "未接入", tip: "磁盘未接入：文件所在的磁盘目前没有连接" },
  queued: { icon: <ArrowDownload16Filled className="b23-dl-pulse" style={{ width: 12, height: 12 }} />, color: "informative", label: "排队中", tip: "排队中：已在下载队列中，等待开始" },
  downloading: { icon: <ArrowDownload16Filled style={{ width: 12, height: 12 }} />, color: "brand", label: "正在下载", tip: "正在下载" },
};

/**
 * 正在下载：图标外围一圈进度环（与徽标同为 20px），进度随下载实时推进；不跳动。
 * 排队中则是跳动的下载图标（见 LIB_ICON.queued）。
 */
function ProgressRing({ progress }: { progress: number }) {
  const r = 8.5;
  const c = 2 * Math.PI * r;
  return (
    <span style={{ position: "relative", width: 20, height: 20, display: "inline-grid", placeItems: "center", flexShrink: 0 }}>
      <svg width="20" height="20" viewBox="0 0 20 20" style={{ position: "absolute", inset: 0, transform: "rotate(-90deg)" }} aria-hidden>
        <circle cx="10" cy="10" r={r} fill="color-mix(in srgb, var(--b23-brand) 16%, transparent)" stroke="color-mix(in srgb, var(--b23-brand) 28%, transparent)" strokeWidth="2" />
        <circle
          cx="10"
          cy="10"
          r={r}
          fill="none"
          stroke="var(--b23-brand)"
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={c * (1 - Math.min(1, Math.max(0, progress)))}
          style={{ transition: "stroke-dashoffset .5s linear" }}
        />
      </svg>
      <ArrowDownload16Filled style={{ width: 11, height: 11, color: "var(--b23-brand)", position: "relative" }} />
    </span>
  );
}

export function LibIcon({ status, note, progress }: { status: LibStatus; note?: string; progress?: number }) {
  const m = LIB_ICON[status];
  if (status === "downloading") {
    const pct = Math.round((progress ?? 0) * 100);
    return (
      <Tooltip content={`正在下载：${pct}%`} relationship="label">
        <span style={{ display: "inline-flex" }} role="img" aria-label={`正在下载 ${pct}%`}>
          <ProgressRing progress={progress ?? 0} />
        </span>
      </Tooltip>
    );
  }
  // 部分下载的提示带上具体进度（例如"已下载 1/3 个分P"）
  const tip = status === "partial" && note ? `部分下载：${note}` : m.tip;
  return (
    <Tooltip content={tip} relationship="label">
      <Badge appearance="tint" color={m.color} size="medium" shape="circular" icon={m.icon} />
    </Tooltip>
  );
}

/** 已下载文件的清晰度，单独一个徽标 */
/**
 * onDark：叠在封面上时用半透明深底白字（与时长胶囊一致），否则描边样式的深色文字压在封面渐变上看不清。
 */
export function QualityBadge({ quality, onDark }: { quality?: string; onDark?: boolean }) {
  if (!quality) return null;
  return (
    <Tooltip content={`媒体库中已有文件的清晰度：${quality}`} relationship="description">
      <Badge
        appearance="outline"
        color="informative"
        size="small"
        shape="rounded"
        style={onDark ? { color: "#fff", background: "rgba(0,0,0,.55)", borderColor: "rgba(255,255,255,.35)", backdropFilter: "blur(6px)" } : undefined}
      >
        {quality}
      </Badge>
    </Tooltip>
  );
}
