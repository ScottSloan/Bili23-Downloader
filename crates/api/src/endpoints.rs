//! 接口目录（ADR-000 执行方式 1；R5 §2、§5）。
//!
//! **所有端点只能定义在本文件中**：`cargo xtask check-endpoints` 会扫描 `bili23-api` 的源码，
//! 本文件以外出现的 B 站主机字面量一律报错。编号沿用 R5（P01、S01……），新增端点的 PR 必须写明来源，
//! 并确认属于 Web 端接口（`web_evidence` 必填）。
//!
//! 每条登记都要有录制（`fixture`），暂时录不到的标 [`Fixture::Pending`] 并写明理由；
//! 由本模块的测试 `every_endpoint_has_fixture` 检查。

use crate::net::request::{Method, ResponseKind};

/// 鉴权要求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    /// 不需要登录
    None,
    /// 登录后结果更全
    Optional,
    /// 必须登录
    Required,
    /// 必须登录且已购
    Purchased,
}

/// 签名方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signing {
    /// 不签名
    None,
    /// wbi 签名（`crate::wbi`）
    Wbi,
    /// `GenWebTicket` 的 HMAC（`crate::risk::ticket`）
    Hmac,
}

/// 录制状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixture {
    /// `fixtures/api/<身份>/` 下有对应目录（目录名由主机与路径推出）
    Recorded,
    /// 还没有录制，写明理由
    Pending(&'static str),
    /// 不适合录制（例如由服务端下发、每次都不同的地址），写明理由
    NotApplicable(&'static str),
}

/// 主机的匹配方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// 精确主机名
    Exact(&'static str),
    /// 以该后缀结尾的主机（例如 `.hdslb.com`），用于服务端下发的地址
    Suffix(&'static str),
}

impl Host {
    /// 主机名是否匹配。
    pub fn matches(self, host: &str) -> bool {
        match self {
            Self::Exact(h) => host.eq_ignore_ascii_case(h),
            Self::Suffix(s) => {
                let host = host.to_ascii_lowercase();
                host.ends_with(s) || host == s.trim_start_matches('.')
            }
        }
    }
}

/// 路径的匹配方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// 精确路径
    Exact(&'static str),
    /// 以该前缀开头（短链、活动页、服务端下发的地址）
    Prefix(&'static str),
}

impl Path {
    /// 路径是否匹配。
    pub fn matches(self, path: &str) -> bool {
        match self {
            Self::Exact(p) => path == p,
            Self::Prefix(p) => path.starts_with(p),
        }
    }

    /// 登记的路径文本。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exact(p) | Self::Prefix(p) => p,
        }
    }
}

/// 一条接口登记。
#[derive(Debug, Clone, Copy)]
pub struct Endpoint {
    /// 编号（沿用 R5）
    pub id: &'static str,
    /// 主机
    pub host: Host,
    /// 路径
    pub path: Path,
    /// 方法
    pub method: Method,
    /// 期望的响应形式
    pub response: ResponseKind,
    /// 用途
    pub purpose: &'static str,
    /// 鉴权
    pub auth: Auth,
    /// 签名
    pub signing: Signing,
    /// 属于 Web 端的依据（必填，ADR-000）
    pub web_evidence: &'static str,
    /// 是否访问他人的数据（R6）。为 `true` 时 `web_evidence` 中必须说明访问的是公开数据
    pub others_data: bool,
    /// 2.x 的出处（文件:行号，相对 2.x 的 `src/`）
    pub source_2x: &'static str,
    /// 录制
    pub fixture: Fixture,
}

impl Endpoint {
    /// 固定主机与精确路径时的完整地址（不含 query）。
    ///
    /// # Panics
    ///
    /// 主机或路径不是固定值时 panic（这类端点要用 `ApiRequest::with_url` 传入具体地址）；
    /// 这是编程错误，由各端点的单元测试覆盖。
    pub fn url(&self) -> String {
        match (self.host, self.path) {
            (Host::Exact(h), Path::Exact(p)) => format!("https://{h}{p}"),
            _ => panic!("端点 {} 没有固定地址", self.id),
        }
    }

    /// 地址是否属于本端点。
    pub fn matches_url(&self, url: &url::Url) -> bool {
        url.host_str().is_some_and(|h| self.host.matches(h)) && self.path.matches(url.path())
    }
}

/// 允许跟随的跳转目标主机（R5 §6.2 第 5 项：短链只跟随站内跳转）。
pub const REDIRECT_ALLOWED: [Host; 4] = [
    Host::Suffix(".bilibili.com"),
    Host::Exact("b23.tv"),
    Host::Exact("bili2233.cn"),
    Host::Suffix(".hdslb.com"),
];

/// Cookie 的作用域（2.x `util/network/request.py:303-311` 以 `.bilibili.com` 写入全部 Cookie）。
pub const COOKIE_DOMAIN: Host = Host::Suffix(".bilibili.com");

/// 公共的 Referer（2.x `util/network/request.py:448-466`）。
pub const REFERER: &str = "https://www.bilibili.com/";

/// 登录接口的 `go_url` 参数（2.x `auth/qrcode.py:85`、`auth/sms.py:90`）。
pub const GO_URL: &str = "https://www.bilibili.com/";

// 条目网页地址的前缀（2.x 各 episode parser 拼接的 `url` 字段）。只用于展示与"在浏览器中打开"，不发请求。
/// 图床：`IMAGE_ROOT + "bfs/…"`，`*.biliimg.com` 的封面换成同一路径的这个地址
pub const IMAGE_ROOT: &str = "https://i0.hdslb.com/";
/// 投稿：`VIDEO_PAGE + bvid`，分P再加 `?p=N`（2.x `episode/video.py:57,96`）
pub const VIDEO_PAGE: &str = "https://www.bilibili.com/video/";
/// 番剧：`BANGUMI_EP_PAGE + ep_id`
pub const BANGUMI_EP_PAGE: &str = "https://www.bilibili.com/bangumi/play/ep";
/// 番剧的一季：`BANGUMI_SS_PAGE + season_id`
pub const BANGUMI_SS_PAGE: &str = "https://www.bilibili.com/bangumi/play/ss";
/// 课堂：`CHEESE_PAGE + ep_id`（2.x `episode/cheese.py:69`）
pub const CHEESE_PAGE: &str = "https://www.bilibili.com/cheese/play/";
/// 音频：`AUDIO_PAGE + sid`（2.x `episode/audio.py:48`）
pub const AUDIO_PAGE: &str = "https://www.bilibili.com/audio/au";
/// 会员购课程：`LESSON_PAGE + "?courseId=…&lessonId=…&itemId=…"`（2.x `episode/lesson.py:127-132`）
pub const LESSON_PAGE: &str = "https://mall.bilibili.com/lesson/play";
/// 个人空间页（收藏夹 `{mid}/favlist?fid=`、合集 `{mid}/lists/{id}?type=season` 的链接前缀；`account.folders` 用）
pub const SPACE_PAGE: &str = "https://space.bilibili.com/";

const API: &str = "api.bilibili.com";
const WWW: &str = "www.bilibili.com";
const PASSPORT: &str = "passport.bilibili.com";
const MALL: &str = "mall.bilibili.com";

macro_rules! endpoint {
    ($name:ident, $id:literal, $host:expr, $path:expr, $method:ident, $resp:ident, $purpose:literal,
     auth = $auth:ident, signing = $sign:ident, web = $web:literal, others = $others:literal,
     src = $src:literal, fixture = $fix:expr) => {
        #[doc = concat!($id, "：", $purpose)]
        pub const $name: Endpoint = Endpoint {
            id: $id,
            host: $host,
            path: $path,
            method: Method::$method,
            response: ResponseKind::$resp,
            purpose: $purpose,
            auth: Auth::$auth,
            signing: Signing::$sign,
            web_evidence: $web,
            others_data: $others,
            source_2x: $src,
            fixture: $fix,
        };
    };
}

use Fixture::{NotApplicable, Pending, Recorded};
use Host::{Exact, Suffix};
use Path::{Exact as P, Prefix};

// ---- 第 1 组：解析 ----
endpoint!(
    VIEW,
    "P01",
    Exact(API),
    P("/x/web-interface/wbi/view"),
    Get,
    Json,
    "投稿详情：分P、合集、互动标记、跳转",
    auth = Optional,
    signing = Wbi,
    web = "路径含 wbi / web-interface",
    others = true,
    src = "parse/parser/video.py:279",
    fixture = Recorded
);
endpoint!(
    STEIN_EDGE,
    "P02",
    Exact(API),
    P("/x/stein/edgeinfo_v2"),
    Get,
    Json,
    "互动视频：节点标题与选项",
    auth = Optional,
    signing = Wbi,
    web = "Web 播放器的互动视频接口（wbi 签名）",
    others = true,
    src = "parse/parser/video.py:154",
    fixture = Recorded
);
endpoint!(
    PGC_REVIEW_USER,
    "P03",
    Exact(API),
    P("/pgc/review/user"),
    Get,
    Json,
    "md 号换 season_id",
    auth = None,
    signing = None,
    web = "Web 番剧详情页使用",
    others = false,
    src = "parse/parser/bangumi.py:27",
    fixture = Recorded
);
endpoint!(
    PGC_SEASON,
    "P04",
    Exact(API),
    P("/pgc/view/web/season"),
    Get,
    Json,
    "番剧季信息",
    auth = Optional,
    signing = None,
    web = "路径含 web",
    others = false,
    src = "parse/parser/bangumi.py:57",
    fixture = Recorded
);
endpoint!(
    PUGV_SEASON,
    "P05",
    Exact(API),
    P("/pugv/view/web/season/v2"),
    Get,
    Json,
    "课堂季信息",
    auth = Optional,
    signing = None,
    web = "路径含 web",
    others = false,
    src = "parse/parser/cheese.py:38",
    fixture = Recorded
);
endpoint!(
    LESSON_DETAIL,
    "P06",
    Exact(MALL),
    P("/mall-search-items/items/course/h5/detail"),
    Post,
    Json,
    "会员购课程详情",
    auth = Purchased,
    signing = None,
    web = "会员购网页 mall.bilibili.com/lesson/play 使用（H5 网页接口，R5 §6.2 第 1 项，待补录成功样例留证）",
    others = false,
    src = "parse/parser/lesson.py:90",
    fixture = Recorded
);
endpoint!(
    AUDIO_SONG,
    "P07",
    Exact(WWW),
    P("/audio/music-service-c/web/song/info"),
    Get,
    Json,
    "音频单曲",
    auth = None,
    signing = None,
    web = "Web 音频页的子服务",
    others = true,
    src = "parse/parser/audio.py:47",
    fixture = Recorded
);
endpoint!(
    AUDIO_MENU,
    "P08",
    Exact(WWW),
    P("/audio/music-service-c/web/menu/info"),
    Get,
    Json,
    "歌单标题",
    auth = None,
    signing = None,
    web = "Web 音频页的子服务",
    others = true,
    src = "parse/parser/audio.py:61",
    fixture = Recorded
);
endpoint!(
    AUDIO_MENU_SONGS,
    "P09",
    Exact(WWW),
    P("/audio/music-service-c/web/song/of-menu"),
    Get,
    Json,
    "歌单曲目",
    auth = None,
    signing = None,
    web = "Web 音频页的子服务",
    others = true,
    src = "parse/parser/audio.py:77",
    fixture = Recorded
);
endpoint!(
    FAV_RESOURCES,
    "P10",
    Exact(API),
    P("/x/v3/fav/resource/list"),
    Get,
    Json,
    "收藏夹内容；无封面时取第一条的封面",
    auth = Optional,
    signing = None,
    web = "参数 platform=web；他人收藏夹只能访问公开的（私密收藏夹服务端拒绝）",
    others = true,
    src = "parse/parser/favlist.py:53",
    fixture = Recorded
);
endpoint!(
    FAV_CREATED,
    "P11",
    Exact(API),
    P("/x/v3/fav/folder/created/list-all"),
    Get,
    Json,
    "本人创建的收藏夹列表",
    auth = Required,
    signing = None,
    web = "Web 个人空间使用；只查询本人 uid",
    others = false,
    src = "parse/parser/favorite.py:38",
    fixture = Pending("账号侧列表，P5 随界面录制")
);
endpoint!(
    FAV_COLLECTED,
    "P12",
    Exact(API),
    P("/x/v3/fav/folder/collected/list"),
    Get,
    Json,
    "本人订阅的合集",
    auth = Required,
    signing = None,
    web = "参数 platform=web；只查询本人 uid",
    others = false,
    src = "parse/parser/favorite.py:55",
    fixture = Pending("账号侧列表，P5 随界面录制")
);
endpoint!(
    BANGUMI_FOLLOW,
    "P13",
    Exact(API),
    P("/x/space/bangumi/follow/list"),
    Get,
    Json,
    "本人追番追剧",
    auth = Required,
    signing = Wbi,
    web = "Web 个人空间使用；只查询本人 uid",
    others = false,
    src = "parse/parser/favorite.py:74",
    fixture = Pending("账号侧列表，P5 随界面录制")
);
endpoint!(
    FAV_FOLDER_INFO,
    "P14",
    Exact(API),
    P("/x/v3/fav/folder/info"),
    Get,
    Json,
    "收藏夹封面",
    auth = Optional,
    signing = None,
    web = "Web 收藏夹页使用",
    others = true,
    src = "download/cover/query_worker.py:200-205",
    fixture = Pending("P2 第 10 项补录")
);
endpoint!(
    HISTORY,
    "P15",
    Exact(API),
    P("/x/web-interface/history/search"),
    Get,
    Json,
    "历史记录",
    auth = Required,
    signing = None,
    web = "路径含 web-interface；只访问本人数据",
    others = false,
    src = "parse/parser/history.py:46",
    fixture = Recorded
);
endpoint!(
    WATCH_LATER,
    "P16",
    Exact(API),
    P("/x/v2/history/toview/web"),
    Get,
    Json,
    "稍后再看",
    auth = Required,
    signing = Wbi,
    web = "路径含 web；只访问本人数据",
    others = false,
    src = "parse/parser/watch_later.py:44",
    fixture = Recorded
);
endpoint!(
    SERIES_META,
    "P17",
    Exact(API),
    P("/x/series/series"),
    Get,
    Json,
    "系列 meta；sid 是否为系列的探针",
    auth = None,
    signing = None,
    web = "Web 个人空间使用；公开数据",
    others = true,
    src = "parse/parser/list.py:179",
    fixture = Recorded
);
endpoint!(
    SEASON_ARCHIVES,
    "P18",
    Exact(API),
    P("/x/polymer/web-space/seasons_archives_list"),
    Get,
    Json,
    "合集稿件列表",
    auth = None,
    signing = None,
    web = "路径含 web-space；公开数据",
    others = true,
    src = "parse/parser/list.py:201",
    fixture = Recorded
);
endpoint!(
    SERIES_ARCHIVES,
    "P19",
    Exact(API),
    P("/x/series/archives"),
    Get,
    Json,
    "系列稿件列表",
    auth = None,
    signing = None,
    web = "Web 个人空间使用；公开数据",
    others = true,
    src = "parse/parser/list.py:224",
    fixture = Recorded
);
endpoint!(
    POPULAR_WEEKLY,
    "P20",
    Exact(API),
    P("/x/web-interface/popular/series/one"),
    Get,
    Json,
    "每周必看",
    auth = None,
    signing = Wbi,
    web = "路径含 web-interface",
    others = false,
    src = "parse/parser/popular.py:31",
    fixture = Recorded
);
endpoint!(
    SPACE_ARCS,
    "P21",
    Exact(API),
    P("/x/space/wbi/arc/search"),
    Get,
    Json,
    "UP 主投稿列表",
    auth = None,
    signing = Wbi,
    web = "路径含 wbi，参数 platform=web；公开投稿",
    others = true,
    src = "parse/parser/space.py:63",
    fixture = Recorded
);
endpoint!(
    USER_CARD,
    "P22",
    Exact(API),
    P("/x/web-interface/card"),
    Get,
    Json,
    "UP 主用户名",
    auth = None,
    signing = None,
    web = "路径含 web-interface；公开名片",
    others = true,
    src = "parse/parser/space.py:80",
    fixture = Recorded
);
endpoint!(
    SHORT_LINK,
    "P23",
    Exact("b23.tv"),
    Prefix("/"),
    Get,
    RedirectUrl,
    "短链展开（只跟随站内跳转）",
    auth = None,
    signing = None,
    web = "Web 分享短链",
    others = false,
    src = "parse/parser/b23.py:11",
    fixture = Recorded
);
endpoint!(
    SHORT_LINK_ALT,
    "P23b",
    Exact("bili2233.cn"),
    Prefix("/"),
    Get,
    RedirectUrl,
    "短链展开（备用域名）",
    auth = None,
    signing = None,
    web = "Web 分享短链的备用域名（2.x url_pattern.py:20）",
    others = false,
    src = "util/common/data/url_pattern.py:20",
    fixture = Pending("与 P23 同一服务，P0 只录了 b23.tv")
);
endpoint!(
    FESTIVAL,
    "P24",
    Exact(WWW),
    Prefix("/festival/"),
    Get,
    Text,
    "活动页，从 __INITIAL_STATE__ 提取 BV 号",
    auth = None,
    signing = None,
    web = "Web 页面本身",
    others = false,
    src = "parse/parser/festival.py:22",
    fixture = Recorded
);

// ---- 第 2 组：取流 ----
endpoint!(
    PLAYURL_UGC,
    "S01",
    Exact(API),
    P("/x/player/wbi/playurl"),
    Get,
    Json,
    "投稿取流",
    auth = Optional,
    signing = Wbi,
    web = "Web 播放器接口（wbi）",
    others = false,
    src = "parse/parser/base.py:31,143-155",
    fixture = Recorded
);
endpoint!(
    PLAYURL_PGC,
    "S02",
    Exact(API),
    P("/pgc/player/web/playurl"),
    Get,
    Json,
    "番剧取流",
    auth = Optional,
    signing = None,
    web = "路径含 web；fnval 与 v2 路径待核实（R5 §6.2 第 3 项）",
    others = false,
    src = "download/downloader/parse_worker.py:194",
    fixture = Recorded
);
endpoint!(
    PLAYURL_PUGV,
    "S03",
    Exact(API),
    P("/pugv/player/web/playurl"),
    Get,
    Json,
    "课堂取流",
    auth = Purchased,
    signing = None,
    web = "路径含 web",
    others = false,
    src = "download/downloader/parse_worker.py:214",
    fixture = Recorded
);
endpoint!(
    PLAYURL_AUDIO,
    "S04",
    Exact(WWW),
    P("/audio/music-service-c/web/url"),
    Get,
    Json,
    "音频取流",
    auth = None,
    signing = None,
    web = "Web 音频页的子服务",
    others = false,
    src = "download/downloader/parse_worker.py:245",
    fixture = Recorded
);
endpoint!(
    PLAYURL_LESSON,
    "S05",
    Exact(MALL),
    P("/mall-search-items/items/course/section/play/detail"),
    Post,
    Json,
    "会员购课程小节的 mp4 直链",
    auth = Purchased,
    signing = None,
    web = "会员购网页接口（待补录留证，R5 §6.2 第 1 项）",
    others = false,
    src = "parse/parser/lesson.py:15",
    fixture = Pending("需要已购或免费的会员购课程（P2 清单 U1）")
);

// ---- 第 3 组：CDN 与探测（下载器使用，P3） ----
endpoint!(
    CDN,
    "C01",
    Suffix(".bilivideo.com"),
    Prefix("/"),
    Get,
    Bytes,
    "CDN 探测与分片下载（地址由 playurl 下发）",
    auth = None,
    signing = None,
    web = "与 Web 播放器同一套 CDN",
    others = false,
    src = "util/network/download_url.py:256-278",
    fixture = NotApplicable("地址由服务端下发且带时效签名")
);
/// CDN 主机名黑名单（子串匹配，只匹配主机名；2.x `util/network/cdn.py:127-143`）：PCDN、MCDN 与已知的 P2P 节点。
pub const CDN_HOST_BLACKLIST: [&str; 7] = [
    "mcdn",
    "pcdn",
    "szbdyd.com",
    "mountaintoys.cn",
    // 挂在 upos- 前缀下的 P2P 节点：不响应 HEAD，直连 GET 断开（2.x `cdn.py:132-135`）
    "upos-sz-mirror14b.bilivideo.com",
    // bilibili-accelerator 的 P2P 实测名单，预防性收录（2.x `cdn.py:136-139`）
    "nexusedgeio.com",
    "ahdohpiechei.com",
];

/// CDN 镜像（改写目标）：前 8 个是 2.x 原先的国内列表（华为 3 个、腾讯 3 个、阿里 2 个，`util/common/config.py:255-288`），
/// 后 2 个是原先的海外列表（`config.py:300-309`），都属于 C01。2.x #569（`7637ac8e`）取消地区选择，两份合并为一份
/// `cdn_server_list`，顺序为"国内在前、海外在后"，与这里一致。Akamai 作为改写目标一律 403，不在列表中
/// （它下发的原始地址照常可用，`config.py:254-275`）。
pub const CDN_MIRRORS: [&str; 10] = [
    "upos-sz-mirror08c.bilivideo.com",
    "upos-sz-mirrorhw.bilivideo.com",
    "upos-sz-mirrorhwb.bilivideo.com",
    "upos-sz-mirrorcos.bilivideo.com",
    "upos-sz-mirrorcosb.bilivideo.com",
    "upos-sz-mirrorcoso1.bilivideo.com",
    "upos-sz-mirrorali.bilivideo.com",
    "upos-sz-mirroralib.bilivideo.com",
    "upos-sz-mirroraliov.bilivideo.com",
    "upos-sz-mirrorcosov.bilivideo.com",
];

endpoint!(
    ZONE,
    "C04",
    Exact(API),
    P("/x/web-interface/zone"),
    Get,
    Json,
    "出口地区；代理测试（3.x 不做地区检测：2.x #569 已取消）",
    auth = None,
    signing = None,
    web = "路径含 web-interface",
    others = false,
    src = "util/network/area.py:13,75",
    fixture = Pending("未使用：2.x #569 取消了地区检测，留作代理测试的候选")
);

// ---- 第 4 组：附加内容 ----
endpoint!(
    DANMAKU_SEG,
    "D01",
    Exact(API),
    P("/x/v2/dm/wbi/web/seg.so"),
    Get,
    Bytes,
    "弹幕分段（protobuf）",
    auth = Optional,
    signing = Wbi,
    web = "路径含 wbi / web",
    others = false,
    src = "parse/additional/danmaku.py:111",
    fixture = Recorded
);
endpoint!(
    PLAYER_V2,
    "D02",
    Exact(API),
    P("/x/player/wbi/v2"),
    Get,
    Json,
    "播放器信息：字幕、章节、互动视频 graph_version",
    auth = Optional,
    signing = Wbi,
    web = "Web 播放器接口（wbi）",
    others = false,
    src = "parse/additional/player.py:26",
    fixture = Recorded
);
endpoint!(
    SUBTITLE_FILE,
    "D03",
    Suffix(".hdslb.com"),
    Prefix("/bfs/"),
    Get,
    Json,
    "字幕 JSON（地址由 D02 下发）",
    auth = None,
    signing = None,
    web = "Web 播放器加载的字幕文件",
    others = false,
    src = "parse/additional/subtitles.py:179,194",
    fixture = Recorded
);
endpoint!(
    IMAGE,
    "D04",
    Suffix(".hdslb.com"),
    Prefix("/bfs/"),
    Get,
    Bytes,
    "图片（封面、海报、头像）",
    auth = None,
    signing = None,
    web = "Web 页面使用的 BFS 图床",
    others = false,
    src = "parse/additional/cover.py:30-32",
    fixture = NotApplicable("图片字节不入库（体积与版权）")
);
endpoint!(
    VIDEO_TAGS,
    "D05",
    Exact(API),
    P("/x/web-interface/view/detail/tag"),
    Get,
    Json,
    "视频标签",
    auth = None,
    signing = None,
    web = "路径含 web-interface",
    others = false,
    src = "parse/additional/metadata.py:96",
    fixture = Pending("P3 随元数据一起录制")
);

// ---- 第 5 组：登录与账号 ----
endpoint!(
    NAV,
    "L01",
    Exact(API),
    P("/x/web-interface/nav"),
    Get,
    Json,
    "登录态、用户信息、wbi 密钥",
    auth = Optional,
    signing = None,
    web = "路径含 web-interface",
    others = false,
    src = "auth/user.py:46",
    fixture = Recorded
);
endpoint!(
    QR_GENERATE,
    "L02",
    Exact(PASSPORT),
    P("/x/passport-login/web/qrcode/generate"),
    Get,
    Json,
    "生成登录二维码",
    auth = None,
    signing = None,
    web = "Web 登录体系（source=main-fe-header）",
    others = false,
    src = "auth/qrcode.py:89",
    fixture = NotApplicable("登录流程只用模拟服务器测试（P2 清单 Q12）")
);
endpoint!(
    QR_POLL,
    "L03",
    Exact(PASSPORT),
    P("/x/passport-login/web/qrcode/poll"),
    Get,
    Json,
    "轮询扫码状态",
    auth = None,
    signing = None,
    web = "Web 登录体系",
    others = false,
    src = "auth/qrcode.py:116",
    fixture = NotApplicable("登录流程只用模拟服务器测试（P2 清单 Q12）")
);
endpoint!(
    CAPTCHA,
    "L04",
    Exact(PASSPORT),
    P("/x/passport-login/captcha"),
    Get,
    Json,
    "获取极验参数",
    auth = None,
    signing = None,
    web = "Web 登录体系（source=main-fe-header）",
    others = false,
    src = "auth/captcha.py:58",
    fixture = NotApplicable("登录流程只用模拟服务器测试（P2 清单 Q12）")
);
endpoint!(
    SMS_SEND,
    "L05",
    Exact(PASSPORT),
    P("/x/passport-login/web/sms/send"),
    Post,
    Json,
    "发送短信验证码",
    auth = None,
    signing = None,
    web = "Web 登录体系",
    others = false,
    src = "auth/sms.py:59",
    fixture = NotApplicable("会触发短信，不录制")
);
endpoint!(
    SMS_LOGIN,
    "L06",
    Exact(PASSPORT),
    P("/x/passport-login/web/login/sms"),
    Post,
    Json,
    "短信登录",
    auth = None,
    signing = None,
    web = "Web 登录体系",
    others = false,
    src = "auth/sms.py:94",
    fixture = NotApplicable("会改变账号状态，不录制")
);
endpoint!(
    LOGOUT,
    "L07",
    Exact(PASSPORT),
    P("/login/exit/v2"),
    Post,
    Json,
    "退出登录",
    auth = Required,
    signing = None,
    web = "Web 登录体系",
    others = false,
    src = "auth/user.py:156",
    fixture = NotApplicable("会作废测试账号的凭据，永不真实调用（P2 清单 F7）")
);

// ---- 第 6 组：风控激活 ----
endpoint!(
    FINGER_SPI,
    "R01",
    Exact(API),
    P("/x/frontend/finger/spi"),
    Get,
    Json,
    "获取 buvid3 / buvid4",
    auth = None,
    signing = None,
    web = "Web 首页 JS 调用",
    others = false,
    src = "auth/cookie.py:32",
    fixture = Recorded
);
endpoint!(
    GEN_WEB_TICKET,
    "R02",
    Exact(API),
    P("/bapis/bilibili.api.ticket.v1.Ticket/GenWebTicket"),
    Post,
    Json,
    "获取 bili_ticket",
    auth = Optional,
    signing = Hmac,
    web = "接口名即 GenWebTicket（Web 端）",
    others = false,
    src = "auth/cookie.py:163",
    fixture = Recorded
);
endpoint!(
    EX_CLIMB_WUZHI,
    "R03",
    Exact(API),
    P("/x/internal/gaia-gateway/ExClimbWuzhi"),
    Post,
    Json,
    "激活 buvid3",
    auth = Optional,
    signing = None,
    web = "Web 首页 JS 调用",
    others = false,
    src = "auth/cookie.py:215-222",
    fixture = Recorded
);

/// 全部登记的端点（顺序与 R5 一致）。U01（verhub 更新检查）不属于 B 站接口，不在 `bili23-api` 中。
pub const ALL: &[Endpoint] = &[
    VIEW,
    STEIN_EDGE,
    PGC_REVIEW_USER,
    PGC_SEASON,
    PUGV_SEASON,
    LESSON_DETAIL,
    AUDIO_SONG,
    AUDIO_MENU,
    AUDIO_MENU_SONGS,
    FAV_RESOURCES,
    FAV_CREATED,
    FAV_COLLECTED,
    BANGUMI_FOLLOW,
    FAV_FOLDER_INFO,
    HISTORY,
    WATCH_LATER,
    SERIES_META,
    SEASON_ARCHIVES,
    SERIES_ARCHIVES,
    POPULAR_WEEKLY,
    SPACE_ARCS,
    USER_CARD,
    SHORT_LINK,
    SHORT_LINK_ALT,
    FESTIVAL,
    PLAYURL_UGC,
    PLAYURL_PGC,
    PLAYURL_PUGV,
    PLAYURL_AUDIO,
    PLAYURL_LESSON,
    CDN,
    ZONE,
    DANMAKU_SEG,
    PLAYER_V2,
    SUBTITLE_FILE,
    IMAGE,
    VIDEO_TAGS,
    NAV,
    QR_GENERATE,
    QR_POLL,
    CAPTCHA,
    SMS_SEND,
    SMS_LOGIN,
    LOGOUT,
    FINGER_SPI,
    GEN_WEB_TICKET,
    EX_CLIMB_WUZHI,
];

/// 按编号查找。
pub fn by_id(id: &str) -> Option<&'static Endpoint> {
    ALL.iter().find(|e| e.id == id)
}

/// 跳转目标是否允许跟随。
pub fn redirect_allowed(host: &str) -> bool {
    REDIRECT_ALLOWED.iter().any(|h| h.matches(host))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// 录制目录名：主机 + 路径，`/` 换成 `__`（golden-export `net.py:68-71`）。
    fn slug(host: &str, path: &str) -> String {
        format!("{host}{path}").trim_matches('/').replace('/', "__")
    }

    fn fixture_dirs() -> Vec<String> {
        let root = bili23_testkit::fixtures_root().join("api");
        let mut out = Vec::new();
        for identity in ["anon", "normal", "vip"] {
            if let Ok(rd) = std::fs::read_dir(root.join(identity)) {
                for e in rd.flatten() {
                    out.push(e.file_name().to_string_lossy().into_owned());
                }
            }
        }
        out
    }

    #[test]
    fn ids_are_unique_and_evidence_filled() {
        let mut seen = HashSet::new();
        for e in ALL {
            assert!(seen.insert(e.id), "重复编号 {}", e.id);
            assert!(!e.web_evidence.is_empty(), "{} 缺少 Web 端依据", e.id);
            assert!(!e.source_2x.is_empty(), "{} 缺少 2.x 出处", e.id);
            if let Fixture::Pending(r) | Fixture::NotApplicable(r) = e.fixture {
                assert!(!r.is_empty(), "{} 缺少理由", e.id);
            }
        }
        assert_eq!(by_id("P01").map(|e| e.id), Some("P01"));
        assert!(by_id("X99").is_none());
    }

    #[test]
    fn every_endpoint_has_fixture() {
        bili23_testkit::require_fixtures!("api");
        let dirs = fixture_dirs();
        for e in ALL {
            if e.fixture != Fixture::Recorded {
                continue;
            }
            let found = match (e.host, e.path) {
                (Host::Exact(h), Path::Exact(p)) => dirs.contains(&slug(h, p)),
                (Host::Exact(h), Path::Prefix(p)) => {
                    let pre = slug(h, p);
                    dirs.iter().any(|d| d.starts_with(&pre))
                }
                (Host::Suffix(s), Path::Prefix(p) | Path::Exact(p)) => {
                    let tail = slug("", p);
                    dirs.iter().any(|d| {
                        d.split_once("__").is_some_and(|(host, rest)| {
                            Host::Suffix(s).matches(host) && rest.starts_with(tail.as_str())
                        })
                    })
                }
            };
            assert!(found, "{} 标为已录制，但 fixtures/api 中没有对应目录", e.id);
        }
    }

    #[test]
    fn urls_and_matching() {
        assert_eq!(
            VIEW.url(),
            "https://api.bilibili.com/x/web-interface/wbi/view"
        );
        let u = url::Url::parse("https://b23.tv/BV1GJ411x7h7").unwrap();
        assert!(SHORT_LINK.matches_url(&u));
        assert!(!VIEW.matches_url(&u));
        let img = url::Url::parse("https://i0.hdslb.com/bfs/archive/x.jpg").unwrap();
        assert!(IMAGE.matches_url(&img));
        assert!(redirect_allowed("www.bilibili.com"));
        assert!(redirect_allowed("bilibili.com"));
        assert!(redirect_allowed("B23.TV"));
        assert!(!redirect_allowed("evil.com"));
        assert!(!redirect_allowed("bilibili.com.evil.com"));
        assert_eq!(FESTIVAL.path.as_str(), "/festival/");
    }

    #[test]
    #[should_panic(expected = "没有固定地址")]
    fn prefix_endpoint_has_no_fixed_url() {
        let _ = SHORT_LINK.url();
    }
}
