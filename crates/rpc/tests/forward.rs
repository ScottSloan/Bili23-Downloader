//! `bili23 mcp` 把调用转给界面（ADR-010 方案 C，P7 清单第 4 项），用两个真实的进程：
//!
//! - 子进程是本测试程序自己（[`mcp_process`]），与 `bili23 mcp` 用同一套代码，令牌放在它的内存凭据库里，不碰系统的
//!   凭据库。标准输出被测试框架占着，协议消息改走标准错误；
//! - 本进程扮演界面：持有引擎锁、打开端点。
//!
//! 两边的模拟传输层各自计数，由此看出一次调用是在哪一边执行的。

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bili23_app::App;
use bili23_app::handoff::{GUI_PROGRAM, MCP_PROGRAM};
use bili23_app::mcp::{ENDPOINT_FILE, TOKEN_SECRET};
use bili23_platform::secret::{MemoryStore, SecretStore};
use bili23_rpc::{Endpoint, EndpointState, McpServer, Tools};
use common::{Fake, LIST, TWO_PARTS, World, ids};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const DIR: &str = "BILI23_TEST_MCP_DIR";
const TOKEN: &str = "BILI23_TEST_MCP_TOKEN";
const READ_ONLY: &str = "BILI23_TEST_MCP_READ_ONLY";

/// 子进程的入口；单独运行时什么也不做。
#[tokio::test(flavor = "multi_thread")]
async fn mcp_process() {
    let Ok(dir) = std::env::var(DIR) else { return };
    let secrets = MemoryStore::default();
    if let Ok(t) = std::env::var(TOKEN) {
        secrets.set(TOKEN_SECRET, &t).unwrap();
    }
    let net = Arc::new(Fake::default());
    let app = common::app_at(Path::new(&dir), MCP_PROGRAM, Arc::new(secrets), net.clone());
    app.share_engine(Duration::from_secs(60));
    let tools = Tools::new(app.clone(), std::env::var(READ_ONLY).is_ok());
    bili23_rpc::stdio::serve(
        McpServer::new(tools).forwarding(),
        BufReader::new(std::io::stdin()),
        std::io::stderr(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    eprintln!("requests {}", net.seen.lock().unwrap().len());
    app.shutdown(Duration::from_secs(5)).await;
}

struct Mcp {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    id: u32,
}

impl Mcp {
    fn start(dir: &Path, token: Option<&str>, read_only: bool) -> Self {
        let mut s = Self::spawn(dir, token, read_only);
        s.send(
            &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"}}}),
        );
        assert_eq!(s.recv()["id"], 0);
        s.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        s
    }

    /// 只启动，不握手。
    fn spawn(dir: &Path, token: Option<&str>, read_only: bool) -> Self {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["mcp_process", "--exact", "--nocapture"])
            .env(DIR, dir)
            .env_remove(TOKEN)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if let Some(t) = token {
            c.env(TOKEN, t);
        }
        if read_only {
            c.env(READ_ONLY, "1");
        }
        let mut child = c.spawn().unwrap();
        let err = BufReader::new(child.stderr.take().unwrap());
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for l in err.lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    return;
                }
            }
        });
        Self {
            stdin: child.stdin.take(),
            child,
            lines,
            id: 0,
        }
    }

    fn send(&mut self, v: &Value) {
        let i = self.stdin.as_mut().unwrap();
        writeln!(i, "{v}").unwrap();
        i.flush().unwrap();
    }

    fn line(&self) -> String {
        self.lines
            .recv_timeout(Duration::from_secs(30))
            .expect("没有回复")
    }

    fn recv(&self) -> Value {
        let l = self.line();
        serde_json::from_str(&l).unwrap_or_else(|e| panic!("{e}: {l}"))
    }

    fn post(&mut self, name: &str, args: &Value) {
        self.id += 1;
        let call = json!({"jsonrpc": "2.0", "id": self.id, "method": "tools/call", "params": {
            "name": name, "arguments": args, "_meta": {"progressToken": format!("p{}", self.id)}}});
        self.send(&call);
    }

    /// 结果，以及在它之前收到的进度条数。
    fn result(&self) -> (Value, usize) {
        let mut notes = 0;
        loop {
            let v = self.recv();
            if v["method"] == "notifications/progress" {
                assert_eq!(v["params"]["progressToken"], format!("p{}", self.id));
                assert!(
                    v["params"]["message"]
                        .as_str()
                        .is_some_and(|m| !m.is_empty()),
                    "{v}"
                );
                notes += 1;
                continue;
            }
            assert_eq!(v["id"], self.id, "{v}");
            return (v["result"].clone(), notes);
        }
    }

    fn ok(&mut self, name: &str, args: &Value) -> Value {
        self.post(name, args);
        let (r, _) = self.result();
        assert_eq!(r["isError"], false, "{name}: {r}");
        r["structuredContent"].clone()
    }

    fn err(&mut self, name: &str, args: &Value) -> Value {
        self.post(name, args);
        let (r, _) = self.result();
        error(&r)
    }

    /// 关闭输入，返回子进程自己发出的网络请求数。
    fn close(mut self) -> usize {
        drop(self.stdin.take());
        let n = loop {
            if let Some(n) = self.line().strip_prefix("requests ") {
                break n.parse().unwrap();
            }
        };
        assert!(self.child.wait().unwrap().success());
        n
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn error(r: &Value) -> Value {
    assert_eq!(r["isError"], true, "{r}");
    let v: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    v["error"].clone()
}

/// 扮演界面：持有引擎锁，端点按设置打开。
struct Gui {
    w: World,
    endpoint: Endpoint,
    port: u16,
}

impl Gui {
    async fn start(enabled: bool) -> Self {
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        let w = World::program(
            &format!("[mcp]\nenabled = {enabled}\nport = {port}\n"),
            GUI_PROGRAM,
        );
        // 任务停在"准备中"，不真的下载
        w.net.hang_streams.store(true, Ordering::SeqCst);
        w.app
            .start_tasks_or_take_over(Duration::from_secs(5))
            .await
            .unwrap();
        let endpoint = Endpoint::new(w.app.clone());
        endpoint.apply().await;
        Self { w, endpoint, port }
    }

    fn app(&self) -> &App {
        &self.w.app
    }
    fn dir(&self) -> PathBuf {
        self.w.dir.path().to_path_buf()
    }
    async fn token(&self) -> Option<String> {
        self.app().mcp_token().await.unwrap()
    }
    fn requests(&self) -> usize {
        self.w.net.seen.lock().unwrap().len()
    }
    async fn mcp(&self) -> Mcp {
        Mcp::start(&self.dir(), self.token().await.as_deref(), false)
    }
    async fn exit(&self) {
        self.endpoint.close().await;
        self.app().shutdown(Duration::from_secs(5)).await;
    }
}

/// 开关打开：全部由界面执行，新任务出现在它的下载列表里；界面关闭之后改由本进程执行。
#[tokio::test(flavor = "multi_thread")]
async fn the_gui_does_the_work_while_it_is_open() {
    let gui = Gui::start(true).await;
    let mut events = gui.app().subscribe(bili23_app::Filter::default(), None);
    let mut s = gui.mcp().await;
    // 加载多页时有进度
    let r = s.ok("parse_url", &json!({"url": LIST}));
    s.post(
        "get_items",
        &json!({"session_id": r["session_id"], "load_pages": 2}),
    );
    let (r, notes) = s.result();
    assert_eq!(r["isError"], false, "{r}");
    assert!(notes > 0);
    // 中文原样返回
    let r = s.ok("parse_url", &json!({"url": TWO_PARTS}));
    assert!(r.to_string().contains("中文标题"), "{r}");
    let (session, items) = (r["session_id"].clone(), ids(&r));
    let r = s.ok(
        "create_download",
        &json!({"session_id": session, "item_ids": items}),
    );
    let id = r["created"][0]["task_id"].as_str().unwrap().to_owned();
    // 界面收到事件，不用重新读取列表
    let seen = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(e) = events.recv().await {
            if serde_json::to_string(&e).unwrap().contains(&id) {
                return true;
            }
        }
        false
    });
    assert!(seen.await.unwrap());
    assert_eq!(gui.app().engine_holder().unwrap().0, std::process::id());
    // 参数错误等照原样传回来
    let e = s.err("get_items", &json!({"session_id": session, "limit": 0}));
    assert_eq!(e["code"], "ARG_INVALID", "{e}");

    // 换了令牌：旧令牌证明不了对方，不转发；界面占着下载，所以报错
    gui.endpoint.reset_token().await.unwrap();
    let before = gui.requests();
    let e = s.err("pause_tasks", &json!({"task_ids": [&id]}));
    assert_eq!(e["code"], "IO_ENGINE_BUSY", "{e}");
    assert_eq!(gui.requests(), before);
    assert_eq!(s.close(), 0, "子进程自己发了请求");

    // 界面关闭：同一个进程改为自己执行，界面里的解析结果失效
    let mut s = gui.mcp().await;
    let r = s.ok("parse_url", &json!({"url": TWO_PARTS}));
    let session = r["session_id"].clone();
    gui.exit().await;
    assert!(!gui.dir().join("data").join(ENDPOINT_FILE).exists());
    let e = s.err("get_items", &json!({"session_id": session}));
    assert!(
        e["message"]
            .as_str()
            .unwrap()
            .contains("call parse_url again"),
        "{e}"
    );
    s.ok("pause_tasks", &json!({"task_ids": [&id]}));
    let r = s.ok("parse_url", &json!({"url": TWO_PARTS}));
    s.ok("get_items", &json!({"session_id": r["session_id"]}));
    assert!(s.close() > 0);
}

/// 开关没开：解析与查询照常，修改任务时说明去哪里打开；打开之后马上可用。
#[tokio::test(flavor = "multi_thread")]
async fn says_where_the_switch_is() {
    let gui = Gui::start(false).await;
    let token = gui.app().mcp_new_token().await.unwrap();
    let mut s = Mcp::start(&gui.dir(), Some(&token), false);
    let r = s.ok("parse_url", &json!({"url": TWO_PARTS}));
    s.ok("list_tasks", &json!({}));
    let args = json!({"session_id": r["session_id"], "item_ids": ids(&r)});
    let e = s.err("create_download", &args);
    assert_eq!(e["code"], "IO_ENGINE_BUSY", "{e}");
    let hint = e["hint"].as_str().unwrap();
    assert!(hint.contains("AI assistant (MCP) switch"), "{hint}");
    assert_eq!(gui.requests(), 0);

    gui.app()
        .config_set("mcp.enabled", json!(true))
        .await
        .unwrap();
    gui.endpoint.apply().await;
    let r = s.ok("parse_url", &json!({"url": TWO_PARTS}));
    let args = json!({"session_id": r["session_id"], "item_ids": ids(&r)});
    s.ok("create_download", &args);
    assert!(gui.requests() > 0);
    drop(s);

    // 命令行的 --read-only 先于转发生效；界面里的"只允许查看"对转发来的调用同样有效
    let task = json!({"task_ids": ["x"]});
    let mut s = Mcp::start(&gui.dir(), Some(&token), true);
    assert_eq!(s.err("pause_tasks", &task)["code"], "POLICY_BLOCKED");
    drop(s);
    gui.app()
        .config_set("mcp.read_only", json!(true))
        .await
        .unwrap();
    let mut s = Mcp::start(&gui.dir(), Some(&token), false);
    assert_eq!(s.err("pause_tasks", &task)["code"], "POLICY_BLOCKED");
    drop(s);
    gui.exit().await;
}

/// 假的端点：记下收到的全部内容，对每个连接回复 `answer`。
fn impostor(answer: &'static str) -> (u16, Arc<Mutex<Vec<u8>>>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for s in l.incoming().map_while(Result::ok) {
            let mut s = s;
            let log = log.clone();
            std::thread::spawn(move || {
                let mut buf = [0; 4096];
                while let Ok(n) = s.read(&mut buf) {
                    if n == 0 {
                        return;
                    }
                    log.lock().unwrap().extend_from_slice(&buf[..n]);
                    let _ = s.write_all(answer.as_bytes());
                }
            });
        }
    });
    (port, seen)
}

/// 端口被别的程序占着：对方证明不了自己，收不到令牌，也收不到调用的内容。
#[tokio::test(flavor = "multi_thread")]
async fn the_token_is_not_sent_to_strangers() {
    let gui = Gui::start(false).await;
    let token = gui.app().mcp_new_token().await.unwrap();
    let secret = "独特的搜索词";
    for answer in [
        // 任意请求都回 200，内容是错的证明
        "HTTP/1.1 200 OK\r\nContent-Length: 64\r\n\r\n0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
        "不是 HTTP\r\n\r\n",
        // 一直不回
        "",
    ] {
        let (port, seen) = impostor(answer);
        gui.app().register_mcp_endpoint(port).unwrap();
        let mut s = Mcp::start(&gui.dir(), Some(&token), false);
        s.ok("list_tasks", &json!({"text": secret}));
        s.close();
        let got = String::from_utf8_lossy(&seen.lock().unwrap()).into_owned();
        assert!(got.starts_with("GET /mcp/proof"), "{got}");
        assert!(!got.contains(&token) && !got.contains(secret), "{got}");
        assert!(!got.to_lowercase().contains("authorization"), "{got}");
    }
    // 登记的不是锁的持有者（上次被强行结束后留下的）：不连接
    let (port, seen) = impostor("");
    std::fs::write(
        gui.dir().join("data").join(ENDPOINT_FILE),
        format!("1 {port}"),
    )
    .unwrap();
    let mut s = Mcp::start(&gui.dir(), Some(&token), false);
    s.ok("list_tasks", &json!({}));
    // 凭据库里没有令牌：不连接
    gui.app().register_mcp_endpoint(port).unwrap();
    let mut t = Mcp::start(&gui.dir(), None, false);
    t.ok("list_tasks", &json!({}));
    assert!(seen.lock().unwrap().is_empty());
    drop((s, t));
    gui.exit().await;
}

/// 调用途中界面关闭：报告结果不明，不在本地重做；取消时界面也停下。
#[tokio::test(flavor = "multi_thread")]
async fn an_interrupted_call_is_not_repeated() {
    let gui = Gui::start(true).await;
    assert_eq!(
        *gui.endpoint.state().borrow(),
        EndpointState::Running { port: gui.port }
    );
    gui.w.net.hang_lists.store(true, Ordering::SeqCst);
    let mut s = gui.mcp().await;
    let wait = async |n: usize| {
        for _ in 0..400 {
            if gui.w.net.count("P18") >= n {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("界面没有收到第 {n} 次请求");
    };
    s.post("parse_url", &json!({"url": LIST}));
    wait(1).await;
    // 客户端取消：没有回复或回复已取消，之后照常
    let note = json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
        "params": {"requestId": s.id, "reason": "test"}});
    s.send(&note);
    s.post("list_tasks", &json!({}));
    let r = loop {
        let v = s.recv();
        if v["id"] == s.id {
            break v;
        }
    };
    assert_eq!(r["result"]["isError"], false, "{r}");

    s.post("parse_url", &json!({"url": LIST}));
    wait(2).await;
    gui.exit().await;
    let (r, _) = s.result();
    let e = error(&r);
    assert_eq!(e["code"], "IO_OTHER", "{e}");
    assert!(
        e["message"].as_str().unwrap().contains("check list_tasks"),
        "{e}"
    );
    s.ok("list_tasks", &json!({}));
    assert_eq!(s.close(), 0, "在本地重做了");
}

/// 转发得到的结果与本进程自己执行的一字不差，新旧两代协议都是。
#[tokio::test(flavor = "multi_thread")]
async fn results_look_the_same_either_way() {
    let gui = Gui::start(true).await;
    let token = gui.token().await;
    let meta = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"}});
    let mut new = Mcp::spawn(&gui.dir(), token.as_deref(), false);
    let mut old = Mcp::start(&gui.dir(), token.as_deref(), false);
    let mut ask = |name: &str, args: Value| {
        let call =
            |params| json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": params});
        new.send(&call(
            json!({"_meta": meta, "name": name, "arguments": args}),
        ));
        old.send(&call(json!({"name": name, "arguments": args})));
        (new.recv(), old.recv())
    };
    let calls = [
        ("list_tasks", json!({})),
        ("list_tasks", json!({"limit": 0})),
        ("search_library", json!({"text": "中文"})),
    ];
    let forwarded: Vec<_> = calls.iter().map(|(n, a)| ask(n, a.clone())).collect();
    gui.exit().await;
    let local: Vec<_> = calls.iter().map(|(n, a)| ask(n, a.clone())).collect();
    assert_eq!(forwarded, local);
    let (new, old) = &local[0];
    assert_eq!(new["result"]["resultType"], "complete", "{new}");
    assert_eq!(old["result"].get("resultType"), None, "{old}");
}
