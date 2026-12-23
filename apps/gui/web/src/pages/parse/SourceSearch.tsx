/**
 * 在来源的全部内容中搜索（2.x 的"搜索全部内容"）：个人空间、收藏夹、稍后再看、历史记录的接口支持按关键词搜索。
 * 上面的筛选只作用于已经加载的条目；还有没加载的页时，这里给出"在全部内容中搜索"，结果在新标签页中列出。
 */
import { Link, Text, tokens } from "@fluentui/react-components";
import { useNotify } from "../../components/notify";
import { parse } from "../../core/api";
import type { ParseSource } from "../../model/parse";
import { useParse } from "../../store";
import { tr } from "../../i18n";

export function SourceSearch({ src, query }: { src: ParseSource; query: string }) {
  const openUrl = useParse((s) => s.openUrl);
  const notify = useNotify();
  const q = query.trim();
  const { linkKind, searchKeyword } = src;
  if (!linkKind || searchKeyword == null) return null;
  const canSearch = !!q && src.nextPage != null;
  if (!canSearch && !searchKeyword) return null;

  const go = (keyword: string) =>
    void parse
      .searchUrl(linkKind, src.url, keyword)
      .then(openUrl)
      .catch((e: unknown) => notify.error(e, tr`搜索没有开始`));

  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: "4px 12px", padding: "0 0 8px" }}>
      <Text size={200} style={{ color: tokens.colorNeutralForeground3 }}>
        {canSearch ? tr`只筛选了已加载的条目` : tr`“${searchKeyword}”的搜索结果`}
      </Text>
      <Link as="button" style={{ fontSize: tokens.fontSizeBase200 }} onClick={() => go(canSearch ? q : "")}>
        {canSearch ? tr`在全部内容中搜索“${q}”` : tr`查看完整列表`}
      </Link>
    </div>
  );
}
