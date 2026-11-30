//! 附加内容的获取：用真实录制回放（P3 清单第 8 项）。
//!
//! - 弹幕分段与 2.x 黄金样例 `danmaku/real_video_single.anon` 的输入逐字节相同；
//! - 字幕列表与正文与 2.x 黄金样例 `subtitle/real_video_single.normal.*` 的输入相同（字幕需要登录，anon 下为空）；
//! - 章节（`view_points`）取自同一次播放器信息请求。

use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use bili23_api::extras::{ExtrasPlan, ExtrasTarget, fetch};
use bili23_api::net::{ApiClient, CookieStore, Hooks, ProxyMode};
use bili23_api::replay::ReplayTransport;
use bili23_api::risk::RiskManager;
use bili23_domain::ContentKind;
use bili23_testkit::load;

fn client(identity: &str) -> ApiClient {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/api")
        .join(identity);
    let api = ApiClient::new(
        Arc::new(ReplayTransport::open(&root).expect("录制目录")),
        Arc::new(CookieStore::new()),
        ProxyMode::Disabled,
    );
    let risk: Arc<dyn Hooks> = Arc::new(RiskManager::new("Mozilla/5.0"));
    api.set_hooks(risk);
    api
}

fn target(bvid: &str, cid: u64, duration: u64) -> ExtrasTarget {
    ExtrasTarget {
        content: ContentKind::Ugc,
        bvid: bvid.into(),
        cid,
        duration,
        has_description: true,
        ..ExtrasTarget::default()
    }
}

#[tokio::test]
async fn danmaku_and_chapters_anon() {
    bili23_testkit::require_fixtures!("api", "golden/danmaku");
    let plan = ExtrasPlan {
        danmaku: true,
        subtitles: true,
        chapters: true,
        ..ExtrasPlan::default()
    };
    let x = fetch(
        &client("anon"),
        &target("BV1GJ411x7h7", 137_649_199, 213),
        &plan,
    )
    .await
    .unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let golden = load("danmaku")
        .into_iter()
        .find(|c| c.case == "real_video_single.anon")
        .unwrap();
    let want: Vec<Vec<u8>> = golden.input["segments_base64"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            base64::engine::general_purpose::STANDARD
                .decode(s.as_str().unwrap())
                .unwrap()
        })
        .collect();
    assert_eq!(x.danmaku_segments.unwrap(), want);
    // 未登录时没有字幕
    assert!(x.subtitles.is_empty());
    assert_eq!(x.view_points, Some(vec![]));

    let x = fetch(
        &client("anon"),
        &target("BV1HW1MzZERS", 43_986_454_161, 10_344),
        &ExtrasPlan {
            chapters: true,
            ..ExtrasPlan::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(x.view_points.unwrap().len(), 9);
}

#[tokio::test]
async fn subtitles_match_golden_inputs() {
    bili23_testkit::require_fixtures!("api", "golden/subtitle");
    let plan = ExtrasPlan {
        subtitles: true,
        ..ExtrasPlan::default()
    };
    let x = fetch(
        &client("normal"),
        &target("BV1GJ411x7h7", 137_649_199, 213),
        &plan,
    )
    .await
    .unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let golden: Vec<_> = load("subtitle")
        .into_iter()
        .filter(|c| c.case.starts_with("real_video_single.normal."))
        .collect();
    assert_eq!(x.subtitles.len(), golden.len());
    for g in golden {
        let lan = g.input["lan"].as_str().unwrap();
        let got = x.subtitles.iter().find(|s| s.lan == lan).unwrap();
        assert_eq!(got.lan_doc, g.input["lan_doc"].as_str().unwrap(), "{lan}");
        assert_eq!(got.data, g.input["data"], "{lan}");
        assert!(!got.ai);
    }
    // 只要指定的语言
    let only = ExtrasPlan {
        subtitle_languages: Some(vec!["ja".into()]),
        ..plan
    };
    let x = fetch(
        &client("normal"),
        &target("BV1GJ411x7h7", 137_649_199, 213),
        &only,
    )
    .await
    .unwrap();
    assert_eq!(
        x.subtitles
            .iter()
            .map(|s| s.lan.as_str())
            .collect::<Vec<_>>(),
        ["ja"]
    );
}
