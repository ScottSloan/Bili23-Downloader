/**
 * 解析页条目上的几种标记（草案 01 §1-7、草案 03 §6.3）：
 * LibIcon 库内状态（只有图标，文字在悬停提示里）、QualityBadge 已有文件的画质、FlagBadges 无权限与其他标记。
 *
 * onDark：叠在封面上时用半透明深底白字（与时长胶囊一致），否则描边样式的文字压在封面渐变上看不清。
 */
import { Badge, Tooltip } from "@fluentui/react-components";
import {
  ArrowCircleDown12Regular,
  ArrowDownload16Filled,
  CheckmarkCircle12Filled,
  CircleHalfFill12Regular,
  DocumentDismiss16Regular,
  PlugDisconnected16Regular,
} from "@fluentui/react-icons";
import type { Access, LibStatus } from "../model/parse";
import { tr } from "../i18n";

const ON_DARK: React.CSSProperties = { color: "#fff", background: "rgba(0,0,0,.6)", borderColor: "rgba(255,255,255,.35)" };

export function FlagBadges({ flags, access, onDark }: { flags: string[]; access: Access; onDark?: boolean }) {
  return (
    <>
      {access === "restricted" && (
        <Tooltip content={tr`当前账号可能不能播放（大会员、付费、充电或地区限制），下载时由服务器判定`} relationship="description">
          <Badge appearance="outline" color="warning" size="small" shape="rounded" style={onDark ? ON_DARK : undefined}>
            {tr`可能无权限`}
          </Badge>
        </Tooltip>
      )}
      {flags.map((f) => (
        <Badge key={f} appearance="tint" color={f === tr`已失效` ? "danger" : f === tr`会员` ? "important" : "subtle"} size="small" shape="rounded">
          {f}
        </Badge>
      ))}
    </>
  );
}

const LIB_ICON: Record<Exclude<LibStatus, "downloading">, { icon: React.ReactElement; color: "success" | "warning" | "informative" | "brand" | "subtle"; tip: string }> = {
  complete: { icon: <CheckmarkCircle12Filled />, color: "success", tip: tr`已下载` },
  partial: { icon: <CircleHalfFill12Regular />, color: "brand", tip: tr`只下载了一部分` },
  none: { icon: <ArrowCircleDown12Regular />, color: "subtle", tip: tr`未下载` },
  missing: { icon: <DocumentDismiss16Regular style={{ width: 12, height: 12 }} />, color: "warning", tip: tr`文件缺失：已不在原来的位置，可以重新下载` },
  offline: { icon: <PlugDisconnected16Regular style={{ width: 12, height: 12 }} />, color: "informative", tip: tr`未接入：文件在没有连接的磁盘上` },
  queued: { icon: <ArrowDownload16Filled className="b23-dl-pulse" style={{ width: 12, height: 12 }} />, color: "informative", tip: tr`排队中` },
};

/**
 * 正在下载：图标外围一圈进度环（与徽标同为 20px），进度随下载实时推进；不跳动。
 * 排队中则是跳动的下载图标（见 LIB_ICON.queued）。
 * 底色与其他状态徽标一样是实心的，叠在封面上也看得清。
 */
function ProgressRing({ progress }: { progress: number }) {
  const r = 8.5;
  const c = 2 * Math.PI * r;
  return (
    <span style={{ position: "relative", width: 20, height: 20, display: "inline-grid", placeItems: "center", flexShrink: 0, borderRadius: "50%", background: "var(--b23-brand-softer)" }}>
      <svg width="20" height="20" viewBox="0 0 20 20" style={{ position: "absolute", inset: 0, transform: "rotate(-90deg)" }} aria-hidden>
        <circle cx="10" cy="10" r={r} fill="none" stroke="color-mix(in srgb, var(--b23-brand) 28%, transparent)" strokeWidth="2" />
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
      <ArrowDownload16Filled style={{ width: 11, height: 11, color: "var(--b23-brand-fg)", position: "relative" }} />
    </span>
  );
}

export function LibIcon({ status, note, progress }: { status: LibStatus; note?: string; progress?: number }) {
  if (status === "downloading") {
    const tip = tr`正在下载 ${Math.round((progress ?? 0) * 100)}%`;
    return (
      <Tooltip content={tip} relationship="label">
        <span style={{ display: "inline-flex" }} role="img">
          <ProgressRing progress={progress ?? 0} />
        </span>
      </Tooltip>
    );
  }
  const m = LIB_ICON[status];
  return (
    // 部分下载时提示具体进度，例如"已下载 1/3 个分P"
    <Tooltip content={(status === "partial" && note) || m.tip} relationship="label">
      <Badge appearance="tint" color={m.color} size="medium" shape="circular" icon={m.icon} role="img" />
    </Tooltip>
  );
}

/** 媒体库中已有文件的画质 */
export function QualityBadge({ quality, onDark }: { quality?: string; onDark?: boolean }) {
  if (!quality) return null;
  return (
    <Tooltip content={tr`已下载的画质：${quality}`} relationship="description">
      <Badge appearance="outline" color="informative" size="small" shape="rounded" style={onDark ? ON_DARK : undefined}>
        {quality}
      </Badge>
    </Tooltip>
  );
}
