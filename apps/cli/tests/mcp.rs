//! `bili23 mcp`（P7 清单第 2 项）：启动真实的可执行文件，用两代协议各走一遍，逐条核对 2.x #583 中的错误输入。
//! 只用不联网的工具，数据目录是临时的。

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use bili23_app::tasks::TaskMode;
use bili23_domain::{ContentKind, TaskId, TaskState};
use common::Harness;
use serde_json::{Value, json};

const ALL: usize = 13;
const READ_ONLY: usize = 8;
const TITLE: &str = "中文标题「测试」🎬";

/// 一个 `bili23 mcp` 进程。
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Vec<u8>>,
}

impl Server {
    fn start(dir: &Path, args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bili23"))
            .arg("--data-dir")
            .arg(dir)
            .arg("mcp")
            .args(args)
            .env("BILI23_LANG", "zh-CN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(out);
            let mut buf = Vec::new();
            while r.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
                if tx.send(std::mem::take(&mut buf)).is_err() {
                    return;
                }
            }
        });
        Self {
            stdin: child.stdin.take(),
            child,
            lines,
        }
    }

    fn send_raw(&mut self, line: &[u8]) {
        let i = self.stdin.as_mut().unwrap();
        i.write_all(line).unwrap();
        i.write_all(b"\n").unwrap();
        i.flush().unwrap();
    }

    fn send(&mut self, v: &Value) {
        self.send_raw(v.to_string().as_bytes());
    }

    /// 下一条消息。标准输出上只能有协议消息，每行一条，UTF-8。
    fn recv(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(20))
            .expect("没有回复");
        let line = String::from_utf8(line).expect("输出不是 UTF-8");
        let v: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(v["jsonrpc"], "2.0");
        v
    }

    fn request(&mut self, v: &Value) -> Value {
        self.send(v);
        let r = self.recv();
        assert_eq!(r["id"], v["id"], "{v} -> {r}");
        r
    }

    /// 旧协议的握手。
    fn initialize(&mut self, version: &str) -> Value {
        let r = self.request(
            &json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": version, "capabilities": {},
            "clientInfo": {"name": "test", "version": "1"}}}),
        );
        self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        r
    }

    /// 关闭标准输入，进程自己退出。返回标准错误的内容。
    fn close(mut self) -> String {
        drop(self.stdin.take());
        let start = Instant::now();
        let status = loop {
            if let Some(s) = self.child.try_wait().unwrap() {
                break s;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "没有退出");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(status.success(), "{status}");
        assert!(self.lines.recv().is_err(), "多出来的输出");
        let mut err = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut err)
            .unwrap();
        err
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // 测试失败时不留下进程
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn tools(r: &Value) -> usize {
    r["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .len()
}

/// 数据目录里放一个标题是中文的任务。
async fn seed(dir: &Path) {
    let h = Harness::new(dir, "", None);
    let app = h.app();
    app.ensure_tasks_mode(TaskMode::Manage).await.unwrap();
    app.create_tasks(vec![bili23_download::NewTask {
        id: TaskId::from_u128(1),
        state: TaskState::Paused,
        title: TITLE.into(),
        content_kind: ContentKind::Ugc,
        source_key: "bili:ugc:1:1".into(),
        batch_id: None,
        created_at_ms: 1,
        preview_path: None,
        spec: json!({}),
    }])
    .await
    .unwrap();
    app.shutdown(Duration::from_secs(5)).await;
}

fn call(id: u32, name: &str, args: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

/// 握手的一代：列出工具、调用工具，中文标题原样返回。
#[tokio::test(flavor = "multi_thread")]
async fn legacy_clients() {
    let tmp = tempfile::tempdir().unwrap();
    seed(tmp.path()).await;
    for version in ["2024-11-05", "2025-06-18", "2025-11-25"] {
        let mut s = Server::start(tmp.path(), &[]);
        let r = s.initialize(version);
        assert_eq!(r["result"]["protocolVersion"], version, "{r}");
        assert_eq!(r["result"]["serverInfo"]["name"], "bili23-downloader");
        assert!(
            r["result"]["instructions"]
                .as_str()
                .is_some_and(|t| t.contains("data"))
        );
        let r = s.request(&json!({"jsonrpc": "2.0", "id": "列表", "method": "tools/list"}));
        assert_eq!(tools(&r), ALL);
        let r = s.request(&call(2, "list_tasks", &json!({"text": "标题「"})));
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(r["result"]["structuredContent"]["tasks"][0]["title"], TITLE);
        let text = r["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains(TITLE), "{text}");
        s.close();
    }
}

/// 没有握手的一代（2026-07-28）：每个请求自带协议版本。
#[tokio::test(flavor = "multi_thread")]
async fn stateless_clients() {
    let tmp = tempfile::tempdir().unwrap();
    seed(tmp.path()).await;
    let meta = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "1"}});
    let mut s = Server::start(tmp.path(), &[]);
    let r = s.request(
        &json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": meta}}),
    );
    assert!(
        r["result"]["supportedVersions"]
            .as_array()
            .unwrap()
            .contains(&json!("2026-07-28")),
        "{r}"
    );
    let r = s.request(
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {"_meta": meta}}),
    );
    assert_eq!(tools(&r), ALL);
    let r = s.request(
        &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "_meta": meta, "name": "list_tasks"}}),
    );
    assert_eq!(
        r["result"]["structuredContent"]["tasks"][0]["title"], TITLE,
        "{r}"
    );
    s.close();
}

/// #583：形状不对的输入回带编号的 -32602，不当作"没有参数"；连接保持，后面的请求照常。
#[test]
fn malformed_requests_keep_the_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Server::start(tmp.path(), &[]);
    s.initialize("2025-06-18");
    let mut id = 100;
    for bad in [
        json!([]),
        json!([1]),
        json!(""),
        json!("x"),
        json!(0),
        json!(1),
        json!(false),
        json!(true),
    ] {
        for (method, params) in [
            ("tools/call", bad.clone()),
            (
                "tools/call",
                json!({"name": "list_tasks", "arguments": bad}),
            ),
            ("tools/call", json!({"name": "list_tasks", "_meta": bad})),
            ("tools/list", bad.clone()),
            ("ping", bad.clone()),
            ("initialize", bad.clone()),
        ] {
            id += 1;
            let r =
                s.request(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
            assert_eq!(r["error"]["code"], -32602, "{method} {params}: {r}");
        }
        id += 1;
        let r = s.request(&call(id, "list_tasks", &json!({})));
        assert_eq!(r["result"]["isError"], false, "{r}");
    }
    // 没有编号可用时编号为 null
    for (raw, code) in [
        ("{bad", -32700),
        ("[]", -32600),
        ("3", -32600),
        (r#"{"jsonrpc":"2.0","id":{},"method":"ping"}"#, -32600),
    ] {
        s.send_raw(raw.as_bytes());
        let r = s.recv();
        assert_eq!(
            (&r["id"], &r["error"]["code"]),
            (&Value::Null, &json!(code)),
            "{raw}: {r}"
        );
    }
    // 过长的一行丢掉
    s.send_raw(&vec![b'x'; bili23_rpc::message::MAX_MESSAGE + 10]);
    assert_eq!(s.recv()["error"]["code"], -32600);
    // 空行、不认识的通知、形状不对的通知都没有回复
    s.send_raw(b"");
    s.send(&json!({"jsonrpc": "2.0", "method": "notifications/nope"}));
    s.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": []}));
    let r = s.request(&json!({"jsonrpc": "2.0", "id": 1, "method": "nope"}));
    assert_eq!(r["error"]["code"], -32601, "{r}");
    let r = s.request(&call(2, "nope", &json!({})));
    assert_eq!(r["error"]["code"], -32602, "{r}");
    // 参数的内容不对：交给模型看的错误
    let r = s.request(&call(3, "list_tasks", &json!({"path": "x"})));
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(
        r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("ARG_INVALID")
    );
    let r = s.request(&json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list"}));
    assert_eq!(tools(&r), ALL);
    s.close();
}

#[test]
fn read_only_offers_only_queries() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = Server::start(tmp.path(), &["--read-only"]);
    s.initialize("2025-06-18");
    let r = s.request(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}));
    assert_eq!(tools(&r), READ_ONLY);
    for t in r["result"]["tools"].as_array().unwrap() {
        assert_eq!(t["annotations"]["readOnlyHint"], true, "{t}");
    }
    let r = s.request(&call(2, "cancel_tasks", &json!({"task_ids": ["x"]})));
    assert_eq!(r["result"]["isError"], true, "{r}");
    s.close();
}

/// 界面打开时，`bili23 mcp` 在几秒内让出下载，自己继续运行；界面退出之后又能管下载（ADR-010 方案 C）。
#[tokio::test(flavor = "multi_thread")]
async fn hands_downloads_over_to_the_gui() {
    let tmp = tempfile::tempdir().unwrap();
    seed(tmp.path()).await;
    let id = TaskId::from_u128(1).to_string();
    let mut s = Server::start(tmp.path(), &[]);
    s.initialize("2025-06-18");
    // 只查询时不占用；操作任务时才占用
    s.request(&call(1, "list_tasks", &json!({})));
    let gui = Harness::new(tmp.path(), "", None).app();
    assert_eq!(gui.engine_holder(), None);
    let pause = |n| call(n, "pause_tasks", &json!({"task_ids": [&id]}));
    let r = s.request(&pause(2));
    assert_eq!(r["result"]["isError"], false, "{r}");
    assert_eq!(gui.engine_holder().unwrap().1, "bili23-mcp");

    let start = Instant::now();
    gui.start_tasks_or_take_over(Duration::from_secs(20))
        .await
        .unwrap();
    assert!(start.elapsed() < Duration::from_secs(5), "{start:?}");
    assert_eq!(gui.engine_holder().unwrap().0, std::process::id());
    let r = s.request(&pause(3));
    assert_eq!(r["result"]["isError"], true, "{r}");
    assert!(
        r["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("IO_ENGINE_BUSY"),
        "{r}"
    );
    let r = s.request(&call(4, "list_tasks", &json!({})));
    assert_eq!(r["result"]["structuredContent"]["tasks"][0]["title"], TITLE);
    gui.shutdown(Duration::from_secs(5)).await;
    let r = s.request(&pause(5));
    assert_eq!(r["result"]["isError"], false, "{r}");

    // 强行结束之后，界面照常启动
    let gui = Harness::new(tmp.path(), "", None).app();
    s.child.kill().unwrap();
    s.child.wait().unwrap();
    gui.start_tasks_or_take_over(Duration::from_secs(20))
        .await
        .unwrap();
    gui.shutdown(Duration::from_secs(5)).await;
}

/// 界面在 `bili23 mcp` 运行期间登录、保存标签页、改设置：改设置马上生效，它退出时不盖掉另外两样（P7 清单 F1～F3）。
#[tokio::test(flavor = "multi_thread")]
async fn keeps_what_the_gui_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let gui = Harness::new(tmp.path(), "[parse]\nrestore_sessions = true\n", None).app();
    let mut s = Server::start(tmp.path(), &[]);
    s.initialize("2025-06-18");
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    assert_eq!(tools(&s.request(&list)), ALL);
    gui.config_set("mcp.read_only", json!(true)).await.unwrap();
    assert_eq!(tools(&s.request(&list)), READ_ONLY);

    let state = tmp.path().join("data/state");
    std::fs::create_dir_all(&state).unwrap();
    let device = json!({"device": {"cookies": {}, "buvid_expires": 0}, "active_uid": "test-user", "login_at_ms": 5});
    let tabs = json!({"sessions": [{"title": TITLE, "policy": "natural", "sources": []}]});
    std::fs::write(state.join("device.json"), device.to_string()).unwrap();
    std::fs::write(state.join("sessions.json"), tabs.to_string()).unwrap();
    s.close();
    let read = |name: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(state.join(name)).unwrap()).unwrap()
    };
    assert_eq!(read("device.json")["active_uid"], "test-user");
    assert_eq!(read("sessions.json"), tabs);
}

/// 标准输入一开始就是关闭的：正常退出，标准输出为空。
#[test]
fn exits_when_stdin_is_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Server::start(tmp.path(), &[]);
    let err = s.close();
    assert!(!err.contains("panicked"), "{err}");
}
