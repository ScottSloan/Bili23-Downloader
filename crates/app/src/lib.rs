//! Application Service（ADR-004、ADR-006）：对外只有一个入口 [`App`]。
//!
//! `App` 是可以廉价克隆的句柄（内部是 `Arc`）。用例方法基本都是 `async`；`start`、`subscribe`、`risk_paused`、
//! `paths`、`acquire_engine` 等不需要等待的是同步的（ADR-006 文档核对注记第 5 条）。它把各适配器组合起来：
//! - `bili23-platform`：路径（`paths::resolve`）、凭据库（`secret`）、本地时区（`tz`）；
//! - `bili23-store`：配置（`ConfigStore`）、状态文件（`state`）；
//! - `bili23-api`：网络层、风控、登录、parser、取流；
//! - `bili23-download`：任务库与调度器（[`tasks`]）；
//! - `bili23-library`：媒体库 L1（`library.db`），平台能力由 `bili23-platform` 注入。
//!
//! 前端（CLI、GUI）只依赖本 crate 与 `bili23-domain`（ADR-004 D4）。

// ADR-006 §1：用例方法一律是 async（同一套接口要经 Tauri command、JSON-RPC 暴露），
// 有的方法眼下不需要等待，这是有意的
#![allow(clippy::unused_async, clippy::unused_async_trait_impl)]

pub mod background;
mod bilibili_metadata;
pub mod bundle;
pub mod config_ops;
pub mod cover_cache;
#[cfg(feature = "dev")]
pub mod dev;
pub mod events;
pub mod handoff;
pub mod ids;
pub mod interactive_ops;
pub mod item_states;
pub mod library_meta;
pub mod library_ops;
pub mod library_refresh;
pub mod library_watch;
pub mod logging;
pub mod login;
pub mod mcp;
pub mod media_ops;
pub mod naming_ops;
pub mod naming_rules;
pub mod notices;
pub mod parse_ops;
pub mod persist;
pub mod pipeline;
pub mod selection;
pub mod session;
pub mod system_ops;
pub mod tasks;
pub mod vault;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use bili23_api::net::{
    ApiClient, CookieStore, HttpConfig, HttpTransport, ProxyConfig, Purpose, RiskSignal, Transport,
};
use bili23_api::risk::RiskManager;
use bili23_domain::{CoreError, ErrorCode, Lang, NoticeSeverity, Scope, SessionId};
use bili23_platform::paths::AppPaths;
use bili23_platform::secret::SecretStore;
use bili23_store::Config;
use tokio_util::sync::CancellationToken;

/// 传输层（`AppOptions::transport` 的类型；测试与 `dev` 回放用，不属于契约）。
#[doc(hidden)]
pub use bili23_api::net::Transport as DevTransport;
pub use bili23_domain::{AuthStatus, Captcha, GeetestResult, QrStart, SizeClass, SmsSent};
/// 从文字中找链接的规则（纯函数；宿主只直接依赖本 crate，D4）。
pub mod links {
    pub use bili23_api::parse::flat::search_url;
    pub use bili23_api::url::{auto_link, find_links};
}
/// 命名引擎的数据结构（`naming.*` 用例的参数与返回值；宿主只直接依赖本 crate，D4）
pub use bili23_naming as naming;
/// 内存中的凭据库（测试与 `bili23 dev` 用，不写系统凭据库；不属于契约）。
#[doc(hidden)]
/// 桌面环境的能力（宿主不能直接依赖 platform，ADR-004 D4）
pub use bili23_platform::desktop;
pub use bili23_platform::secret::MemoryStore as MemorySecrets;
pub use events::{Event, EventHub, Filter, Subscription};

/// 启动 core 之前要用的界面语言（CLI 的帮助文本、启动失败的说明）：先看已有的配置，再看系统语言。
/// 只读，不建目录和文件；取不到数据目录时按系统语言。
pub fn startup_language(data_dir: Option<PathBuf>) -> Lang {
    bili23_platform::paths::resolve(data_dir)
        .ok()
        .and_then(|p| {
            bili23_store::ConfigStore::new(&p.config)
                .peek_language()
                .chosen()
        })
        .unwrap_or_else(|| {
            Lang::from_locale(&bili23_platform::locale::system_locale().unwrap_or_default())
        })
}

/// 启动选项。
#[derive(Default)]
pub struct AppOptions {
    /// `--data-dir`（覆盖数据根目录，ADR-002）
    pub data_dir: Option<PathBuf>,
    /// 系统语言（配置里没有指定界面语言时使用；首次运行时决定附加文件限定词的默认值，W4）。留空时取系统设置
    pub locale: String,
    /// 凭据库（测试时传入内存实现；默认使用系统凭据库或便携模式的 DPAPI 文件）
    pub secrets: Option<Arc<dyn SecretStore>>,
    /// 传输层（测试与 `bili23 dev parse --replay` 用；默认按配置建立真实的 HTTP 客户端）
    pub transport: Option<Arc<dyn Transport>>,
    /// 程序名，写进引擎持有者锁的诊断信息（`bili23`、`bili23-gui`、[`handoff::MCP_PROGRAM`]）；空时为 `bili23`
    pub program: String,
    /// 检查更新用的传输层（测试注入；默认按代理配置新建一个不带 B 站 Cookie 的客户端）
    pub update_transport: Option<Arc<dyn Transport>>,
    /// 本次运行使用的手动 HTTP 代理（CLI `--proxy`），只在内存中覆盖配置，不写回配置文件
    pub proxy_override: Option<String>,
    /// 本次运行同时下载的任务数（CLI `--jobs`，1～10），只在内存中覆盖 `download.max_concurrent_tasks`，不写回配置文件
    pub max_concurrent_tasks: Option<u8>,
    /// 媒体库的平台端口（卷识别、回收站、打开文件位置）；测试注入假的回收站，默认用 `bili23-platform` 的实现。
    /// 不属于契约
    #[doc(hidden)]
    pub library_ports: Option<bili23_library::Ports>,
}

impl std::fmt::Debug for AppOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppOptions")
            .field("data_dir", &self.data_dir)
            .field("locale", &self.locale)
            .finish_non_exhaustive()
    }
}

pub(crate) struct Inner {
    pub paths: AppPaths,
    pub config: RwLock<Config>,
    pub api: ApiClient,
    pub risk: Arc<RiskManager>,
    pub events: EventHub,
    pub sessions: RwLock<HashMap<SessionId, Arc<parse_ops::Session>>>,
    /// 会话的显示顺序（标签顺序，W6 恢复时使用）
    pub order: Mutex<Vec<SessionId>>,
    pub vault: Arc<vault::SecretVault>,
    /// 风控提示（P2 清单 Q5）：为真时所有会话的自动翻页、自动展开暂停，用户手动操作成功后清除
    pub risk_paused: AtomicBool,
    /// 通知收件箱（[`notices`]）
    pub notices: notices::Inbox,
    /// 宿主启用了环境检查（[`App::check_environment`]）
    pub environment_checked: AtomicBool,
    /// 宿主启用了条目状态（[`App::track_item_states`]）
    pub item_states: AtomicBool,
    /// 上次得知的账号状态；`None` 表示启动后还没有查过
    pub account: Mutex<Option<bili23_domain::AuthStatus>>,
    pub logins: Mutex<HashMap<bili23_domain::LoginId, login::LoginAttempt>>,
    pub covers: cover_cache::CoverCache,
    pub ops: parse_ops::Ops,
    pub shutdown: CancellationToken,
    pub tasks: tokio_util::task::TaskTracker,
    /// 下载任务服务（第一次使用时启动，见 [`tasks`]；[`App::release_engine`] 之后可以再次启动）
    pub task_service: RwLock<Option<Arc<tasks::TaskService>>>,
    /// 启动、停下任务服务时持有
    pub engine_switch: tokio::sync::Mutex<()>,
    /// 愿意把引擎让给界面（[`App::share_engine`]）
    pub shares_engine: AtomicBool,
    /// 只用于查询的任务库（任务服务没有启动时，P4 清单 Q1）
    pub task_store: tokio::sync::OnceCell<bili23_download::TaskStore>,
    /// 引擎持有者锁（P4 清单 Q1）
    pub engine_lock: Mutex<Option<bili23_platform::lock::EngineLock>>,
    /// 程序名（锁的诊断信息）
    pub program: String,
    /// 系统语言（配置的界面语言为"跟随系统"时使用）
    pub locale: String,
    /// 检查更新用的传输层（测试注入）
    pub update_transport: Option<Arc<dyn Transport>>,
    pub library: bili23_library::Library,
    /// 媒体库或配置有变化：监听要重新核对文件夹（[`library_watch`]）
    pub library_wake: tokio::sync::Notify,
    /// 配置每变化一次加一（[`App::config_changes`]）
    pub config_rev: tokio::sync::watch::Sender<u64>,
    /// 修改命名规则文件时持有（读、改、写是一个整体）
    pub naming_rules: Mutex<()>,
    /// 读写配置文件并替换内存中的配置时持有
    pub config_io: Mutex<()>,
    /// 上次读写 `device.json` 时的内容（[`persist`]）
    pub device_seen: Mutex<persist::Seen>,
    /// 退出时保存会话（[`App::restore_sessions`] 调用过）
    pub owns_sessions: AtomicBool,
    /// 本次运行同时下载的任务数（`AppOptions::max_concurrent_tasks`）
    pub jobs: Option<usize>,
    /// `AppOptions::proxy_override`：(覆盖用的代理, 配置文件中的代理)。后者随 `config.*` 的修改更新
    pub proxy_override: Mutex<Option<(bili23_store::config::Proxy, bili23_store::config::Proxy)>>,
}

/// 对外的唯一入口。
#[derive(Clone)]
pub struct App {
    pub(crate) inner: Arc<Inner>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("paths", &self.inner.paths)
            .finish_non_exhaustive()
    }
}

fn proxy_config(cfg: &Config, password: Option<String>) -> ProxyConfig {
    use bili23_store::config::ProxyMode as M;
    match cfg.network.proxy.mode {
        M::Disabled => ProxyConfig::Disabled,
        M::System => ProxyConfig::System,
        M::Manual => ProxyConfig::Manual {
            url: cfg.network.proxy.url.clone().unwrap_or_default(),
            username: cfg.network.proxy.username.clone(),
            password,
        },
    }
}

/// 代理密码在凭据库中的条目名。
pub const PROXY_SECRET: &str = "proxy";

/// 收到 `-509` / `-799` 之后的降速窗口（P4 清单 Q3）。
pub const THROTTLE_WINDOW: Duration = Duration::from_secs(60);

impl App {
    /// 启动：解析路径、读取（或创建）配置、恢复设备状态与登录凭据、建立 HTTP 客户端。
    /// 不发任何网络请求；风控参数的初始化见 [`App::bootstrap`]。
    ///
    /// # Errors
    ///
    /// 取不到用户目录（`IO_NOT_FOUND`）、配置无效或版本过新（`CFG_*`）、凭据库不可用（`IO_SECRET_UNAVAILABLE`，
    /// 只在需要读凭据时）、HTTP 客户端初始化失败。
    #[allow(clippy::too_many_lines)] // 按顺序组装各适配器
    pub fn start(mut opts: AppOptions) -> Result<Self, CoreError> {
        bili23_media::spawn::configure(bili23_platform::process::hide_window);
        if opts.locale.is_empty() {
            opts.locale = bili23_platform::locale::system_locale().unwrap_or_default();
        }
        let paths = bili23_platform::paths::resolve(opts.data_dir.clone())
            .map_err(|e| CoreError::new(ErrorCode::IoNotFound, e.to_string()))?;
        let store = bili23_store::ConfigStore::new(&paths.config);
        let loaded = store.load_or_init(&opts.locale)?;
        let mut config = loaded.config;
        let mut proxy_override = None;
        if let Some(url) = &opts.proxy_override {
            let p = bili23_store::config::Proxy {
                mode: bili23_store::config::ProxyMode::Manual,
                url: Some(url.clone()),
                username: None,
            };
            // 覆盖之前的代理配置留着：`config.*` 以它为准，临时代理不会被写回文件（P5-28）
            proxy_override = Some((p.clone(), std::mem::replace(&mut config.network.proxy, p)));
            config.validate().map_err(|i| {
                CoreError::new(ErrorCode::ArgInvalid, i.reason)
                    .with("field", "proxy")
                    .with("key", i.key)
            })?;
        }
        let jobs = match opts.max_concurrent_tasks {
            Some(n @ 1..=10) => Some(usize::from(n)),
            Some(n) => {
                return Err(CoreError::new(ErrorCode::ArgInvalid, "jobs out of range")
                    .with("field", "jobs")
                    .with("value", n.to_string()));
            }
            None => None,
        };
        // 非 Windows 平台上收紧配置与数据的权限（P4-03；Windows 上是空操作）
        bili23_platform::perm::harden_dir(&paths.config);
        bili23_platform::perm::harden_file(&store.path());
        bili23_platform::perm::harden_dir(&paths.data);
        let secrets: Arc<dyn SecretStore> = match opts.secrets {
            Some(s) => s,
            None => default_secrets(&paths)?,
        };
        let vault = Arc::new(vault::SecretVault::new(secrets));
        let cookies = Arc::new(CookieStore::new());
        let transport: Arc<dyn Transport> = if let Some(t) = opts.transport {
            t
        } else {
            let password = if config.network.proxy.mode == bili23_store::config::ProxyMode::Manual {
                vault.raw_get(PROXY_SECRET).ok().flatten()
            } else {
                None
            };
            let mut http = HttpConfig::new(
                Purpose::Api,
                proxy_config(&config, password),
                config.network.user_agent.clone(),
            );
            http.http2 = config.network.http2;
            Arc::new(HttpTransport::new(&http)?)
        };
        let api = ApiClient::new(transport, cookies, proxy_mode(&config))
            .with_max_concurrency(usize::from(config.network.api_max_concurrency));
        let tz = bili23_platform::tz::local_time_zone().unwrap_or_else(|fallback| fallback);
        let risk = Arc::new(
            RiskManager::new(config.network.user_agent.clone())
                .with_next_day(move |now| next_local_midnight(now, &tz)),
        );
        api.set_hooks(risk.clone());
        let (library, backup_err) = library_ops::open_library(
            &paths.data,
            opts.library_ports
                .unwrap_or_else(library_ops::platform_ports),
        )?;
        let covers = cover_cache::CoverCache::new(
            paths.cache.join("covers"),
            cover_cache::DEFAULT_CAP_BYTES,
        );
        let inner = Arc::new(Inner {
            paths,
            config: RwLock::new(config),
            api,
            risk,
            events: EventHub::new(),
            sessions: RwLock::new(HashMap::new()),
            order: Mutex::new(Vec::new()),
            vault,
            risk_paused: AtomicBool::new(false),
            notices: notices::Inbox::default(),
            environment_checked: AtomicBool::new(false),
            item_states: AtomicBool::new(false),
            account: Mutex::default(),
            logins: Mutex::new(HashMap::new()),
            covers,
            ops: Mutex::new(HashMap::new()),
            shutdown: CancellationToken::new(),
            tasks: tokio_util::task::TaskTracker::new(),
            task_service: RwLock::new(None),
            engine_switch: tokio::sync::Mutex::new(()),
            shares_engine: AtomicBool::new(false),
            task_store: tokio::sync::OnceCell::new(),
            engine_lock: Mutex::new(None),
            program: if opts.program.is_empty() {
                "bili23".to_owned()
            } else {
                opts.program
            },
            locale: opts.locale.clone(),
            update_transport: opts.update_transport,
            library,
            library_wake: tokio::sync::Notify::new(),
            config_rev: tokio::sync::watch::Sender::new(0),
            naming_rules: Mutex::new(()),
            config_io: Mutex::new(()),
            device_seen: Mutex::default(),
            owns_sessions: AtomicBool::new(false),
            jobs,
            proxy_override: Mutex::new(proxy_override),
        });
        let app = Self { inner };
        if let Some(e) = backup_err {
            // 媒体库的滚动备份失败不阻止启动，发一条 sticky 通知（W8-3）
            let e = e.with("what", "library_backup");
            app.inner.notify(
                NoticeSeverity::Warning,
                e.code,
                e.context,
                Scope::default(),
                Some(notices::GROUP_LIBRARY_BACKUP),
            );
        }
        app.install_risk_sink();
        persist::restore_device(&app);
        Ok(app)
    }

    fn install_risk_sink(&self) {
        let weak = Arc::downgrade(&self.inner);
        self.inner.risk.set_sink(move |sig| {
            let Some(inner) = weak.upgrade() else { return };
            match sig {
                RiskSignal::Blocked { endpoint, code } => {
                    tracing::warn!(endpoint, code = %code, "risk blocked: auto loading and task dispatch paused");
                    if !inner.risk_paused.swap(true, Ordering::SeqCst) {
                        // sticky 通知（ADR-006 §4），解除暂停时撤回（`App::clear_risk`）
                        inner.notify(
                            NoticeSeverity::Warning,
                            *code,
                            serde_json::Map::from_iter([("endpoint".to_owned(), (*endpoint).into())]),
                            Scope::default(),
                            Some(notices::GROUP_RISK),
                        );
                    }
                    // 下载队列停止派发新的取流，运行中的任务照常完成（P4 清单 Q3）
                    App { inner }.apply_hold();
                }
                RiskSignal::Throttled { endpoint } => {
                    tracing::info!(endpoint, "throttled: slowing down api requests");
                    // -509 / -799：60 秒降速窗口，窗口内再次收到则顺延（P4 清单 Q3）
                    inner.api.slow_down(THROTTLE_WINDOW);
                }
            }
        });
    }

    /// 风控参数初始化（spi → GenWebTicket → ExClimbWuzhi，见 `bili23_api::risk`），完成后保存设备状态。
    /// 返回失败的步骤的错误码（失败不阻止后续请求，风控参数在需要时会再次初始化）。
    pub async fn bootstrap(&self) -> Vec<ErrorCode> {
        let r = self.inner.risk.bootstrap(&self.inner.api, false).await;
        persist::save_device(self);
        [r.spi, r.ticket, r.exclimbwuzhi]
            .into_iter()
            .flatten()
            .filter_map(Result::err)
            .collect()
    }

    /// 配置文件中的配置：当前配置去掉本次运行的临时覆盖（`--proxy`）。`config.*` 以它为准（P5-28）。
    pub(crate) fn saved_config(&self) -> Config {
        let mut c = self.config();
        if let Some((_, saved)) = self
            .inner
            .proxy_override
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            c.network.proxy = saved.clone();
        }
        c
    }

    /// 当前配置的副本（app 内部使用；对外经 `config.*` 用例，P4-01）。
    pub(crate) fn config(&self) -> Config {
        self.inner
            .config
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// 订阅事件（ADR-006 §4；P2 清单 Q16）。
    pub fn subscribe(&self, filter: Filter, from_seq: Option<u64>) -> Subscription {
        self.inner.events.subscribe(filter, from_seq)
    }

    /// 是否处于风控暂停状态（P2 清单 Q5）。暂停期间解析的自动加载与下载队列的派发都停止（P4 清单 Q3）。
    pub fn risk_paused(&self) -> bool {
        self.inner.risk_paused.load(Ordering::SeqCst)
    }

    /// 取得数据目录的引擎持有者锁（P4 清单 Q1；Plan 9.2），持有到 [`App::shutdown`] 或 [`App::release_engine`]。已经持有时什么也不做。
    /// 启动调度器、修改任务或媒体库之前调用；只读查询不需要。
    ///
    /// # Errors
    ///
    /// 锁被另一个进程持有、或者界面正在请求交接（`IO_ENGINE_BUSY`，`context` 带对方的 `pid`、`program`、`since_ms`）、
    /// 建不了锁文件（`IO_*`）。
    pub fn acquire_engine(&self) -> Result<(), CoreError> {
        let mut g = self
            .inner
            .engine_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if g.is_none() {
            self.yield_to_request()?;
            *g = Some(bili23_platform::lock::EngineLock::try_acquire(
                &self.inner.paths.data,
                &self.inner.program,
                jiff::Timestamp::now().as_millisecond(),
            )?);
        }
        Ok(())
    }

    /// 数据目录当前的引擎持有者（诊断用，`doctor`）：`(pid, program, since_ms)`；没有持有者时为 `None`。
    pub fn engine_holder(&self) -> Option<(u32, String, i64)> {
        bili23_platform::lock::holder(&self.inner.paths.data)
            .map(|h| (h.pid, h.program, h.since_ms))
    }

    /// 封面缩略图的本地路径（`cover.thumbnail`），没有缓存时下载。
    ///
    /// # Errors
    ///
    /// 地址不属于图床、网络错误、写盘失败。
    pub async fn cover_thumbnail(&self, url: &str, size: SizeClass) -> Result<PathBuf, CoreError> {
        self.inner.covers.get(&self.inner.api, url, size).await
    }

    /// 把封面存成文件（`cover.save`），格式由扩展名决定（jpg、png、webp、avif），由图床转换。已有的文件会被覆盖。
    ///
    /// # Errors
    ///
    /// 扩展名不支持（`ARG_INVALID`）；地址不属于图床、网络错误、写盘失败。
    pub async fn save_cover(&self, url: &str, path: &std::path::Path) -> Result<(), CoreError> {
        let ext = match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("jpg" | "jpeg") => "jpg",
            Some("png") => "png",
            Some("webp") => "webp",
            Some("avif") => "avif",
            _ => {
                return Err(
                    CoreError::new(ErrorCode::ArgInvalid, "unsupported image format")
                        .with("path", path.to_string_lossy().into_owned()),
                );
            }
        };
        let bytes = bili23_api::extras::fetch_cover(&self.inner.api, url, ext).await?;
        std::fs::write(path, bytes).map_err(|e| cover_cache::io(&e, path))
    }

    /// 收藏夹封面的缩略图：先查出真实地址，未设置封面时取第一个视频的封面（2.22 `d98f76a5`）；确实没有封面时为 `None`。
    ///
    /// # Errors
    ///
    /// 接口出错（允许稍后重试）、下载或写盘失败。
    pub async fn favorite_cover(
        &self,
        media_id: u64,
        size: SizeClass,
    ) -> Result<Option<PathBuf>, CoreError> {
        match bili23_api::cover::favorite_cover(&self.inner.api, media_id).await? {
            Some(url) => Ok(Some(self.cover_thumbnail(&url, size).await?)),
            None => Ok(None),
        }
    }

    /// 底层 API 客户端（`dev` 诊断用）。
    #[cfg(feature = "dev")]
    pub fn api(&self) -> &ApiClient {
        &self.inner.api
    }

    /// 退出协议（ADR-003 §1）：停止接收新任务 → 取消所有令牌 → 有界等待 → 持久化 → 关闭连接池。
    pub async fn shutdown(&self, budget: Duration) {
        self.inner.shutdown.cancel();
        for s in self
            .inner
            .sessions
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
        {
            s.cancel.cancel();
        }
        self.inner.tasks.close();
        let started = std::time::Instant::now();
        self.shutdown_tasks(budget).await;
        let left = budget.saturating_sub(started.elapsed());
        let _ = tokio::time::timeout(left, self.inner.tasks.wait()).await;
        persist::save_device(self);
        persist::save_sessions(self);
        self.inner.library.db().close();
        // 最后释放引擎持有者锁
        self.inner
            .engine_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }

    pub(crate) fn spawn<F>(&self, fut: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        self.inner.tasks.spawn(fut);
    }
}

pub(crate) fn proxy_mode(cfg: &Config) -> bili23_api::net::ProxyMode {
    use bili23_store::config::ProxyMode as M;
    match cfg.network.proxy.mode {
        M::Disabled => bili23_api::net::ProxyMode::Disabled,
        M::System => bili23_api::net::ProxyMode::System,
        M::Manual => bili23_api::net::ProxyMode::Manual,
    }
}

/// 本地时区的下一个零点（2.x `get_timestamp_next_day`）。
fn next_local_midnight(now: i64, tz: &jiff::tz::TimeZone) -> i64 {
    let Ok(ts) = jiff::Timestamp::from_second(now) else {
        return now.saturating_add(86_400);
    };
    tz.to_datetime(ts)
        .date()
        .tomorrow()
        .ok()
        .and_then(|d| {
            tz.to_timestamp(d.to_datetime(jiff::civil::Time::midnight()))
                .ok()
        })
        .map_or(now.saturating_add(86_400), jiff::Timestamp::as_second)
}

fn default_secrets(paths: &AppPaths) -> Result<Arc<dyn SecretStore>, CoreError> {
    Ok(bili23_platform::secret::default_store(paths)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_in_fixed_offset() {
        let tz = jiff::tz::TimeZone::fixed(jiff::tz::offset(8));
        // 2023-11-14 22:13:20 UTC = 2023-11-15 06:13:20 +08 → 下一个零点 2023-11-16 00:00 +08
        assert_eq!(next_local_midnight(1_700_000_000, &tz), 1_700_064_000);
        assert_eq!(next_local_midnight(i64::MAX, &tz), i64::MAX);
    }
}
