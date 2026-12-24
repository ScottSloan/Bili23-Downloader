/** 来源类型的图标：解析标签页、最近解析共用（收藏卡片用同一组图形的 20px 版本） */
import {
  Clock16Regular,
  History16Regular,
  LinkMultiple16Regular,
  MoviesAndTv16Regular,
  Person16Regular,
  Stack16Regular,
  Star16Regular,
  Video16Regular,
  VideoClipMultiple16Regular,
} from "@fluentui/react-icons";
import type { LinkKind } from "../../core/types.gen";

const KIND_ICON: Partial<Record<LinkKind | "batch", React.ReactElement>> = {
  bangumi: <MoviesAndTv16Regular />,
  cheese: <VideoClipMultiple16Regular />,
  lesson: <VideoClipMultiple16Regular />,
  list: <Stack16Regular />,
  favlist: <Star16Regular />,
  watch_later: <Clock16Regular />,
  history: <History16Regular />,
  space: <Person16Regular />,
  batch: <LinkMultiple16Regular />,
};

export function kindIcon(kind: LinkKind | "batch" | null | undefined): React.ReactElement {
  return (kind && KIND_ICON[kind]) ?? <Video16Regular />;
}
