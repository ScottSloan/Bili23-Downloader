//! 领域类型：内容类型与标记、SourceKey、ID 类型、链接识别结果、画质码表、错误码、事件类型。
//!
//! 依赖规则 D1：只允许依赖纯数据类 crate，不做任何 IO（ADR-004）。ID 由调用方生成后传入（P1 执行清单 Q6），
//! 时间由调用方传入。

/// 为以字符串形式序列化的类型实现 `JsonSchema`（契约 schema，W21-b）。可选的第四个参数是正则 `pattern`。
macro_rules! string_schema {
    ($ty:ty, $name:expr, $desc:literal) => {
        impl ::schemars::JsonSchema for $ty {
            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                $name.into()
            }

            fn json_schema(_: &mut ::schemars::SchemaGenerator) -> ::schemars::Schema {
                ::schemars::json_schema!({"type": "string", "description": $desc})
            }
        }
    };
    ($ty:ty, $name:expr, $desc:literal, $pattern:expr) => {
        impl ::schemars::JsonSchema for $ty {
            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                $name.into()
            }

            fn json_schema(_: &mut ::schemars::SchemaGenerator) -> ::schemars::Schema {
                ::schemars::json_schema!({"type": "string", "description": $desc, "pattern": $pattern})
            }
        }
    };
}
pub(crate) use string_schema;

pub mod account;
pub mod content;
pub mod error;
pub mod event;
pub mod ids;
pub mod infer;
pub mod lang;
pub mod library;
pub mod link;
pub mod metadata;
pub mod notice;
pub mod parse;
pub mod quality;
pub mod select;
pub mod session;
pub mod source_key;
pub mod stream;
pub mod system;
pub mod task;

pub use account::{
    AuthStatus, Captcha, FolderEntry, FolderKind, FollowEntry, FollowKind, FollowPage,
    GeetestResult, QrStart, SizeClass, SmsSent,
};
pub use content::{
    Availability, ContentKind, ItemAccess, ItemFlags, NamingContext, NodeKind, Resolution, Shape,
    SourceKind,
};
pub use error::{CoreError, ErrorCategory, ErrorCode};
pub use event::{EVENT_SCHEMA_VERSION, EventClass, EventEnvelope, EventKind, Scope};
pub use ids::{
    IdParseError, LoginId, MediaItemId, NodeId, NoticeId, OperationId, SessionId, SourceId, TaskId,
};
pub use infer::infer_profile;
pub use lang::Lang;
pub use library::{
    AdoptReport, AudioTrack, CheckScope, DedupAction, DedupCase, DedupChoice, DedupPolicy,
    DynamicRange, FileRole, FileState, FileView, FindMovedReport, ItemDetail, ItemStatus,
    LibraryListItem, LibraryListQuery, LibraryPage, LibraryWork, LibraryWorkDetail,
    LibraryWorksPage, LibraryWorksQuery, LookupEntry, MediaInfo, MediaInfoEntry, MediaMeta,
    RefreshProblem, RefreshReport, RelocateReport, RemoveFiles, RemovePreview, RemoveReport,
    RevealOutcome, RevealTarget, RootView, SubtitleTrackInfo, VariantKind, VariantProfile,
    VariantSummary, VariantView, VideoTrack, WorkCounts, WorkKind, WorkSelection, WorkSort,
};
pub use link::{
    AudioRef, BangumiRef, CheeseRef, LinkKind, LinkTarget, ListRef, RecognizedLink, VideoRef,
};
pub use metadata::{TagDetail, TagKind, Tags, TagsStatus};
pub use notice::{Notice, NoticeSeverity};
pub use parse::{
    LessonIds, PageInfo, ParsedGroup, ParsedItem, ParsedNode, ParsedSource, TargetKey, Uploader,
};
pub use quality::{AudioCodec, AudioQuality, VideoCodec, VideoQuality};
pub use select::{StreamPreference, VideoChoice};
pub use session::{
    ExpandPolicy, ExploreStatus, InteractiveState, ItemLibraryState, ItemTaskState, ItemView,
    NodeView, Projection, SelectionResult, SessionSnapshot, SessionSummary, SourceState,
    SourceSummary, TargetState,
};
pub use source_key::{SourceKey, SourceKeyParseError};
pub use stream::{
    AudioQualityOption, AudioStream, DeclaredQuality, MediaForm, SelectedStreams, StreamInfo,
    StreamOptions, StreamSelection, StreamTarget, SubtitleOption, VideoQualityOption, VideoStream,
};
pub use system::{
    CheckStatus, ConfigChange, ConfigImport, DiagnosticsBundle, DoctorCheck, DoctorReport,
    LegacyInstall, PathsView, UpdateInfo, VersionInfo,
};
pub use task::{
    ConflictDecision, CreateOptions, CreateReport, ExtrasOverride, TaskListQuery, TaskPage,
    TaskProgress, TaskRejection, TaskSort, TaskState, TaskSummary, TaskTransition,
};
