//! 对外契约的快照（ADR-006 §6、§8）：错误码、事件种类、退出码、各码表的稳定代码。
//!
//! 这些字符串一经发布就不能改义、不能复用。快照有任何变化，都必须在 PR 中显式更新
//! `tests/snapshots/` 并说明理由（`cargo insta review`，或设置 `INSTA_UPDATE=always` 后重跑）。

use bili23_domain::{
    AudioCodec, AudioQuality, Availability, ContentKind, ErrorCode, EventKind, LinkKind,
    NamingContext, NodeKind, Resolution, Shape, SourceKind, TaskSort, TaskState, VideoCodec,
    VideoQuality,
};

#[test]
fn error_codes() {
    let lines: Vec<String> = ErrorCode::ALL
        .iter()
        .map(|c| {
            format!(
                "{} {} exit={} retryable={}",
                c,
                c.category(),
                c.exit_code(),
                c.default_retryable()
            )
        })
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

#[test]
fn event_kinds() {
    let lines: Vec<String> = EventKind::ALL
        .iter()
        .map(|k| format!("{k:?} {} {}", k, k.class()))
        .collect();
    insta::assert_snapshot!(lines.join("\n"));
}

#[test]
fn stable_codes() {
    fn line<T: std::fmt::Display>(name: &str, all: &[T]) -> String {
        let codes: Vec<String> = all.iter().map(ToString::to_string).collect();
        format!("{name}: {}", codes.join(" "))
    }
    let video: Vec<String> = VideoQuality::ALL
        .iter()
        .map(|q| format!("{q}={}", q.qn()))
        .collect();
    let audio: Vec<String> = AudioQuality::ALL
        .iter()
        .map(|q| format!("{q}={}", q.id()))
        .collect();
    let codec: Vec<String> = VideoCodec::ALL
        .iter()
        .map(|c| format!("{c}={}", c.codecid()))
        .collect();
    let text = [
        line("ContentKind", ContentKind::ALL),
        line("Shape", Shape::ALL),
        line("SourceKind", SourceKind::ALL),
        line("NodeKind", NodeKind::ALL),
        line("Availability", Availability::ALL),
        line("Resolution", Resolution::ALL),
        line("NamingContext", NamingContext::ALL),
        line("LinkKind", LinkKind::ALL),
        format!("VideoQuality: {}", video.join(" ")),
        format!("AudioQuality: {}", audio.join(" ")),
        format!("VideoCodec: {}", codec.join(" ")),
        line("AudioCodec", AudioCodec::ALL),
    ]
    .join("\n");
    insta::assert_snapshot!(text);
}

/// 任务相关的稳定代码（P3 新增，单独一份快照）。
#[test]
fn task_codes() {
    let line = |name: &str, all: &[String]| format!("{name}: {}", all.join(" "));
    let states: Vec<String> = TaskState::ALL.iter().map(ToString::to_string).collect();
    let sorts: Vec<String> = TaskSort::ALL.iter().map(ToString::to_string).collect();
    insta::assert_snapshot!([line("TaskState", &states), line("TaskSort", &sorts)].join(
        "
"
    ));
}

/// 媒体库相关的稳定代码（P3 新增，单独一份快照）。
#[test]
fn library_codes() {
    use bili23_domain::{DedupAction, DedupCase, FileState, ItemStatus, RemoveFiles, VariantKind};
    fn line<T: std::fmt::Display>(name: &str, all: &[T]) -> String {
        let codes: Vec<String> = all.iter().map(ToString::to_string).collect();
        format!("{name}: {}", codes.join(" "))
    }
    insta::assert_snapshot!(
        [
            line("VariantKind", VariantKind::ALL),
            line("FileState", FileState::ALL),
            line("ItemStatus", ItemStatus::ALL),
            line("RemoveFiles", RemoveFiles::ALL),
            line("DedupCase", DedupCase::ALL),
            line("DedupAction", DedupAction::ALL),
        ]
        .join(
            "
"
        )
    );
}

/// 元数据中的稳定代码（P3 新增，单独一份快照）。
#[test]
fn metadata_codes() {
    use bili23_domain::{TagKind, TagsStatus};
    let kinds: Vec<String> = TagKind::ALL.iter().map(ToString::to_string).collect();
    let status: Vec<String> = TagsStatus::ALL.iter().map(ToString::to_string).collect();
    insta::assert_snapshot!(format!(
        "TagKind: {}\nTagsStatus: {}",
        kinds.join(" "),
        status.join(" ")
    ));
}
