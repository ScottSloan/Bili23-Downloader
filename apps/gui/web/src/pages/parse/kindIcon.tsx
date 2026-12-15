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

/** 键是 `kindLabelOf`（model/parse.ts）给出的类型名 */
const KIND_ICON: Record<string, React.ReactElement> = {
  番剧: <MoviesAndTv16Regular />,
  课程: <VideoClipMultiple16Regular />,
  合集: <Stack16Regular />,
  收藏夹: <Star16Regular />,
  稍后再看: <Clock16Regular />,
  历史记录: <History16Regular />,
  个人空间: <Person16Regular />,
  批量: <LinkMultiple16Regular />,
};

export function kindIcon(kind: string): React.ReactElement {
  return KIND_ICON[kind] ?? <Video16Regular />;
}
