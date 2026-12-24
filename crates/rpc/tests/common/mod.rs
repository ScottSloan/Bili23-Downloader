//! 测试的公共部分：按端点作答的模拟传输层，临时数据目录上的 App。不访问外网，不碰用户的数据。
#![allow(dead_code)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bili23_api::net::{
    BoxFuture, Payload, Transport, TransportError, TransportErrorKind, WireRequest, WireResponse,
};
use bili23_app::{App, AppOptions, MemorySecrets};
use bili23_domain::CoreError;
use bili23_platform::secret::{SecretError, SecretStore};
use bili23_rpc::Tools;
use bili23_rpc::tools::{Call, ToolError};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// 合集，90 个稿件，每页 30 个。
pub const LIST: &str = "https://www.bilibili.com/list/9?sid=7";
/// 两P的稿件，标题是中文。
pub const TWO_PARTS: &str = "https://www.bilibili.com/video/BV1xx411c7mQ";
/// 列表中展开时返回"稿件不可见"的稿件序号（从 1 开始）。
pub const GONE: usize = 2;

pub fn bv(aid: u64) -> String {
    bili23_api::bvid::aid_to_bvid(aid).unwrap()
}

#[derive(Default)]
pub struct Fake {
    pub seen: Mutex<Vec<String>>,
    never: AtomicBool,
    /// 打开期间取流请求不返回（任务停在"准备中"）
    pub hang_streams: AtomicBool,
    /// 打开期间列表请求不返回
    pub hang_lists: AtomicBool,
    /// 列表的下一次请求被风控拦截
    pub risk: AtomicBool,
    /// 账号接口返回已登录的大会员
    pub logged_in: AtomicBool,
}

impl Fake {
    pub fn count(&self, endpoint: &str) -> usize {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|e| *e == endpoint)
            .count()
    }
}

fn q<'a>(req: &'a WireRequest, k: &str) -> Option<&'a str> {
    req.query
        .iter()
        .find(|(kk, _)| kk == k)
        .map(|(_, v)| v.as_str())
}

fn view(bvid: &str) -> Value {
    if bvid == bv(100 + GONE as u64 - 1) {
        return json!({"code": -404, "message": "啥都木有"});
    }
    let two = TWO_PARTS.ends_with(bvid);
    let aid = if two {
        1
    } else {
        bili23_api::bvid::bvid_to_aid(bvid).unwrap()
    };
    let pages: Vec<Value> = (1..=if two { 2 } else { 1 })
        .map(|p| json!({"cid": aid * 10 + p, "page": p, "part": format!("第{p}话"), "duration": 60, "ctime": 1}))
        .collect();
    json!({"code": 0, "data": {
        "bvid": bvid, "aid": aid, "cid": aid * 10 + 1, "title": "中文标题 🎬", "pic": "", "pubdate": 1,
        "duration": 60, "desc": "简介", "tid": 1, "tid_v2": 2,
        "owner": {"name": "某UP主", "mid": 9, "face": ""},
        "rights": {"is_stein_gate": 0}, "is_upower_exclusive": false, "pages": pages
    }})
}

fn list(page: u64) -> Value {
    let archives: Vec<Value> = (0..30)
        .map(|i| {
            let n = (page - 1) * 30 + i;
            json!({"aid": 100 + n, "bvid": bv(100 + n), "title": format!("稿件{}", n + 1), "pic": "", "pubdate": 1, "duration": 1})
        })
        .collect();
    json!({"code": 0, "data": {"meta": {"title": "合集"}, "archives": archives, "page": {"total": 90}}})
}

fn playurl() -> Value {
    json!({"code": 0, "data": {
        "timelength": 60_000,
        "support_formats": [{"quality": 80, "codecs": ["avc1.640032"]}, {"quality": 64, "codecs": ["avc1.64001F"]}],
        "dash": {
            "video": [
                {"id": 80, "codecid": 7, "codecs": "avc1.640032", "bandwidth": 1_000_000, "baseUrl": "https://a/v80"},
                {"id": 64, "codecid": 7, "codecs": "avc1.64001F", "bandwidth": 500_000, "baseUrl": "https://a/v64"}
            ],
            "audio": [{"id": 30280, "codecs": "mp4a.40.2", "bandwidth": 128_000, "baseUrl": "https://a/a"}]
        }
    }})
}

impl Fake {
    fn answer(&self, req: &WireRequest) -> Option<Value> {
        Some(match req.endpoint {
            "L01" if self.logged_in.load(Ordering::SeqCst) => {
                json!({"code": 0, "data": {"isLogin": true, "mid": 42, "uname": "测试", "face": "", "vipStatus": 1}})
            }
            "L01" => json!({"code": -101, "data": {"isLogin": false, "wbi_img": {
                "img_url": "https://i0.hdslb.com/bfs/wbi/7cd084941338484aae1ad9425b84077c.png",
                "sub_url": "https://i0.hdslb.com/bfs/wbi/4932caff0ff746eab6f01bf08b70ac45.png"}}}),
            "P01" => view(q(req, "bvid")?),
            // sid 不是系列
            "P17" => json!({"code": -400, "message": "not a series"}),
            "P18" if self.risk.load(Ordering::SeqCst) => {
                json!({"code": -412, "message": "请求被拦截"})
            }
            "P18" => list(q(req, "page_num")?.parse().ok()?),
            "S01" => playurl(),
            _ => return None,
        })
    }
}

impl Transport for Fake {
    fn execute<'a>(
        &'a self,
        req: &'a WireRequest,
    ) -> BoxFuture<'a, Result<WireResponse, TransportError>> {
        self.seen.lock().unwrap().push(req.endpoint.to_owned());
        let hang = match req.endpoint {
            "S01" => &self.hang_streams,
            "P18" => &self.hang_lists,
            _ => &self.never,
        };
        Box::pin(async move {
            while hang.load(Ordering::SeqCst) {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            match self.answer(req) {
                Some(v) => Ok(WireResponse::ok(Payload::Json(v))),
                None => Err(TransportError::new(
                    TransportErrorKind::Other,
                    false,
                    format!("no route for {}", req.endpoint),
                )),
            }
        })
    }
}

pub struct World {
    pub dir: tempfile::TempDir,
    pub net: Arc<Fake>,
    pub secrets: Arc<MemorySecrets>,
    pub app: App,
    pub tools: Tools,
}

/// 不可用的凭据库。
pub struct BrokenSecrets;

impl SecretStore for BrokenSecrets {
    fn get(&self, _: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Unavailable("test".into()))
    }
    fn set(&self, _: &str, _: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable("test".into()))
    }
    fn delete(&self, _: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable("test".into()))
    }
}

/// 数据目录 `dir` 上的一个 App。
pub fn app_at(dir: &Path, program: &str, secrets: Arc<dyn SecretStore>, net: Arc<Fake>) -> App {
    App::start(AppOptions {
        program: program.into(),
        data_dir: Some(dir.to_path_buf()),
        locale: "zh-CN".into(),
        secrets: Some(secrets),
        transport: Some(net),
        ..AppOptions::default()
    })
    .unwrap()
}

impl World {
    /// `config` 追加在配置文件末尾。
    pub fn new(config: &str) -> Self {
        Self::with(config, false)
    }

    pub fn with(config: &str, read_only: bool) -> Self {
        Self::build(config, read_only, "test", None)
    }

    /// 用给定的程序名（写进引擎持有者锁）。
    pub fn program(config: &str, program: &str) -> Self {
        Self::build(config, false, program, None)
    }

    pub fn with_secrets(config: &str, secrets: Arc<dyn SecretStore>) -> Self {
        Self::build(config, false, "test", Some(secrets))
    }

    fn build(
        config: &str,
        read_only: bool,
        program: &str,
        store: Option<Arc<dyn SecretStore>>,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("config");
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::write(
            conf.join("config.toml"),
            format!(
                "schema_version = 1\n[parse]\npage_interval_ms = 0\nbatch_interval_ms = 0\n\
                 [download]\nauto_retry_max_attempts = 0\n{config}"
            ),
        )
        .unwrap();
        let net = Arc::new(Fake::default());
        let secrets = Arc::new(MemorySecrets::default());
        let store = store.unwrap_or_else(|| secrets.clone());
        let app = app_at(dir.path(), program, store, net.clone());
        let tools = Tools::new(app.clone(), read_only);
        Self {
            dir,
            net,
            secrets,
            app,
            tools,
        }
    }

    pub async fn raw(&self, name: &str, args: Value, call: &Call) -> Result<Value, ToolError> {
        let Value::Object(args) = args else {
            panic!("参数要是对象")
        };
        self.tools.call(name, args, call).await
    }

    pub async fn ok(&self, name: &str, args: Value) -> Value {
        let r = self
            .raw(name, args, &call())
            .await
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let schema = Value::Object((*bili23_rpc::catalog::find(name).unwrap().output).clone());
        conforms(&r, &schema, name);
        r
    }

    pub async fn err(&self, name: &str, args: Value) -> CoreError {
        match self.raw(name, args, &call()).await {
            Err(ToolError::Failed(e)) => e,
            r => panic!("{name}: {r:?}"),
        }
    }

    /// 解析一个链接，返回会话编号与条目编号。
    pub async fn parse(&self, url: &str) -> (String, Vec<String>) {
        let r = self.ok("parse_url", json!({"url": url})).await;
        assert_eq!(r["status"], "ready", "{r}");
        (r["session_id"].as_str().unwrap().to_owned(), ids(&r))
    }
}

pub fn call() -> Call {
    Call::new(CancellationToken::new(), None)
}

pub fn ids(r: &Value) -> Vec<String> {
    r["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["item_id"].as_str().unwrap().to_owned())
        .collect()
}

/// 结果符合返回值的 schema：类型对得上，必填的都有，没有多出来的字段。只实现用到的关键字。
fn conforms(v: &Value, schema: &Value, at: &str) {
    let ty = match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "integer",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    };
    if let Some(any) = schema["anyOf"].as_array() {
        if ty != "null" {
            conforms(v, any.iter().find(|s| s["type"] != "null").unwrap(), at);
        }
        return;
    }
    let types = &schema["type"];
    assert!(
        types == ty || types.as_array().is_some_and(|a| a.contains(&json!(ty))),
        "{at}: {ty} 不符合 {schema}"
    );
    match v {
        Value::Array(a) => a
            .iter()
            .for_each(|x| conforms(x, &schema["items"], &format!("{at}[]"))),
        Value::Object(m) => {
            for k in schema["required"].as_array().into_iter().flatten() {
                assert!(m.contains_key(k.as_str().unwrap()), "{at}: 缺少 {k}");
            }
            for (k, x) in m {
                let at = format!("{at}.{k}");
                match (&schema["properties"][k], &schema["additionalProperties"]) {
                    (Value::Null, Value::Object(o)) => conforms(x, &Value::Object(o.clone()), &at),
                    (Value::Null, extra) => {
                        assert_eq!(extra, &json!(true), "{at}: schema 中没有这个字段");
                    }
                    (s, _) => conforms(x, s, &at),
                }
            }
        }
        _ => {}
    }
}

pub fn len(v: &Value) -> usize {
    v.as_array().map_or(0, Vec::len)
}
