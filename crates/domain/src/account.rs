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
    /// 封面缩略图的尺寸档位（`cover.thumbnail`）。只分三档，避免同一张图存出很多尺寸。
    SizeClass {
        /// 列表缩略图
        Small => "small",
        /// 卡片
        Medium => "medium",
        /// 大图
        Large => "large",
    }
}
