//! 登录、账号与封面缩略图的契约类型（ADR-006 `login.*`、`cover.*`；P4 清单第 1 项，P4-01）。

use serde::{Deserialize, Serialize};

use crate::content::code_enum;
use crate::ids::LoginId;

/// 登录状态（`login.status`）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AuthStatus {
    /// 是否已登录
    pub logged_in: bool,
    /// uid
    pub uid: Option<u64>,
    /// 用户名
    pub uname: Option<String>,
    /// 头像地址
    pub face: Option<String>,
    /// 是否为有效的大会员
    pub vip: bool,
}

/// 扫码登录的开始（`login.qr.start`）。二维码图片由前端用 `url` 渲染。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct QrStart {
    /// 登录尝试 ID（事件的 `scope.login_id`）
    pub login_id: LoginId,
    /// 二维码内容
    pub url: String,
}

/// 短信已发送（`login.sms.send`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SmsSent {
    /// 登录时回传
    pub sms_ticket: String,
    /// 多少秒后可以重发（2.x 写死 60 秒）
    pub resend_after_secs: u32,
}

/// 极验参数（`login.captcha.start`，L04）。geetest 由前端渲染（ADR-006）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Captcha {
    /// 登录流程的 token
    pub token: String,
    /// geetest 的 gt
    pub gt: String,
    /// geetest 的 challenge
    pub challenge: String,
}

/// geetest 完成后的结果（前端回传）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GeetestResult {
    /// validate
    pub validate: String,
    /// seccode
    pub seccode: String,
}

code_enum! {
    /// 封面缩略图的尺寸档位（`cover.thumbnail`）。只分几档，避免同一张图存出很多尺寸。
    SizeClass {
        /// 列表缩略图
        Small => "small",
        /// 卡片
        Medium => "medium",
        /// 大图
        Large => "large",
        /// 海报：放进 3:4 的框里，不裁剪（媒体库的海报墙；横版封面也完整显示）
        Poster => "poster",
        /// 原图，不缩放、不裁剪（查看封面用）
        Original => "original",
    }
}

code_enum! {
    /// 账号侧列表中一项的种类（`account.folders`）。
    FolderKind {
        /// 自己创建的收藏夹
        Favorites => "favorites",
        /// 订阅的别人的收藏夹
        CollectedFavorites => "collected_favorites",
        /// 订阅的合集
        Season => "season",
    }
}

code_enum! {
    /// 追番列表的两类（`account.follows`）。
    FollowKind {
        /// 追番（番剧、国创）
        Bangumi => "bangumi",
        /// 追剧（电影、电视剧、纪录片、综艺等）
        Cinema => "cinema",
    }
}

/// 登录账号追的一部番剧或影视（`account.follows`；只读本人数据，ADR-000 R6）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FollowEntry {
    /// 季的 ID（ssid）
    pub season_id: u64,
    /// 标题
    pub title: String,
    /// 类型的名称（接口原文，例如"番剧""电影"）
    pub season_type: String,
    /// 更新到哪一集（接口原文，例如"全 12 话"）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    /// 看到哪里（接口原文）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<String>,
    /// 封面地址
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// 解析用的链接
    pub url: String,
}

/// 追番列表的一页（`account.follows`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FollowPage {
    /// 这一页的内容
    pub entries: Vec<FollowEntry>,
    /// 页码，从 1 开始
    pub page: u32,
    /// 总数
    pub total: u64,
    /// 后面还有没有
    pub has_more: bool,
}

/// 登录账号自己的收藏夹与订阅（`account.folders`；只读本人数据，ADR-000 R6）。
/// 每一项给出可以直接解析的链接，界面点开后走普通的解析流程。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FolderEntry {
    /// 种类
    pub kind: FolderKind,
    /// 收藏夹或合集的 ID
    pub id: u64,
    /// 标题
    pub title: String,
    /// 内容数
    pub media_count: u64,
    /// 封面地址（接口给出时）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// 创建者（订阅的收藏夹与合集）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// 解析用的链接
    pub url: String,
}
