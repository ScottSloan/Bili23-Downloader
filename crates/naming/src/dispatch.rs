//! 规则分派（草案 02 §4.3）：优先级为 媒体形态（番剧、课程、音频）> 来源 > 结构，与 2.x 一致
//! （`file_name.py:get_type_id_from_attribute`）。分派结果附带原因，供预览和任务详情展示。

use bili23_domain::{ContentKind, NamingContext, Shape, SourceKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 分派所需的条目特征。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemTraits {
    /// 内容类型
    pub content_kind: ContentKind,
    /// 来源类型
    pub source_kind: SourceKind,
    /// 条目形态
    pub shape: Shape,
    /// 是否属于 UGC 合集
    pub in_collection: bool,
}

/// 分派的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "by", content = "value", rename_all = "snake_case")]
pub enum DispatchReason {
    /// 按媒体形态（番剧、课程、音频优先于来源）
    MediaKind(ContentKind),
    /// 按来源
    Source(SourceKind),
    /// 按结构（合集、分P、互动、单P）
    Structure(Shape),
    /// 属于合集
    Collection,
}

/// 选出命名上下文及原因。
pub const fn dispatch(item: &ItemTraits) -> (NamingContext, DispatchReason) {
    match item.content_kind {
        ContentKind::Pgc => {
            return (
                NamingContext::Bangumi,
                DispatchReason::MediaKind(ContentKind::Pgc),
            );
        }
        ContentKind::Cheese | ContentKind::Lesson => {
            return (
                NamingContext::Course,
                DispatchReason::MediaKind(item.content_kind),
            );
        }
        ContentKind::Ugc | ContentKind::Audio => {}
    }
    let by_source = match item.source_kind {
        SourceKind::Favlist => Some(NamingContext::Favorite),
        SourceKind::Space => Some(NamingContext::Space),
        SourceKind::History => Some(NamingContext::History),
        SourceKind::WatchLater => Some(NamingContext::WatchLater),
        SourceKind::Popular => Some(NamingContext::Weekly),
        SourceKind::Direct | SourceKind::CollectionList | SourceKind::AudioMenu => None,
    };
    if let Some(ctx) = by_source {
        return (ctx, DispatchReason::Source(item.source_kind));
    }
    if matches!(item.content_kind, ContentKind::Audio) {
        return (
            NamingContext::Audio,
            DispatchReason::MediaKind(ContentKind::Audio),
        );
    }
    if item.in_collection || matches!(item.source_kind, SourceKind::CollectionList) {
        return (NamingContext::Collection, DispatchReason::Collection);
    }
    let ctx = match item.shape {
        Shape::Single => NamingContext::Normal,
        Shape::Part => NamingContext::Part,
        Shape::InteractiveNode => NamingContext::Interactive,
    };
    (ctx, DispatchReason::Structure(item.shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(
        content_kind: ContentKind,
        source_kind: SourceKind,
        shape: Shape,
        in_collection: bool,
    ) -> ItemTraits {
        ItemTraits {
            content_kind,
            source_kind,
            shape,
            in_collection,
        }
    }

    #[test]
    fn mixed_favorites_list() {
        // 收藏夹里同时有投稿、番剧、课程（草案 02 §11 第 7 条）
        use ContentKind::{Cheese, Pgc, Ugc};
        let fav = SourceKind::Favlist;
        assert_eq!(
            dispatch(&item(Ugc, fav, Shape::Part, true)),
            (NamingContext::Favorite, DispatchReason::Source(fav))
        );
        assert_eq!(
            dispatch(&item(Pgc, fav, Shape::Single, false)),
            (NamingContext::Bangumi, DispatchReason::MediaKind(Pgc))
        );
        assert_eq!(
            dispatch(&item(Cheese, SourceKind::History, Shape::Single, false)),
            (NamingContext::Course, DispatchReason::MediaKind(Cheese))
        );
    }

    #[test]
    fn structure_and_audio() {
        use ContentKind::{Audio, Lesson, Ugc};
        use SourceKind::{AudioMenu, CollectionList, Direct, Popular, Space, WatchLater};
        let d = |c, s, sh, col| dispatch(&item(c, s, sh, col)).0;
        assert_eq!(d(Ugc, Direct, Shape::Single, false), NamingContext::Normal);
        assert_eq!(d(Ugc, Direct, Shape::Part, false), NamingContext::Part);
        assert_eq!(
            d(Ugc, Direct, Shape::InteractiveNode, false),
            NamingContext::Interactive
        );
        assert_eq!(
            d(Ugc, Direct, Shape::Part, true),
            NamingContext::Collection,
            "合集优先于分P"
        );
        assert_eq!(
            d(Ugc, CollectionList, Shape::Single, false),
            NamingContext::Collection
        );
        assert_eq!(
            d(Ugc, Space, Shape::Single, true),
            NamingContext::Space,
            "来源优先于结构"
        );
        assert_eq!(
            d(Ugc, WatchLater, Shape::Single, false),
            NamingContext::WatchLater
        );
        assert_eq!(d(Ugc, Popular, Shape::Single, false), NamingContext::Weekly);
        assert_eq!(
            d(Audio, AudioMenu, Shape::Single, false),
            NamingContext::Audio
        );
        assert_eq!(d(Audio, Direct, Shape::Single, false), NamingContext::Audio);
        assert_eq!(
            d(Lesson, Direct, Shape::Single, false),
            NamingContext::Course
        );
        let v = serde_json::to_value(DispatchReason::Source(Space)).unwrap();
        assert_eq!(v["by"], "source");
    }
}
