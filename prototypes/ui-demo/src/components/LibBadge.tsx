/** 库内状态与结构化标记的徽标（草案 01 §1-7、草案 03 §6.3） */
import { Badge, Tooltip } from "@fluentui/react-components";
import type { Access, LibStatus } from "../mock/parse";

const LIB: Record<Exclude<LibStatus, "none">, { color: "success" | "warning" | "informative" | "brand"; tip: string }> = {
  complete: { color: "success", tip: "媒体库中已有这个条目，文件存在" },
  partial: { color: "brand", tip: "已下载部分分P" },
  missing: { color: "warning", tip: "曾经下载过，但文件已不在原位置（可以在媒体库中查找或重新下载）" },
  offline: { color: "informative", tip: "文件所在的磁盘目前未接入" },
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
