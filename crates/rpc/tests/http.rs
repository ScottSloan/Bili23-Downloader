//! 界面内的 HTTP 端点（P7 清单第 4 项）：直接在套接字上发送原始请求，核对每一项校验、随设置开关、令牌的更换与去向。

mod common;

use std::fmt::Write as _;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bili23_app::mcp::proof;
use bili23_domain::ErrorCode;
use bili23_rpc::http::{HttpServer, MAX_REQUESTS};
use bili23_rpc::message::MAX_MESSAGE;
use bili23_rpc::{Endpoint, EndpointState, McpServer};
use common::{TWO_PARTS, World};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

async fn start(w: &World) -> HttpServer {
    HttpServer::start(McpServer::new(w.tools.clone()), 0, TOKEN.into())
        .await
        .unwrap()
}

/// 一次请求的全部请求头，可以改掉或去掉任意一个。
struct Req {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Req {
    fn post(port: u16, body: &Value) -> Self {
        let headers = [
            ("Host", format!("127.0.0.1:{port}")),
            ("Authorization", format!("Bearer {TOKEN}")),
            ("Accept", "application/json, text/event-stream".into()),
            ("Content-Type", "application/json".into()),
        ];
        Self {
            line: "POST /mcp".into(),
            headers: headers.map(|(k, v)| (k.to_owned(), v)).into(),
            body: body.to_string().into_bytes(),
        }
    }
    fn line(mut self, l: &str) -> Self {
        self.line = l.into();
        self
    }
    fn without(mut self, name: &str) -> Self {
        self.headers.retain(|(k, _)| k != name);
        self
    }
    fn with(mut self, name: &str, v: impl Into<String>) -> Self {
        self.headers.push((name.into(), v.into()));
        self
    }
    fn set(self, name: &str, v: impl Into<String>) -> Self {
        self.without(name).with(name, v)
    }
    async fn send(self, port: u16) -> (u16, String) {
        let mut raw = format!("{} HTTP/1.1\r\nConnection: close\r\n", self.line);
        let has = |n: &str| self.headers.iter().any(|(k, _)| k == n);
        if !has("Content-Length") && !has("Transfer-Encoding") {
            let _ = write!(raw, "Content-Length: {}\r\n", self.body.len());
        }
        for (k, v) in &self.headers {
            let _ = write!(raw, "{k}: {v}\r\n");
        }
        let mut raw = (raw + "\r\n").into_bytes();
        raw.extend_from_slice(&self.body);
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        exchange(&mut s, &raw).await
    }
}

async fn exchange(s: &mut TcpStream, raw: &[u8]) -> (u16, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    s.write_all(raw).await.unwrap();
    let mut out = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), s.read_to_end(&mut out))
        .await
        .expect("没有回复")
        .unwrap();
    let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8(out[..at].to_vec())
        .unwrap()
        .to_lowercase();
    let mut body = out[at + 4..].to_vec();
    if head.contains("transfer-encoding: chunked") {
        let mut rest = &body[..];
        let mut whole = Vec::new();
        while let Some(n) = rest.windows(2).position(|w| w == b"\r\n") {
            let len = usize::from_str_radix(std::str::from_utf8(&rest[..n]).unwrap(), 16).unwrap();
            whole.extend_from_slice(&rest[n + 2..n + 2 + len]);
            rest = &rest[n + 4 + len..];
        }
        body = whole;
    }
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, String::from_utf8(body).unwrap())
}

/// 事件流或 JSON 中的回复。
fn message(text: &str) -> Value {
    let json = text
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .next_back()
        .unwrap_or(text);
    serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn rpc(id: u32, method: &str, params: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn list() -> Value {
    rpc(1, "tools/list", &json!({}))
}

fn call(name: &str, args: &Value) -> Value {
    rpc(1, "tools/call", &json!({"name": name, "arguments": args}))
}

#[tokio::test(flavor = "multi_thread")]
async fn refuses_everyone_without_the_token() {
    let w = World::new("");
    let s = start(&w).await;
    let port = s.port();
    // 用会发请求的工具，确认被拒绝时什么也没有执行
    let body = call("parse_url", &json!({"url": TWO_PARTS}));
    let ok = || Req::post(port, &body);
    let host = |h: &str| ok().set("Host", h);
    let other = TOKEN.replace('0', "1");
    let cases = [
        // 令牌
        (ok().without("Authorization"), 401),
        (ok().set("Authorization", ""), 401),
        (ok().set("Authorization", "Bearer "), 401),
        (ok().set("Authorization", TOKEN), 401),
        (ok().set("Authorization", format!("Basic {TOKEN}")), 401),
        (ok().set("Authorization", format!("Bearer {other}")), 401),
        (
            ok().set("Authorization", format!("Bearer {}", &TOKEN[1..])),
            401,
        ),
        (ok().set("Authorization", format!("Bearer {TOKEN}0")), 401),
        (ok().with("Authorization", format!("Bearer {TOKEN}")), 401),
        (
            ok().without("Authorization")
                .line(&format!("POST /mcp?token={TOKEN}")),
            401,
        ),
        // 来自网页的请求，令牌对也不行
        (ok().with("Origin", format!("http://127.0.0.1:{port}")), 403),
        (ok().with("Origin", "https://www.bilibili.com"), 403),
        (ok().with("Origin", "null"), 403),
        (
            ok().without("Authorization")
                .line("OPTIONS /mcp")
                .with("Origin", "https://a.test"),
            403,
        ),
        // 域名指到本机的网页（DNS 重绑定）
        (host("evil.test"), 403),
        (host(&format!("evil.test:{port}")), 403),
        (host(&format!("127.0.0.1.evil.test:{port}")), 403),
        (host("127.0.0.1"), 403),
        (host(&format!("127.0.0.1:{}", port ^ 1)), 403),
        (host(""), 403),
        (ok().with("Host", format!("127.0.0.1:{port}")), 403),
        (ok().line(&format!("POST http://evil.test:{port}/mcp")), 403),
        // 其他路径
        (ok().line("POST /"), 404),
        (ok().line("POST /mcp/"), 404),
        (
            ok().line("GET /.well-known/oauth-protected-resource")
                .without("Authorization"),
            404,
        ),
        // 过大
        (
            ok().with("Content-Length", (MAX_MESSAGE + 1).to_string()),
            413,
        ),
        // 没有协议会话，不提供单独的事件流
        (ok().line("GET /mcp"), 405),
        (ok().line("DELETE /mcp"), 405),
    ];
    for (i, (req, status)) in cases.into_iter().enumerate() {
        let (line, headers) = (req.line.clone(), req.headers.clone());
        let (got, text) = req.send(port).await;
        assert_eq!(got, status, "{i}: {line} {headers:?}: {text}");
        assert!(!text.contains(TOKEN));
    }
    // 不声明长度，边发边数
    let mut big = ok().with("Transfer-Encoding", "chunked");
    big.body = format!(
        "{:x}\r\n{}\r\n0\r\n\r\n",
        MAX_MESSAGE + 1,
        " ".repeat(MAX_MESSAGE + 1)
    )
    .into_bytes();
    assert_eq!(big.send(port).await.0, 413);
    assert!(w.net.seen.lock().unwrap().is_empty());

    // 刚好 1 MiB 可以；主机名写 localhost 也可以
    let mut full = ok().set("Host", format!("LocalHost:{port}"));
    full.body.resize(MAX_MESSAGE, b' ');
    let (status, text) = full.send(port).await;
    assert_eq!(status, 200, "{text}");
    assert_eq!(
        message(&text)["result"]["structuredContent"]["status"],
        "ready"
    );
    s.stop().await;
}

/// 只监听 127.0.0.1：从本机的其他地址也连不上。
#[tokio::test(flavor = "multi_thread")]
async fn listens_on_loopback_only() {
    let w = World::new("");
    let s = start(&w).await;
    let mut others = vec!["[::1]".to_owned()];
    // 只查路由，不发送数据
    let probe = UdpSocket::bind("0.0.0.0:0").unwrap();
    if probe.connect("192.0.2.1:9").is_ok() {
        others.push(probe.local_addr().unwrap().ip().to_string());
    }
    for ip in others {
        let r = tokio::time::timeout(
            Duration::from_secs(3),
            TcpStream::connect(format!("{ip}:{}", s.port())),
        )
        .await;
        assert!(!matches!(r, Ok(Ok(_))), "{ip}");
    }
    s.stop().await;
}

/// 两代协议、错误的消息形状、并发上限。
#[tokio::test(flavor = "multi_thread")]
async fn speaks_the_protocol() {
    let w = World::new("");
    let s = start(&w).await;
    let port = s.port();
    let ask = async |v: Value| {
        let (status, text) = Req::post(port, &v).send(port).await;
        (status, message(&text))
    };
    let init = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}});
    let (_, r) = ask(rpc(1, "initialize", &init)).await;
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18", "{r}");
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    assert_eq!(Req::post(port, &note).send(port).await.0, 202);
    let old = |v: &Value| Req::post(port, v).with("MCP-Protocol-Version", "2025-06-18");
    let (_, text) = old(&list()).send(port).await;
    assert_eq!(
        message(&text)["result"]["tools"].as_array().unwrap().len(),
        13
    );
    // 每个请求自带版本的一代
    let meta = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "t", "version": "1"}});
    let body = rpc(
        5,
        "tools/call",
        &json!({"_meta": meta, "name": "list_tasks"}),
    );
    let (status, text) = Req::post(port, &body)
        .with("MCP-Protocol-Version", "2026-07-28")
        .with("Mcp-Method", "tools/call")
        .with("Mcp-Name", "list_tasks")
        .send(port)
        .await;
    let r = message(&text);
    assert_eq!((status, &r["id"]), (200, &json!(5)), "{r}");
    assert_eq!(r["result"]["structuredContent"]["tasks"], json!([]), "{r}");

    // #583：回带编号的错误，不执行
    for bad in [json!([]), json!(""), json!(0), json!(false)] {
        for p in [bad.clone(), json!({"name": "list_tasks", "arguments": bad})] {
            let (status, r) = ask(rpc(9, "tools/call", &p)).await;
            assert_eq!((status, &r["id"]), (400, &json!(9)), "{p}: {r}");
            assert_eq!(r["error"]["code"], -32602, "{p}: {r}");
        }
    }
    let mut broken = Req::post(port, &Value::Null);
    broken.body = b"{bad".to_vec();
    let (status, text) = broken.send(port).await;
    assert_eq!(
        (status, &message(&text)["error"]["code"]),
        (400, &json!(-32700))
    );

    // 名额都被没有发完的请求占着时，超出的请求立即被拒；断开之后让出名额
    let mut waiting = Vec::new();
    for _ in 0..MAX_REQUESTS {
        use tokio::io::AsyncWriteExt;
        let mut c = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: 9\r\n\r\n"
        );
        c.write_all(head.as_bytes()).await.unwrap();
        waiting.push(c);
    }
    let refused = async |expected: bool| {
        for _ in 0..200 {
            if (old(&list()).send(port).await.0 == 503) == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("503：{expected}");
    };
    refused(true).await;
    drop(waiting);
    refused(false).await;
    // 停止时不等没有回复的请求
    w.net.hang_lists.store(true, Ordering::SeqCst);
    let body = call("parse_url", &json!({"url": common::LIST}));
    let t = tokio::spawn(Req::post(port, &body).send(port));
    while w.net.count("P18") == 0 {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let at = std::time::Instant::now();
    s.stop().await;
    assert!(at.elapsed() < Duration::from_secs(3), "{:?}", at.elapsed());
    t.abort();
    w.net.hang_lists.store(false, Ordering::SeqCst);
}

async fn settled(e: &Endpoint, ok: impl Fn(&EndpointState) -> bool) -> EndpointState {
    let mut rx = e.state();
    let s = tokio::time::timeout(Duration::from_secs(10), rx.wait_for(|s| ok(s)))
        .await
        .unwrap_or_else(|_| panic!("状态没有变成预期的：{e:?}"));
    s.unwrap().clone()
}

async fn free_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap().port()
}

async fn status(port: u16, token: &str) -> u16 {
    Req::post(port, &list())
        .set("Authorization", format!("Bearer {token}"))
        .send(port)
        .await
        .0
}

async fn closed(port: u16) -> bool {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await.is_ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn follows_the_settings() {
    let w = World::new("");
    let file = w.dir.path().join("data/mcp.endpoint");
    let token = async || w.app.mcp_token().await.unwrap();
    let set = async |k: &str, v: Value| {
        w.app.config_set(k, v).await.unwrap();
    };
    let e = Endpoint::new(w.app.clone());
    let run = tokio::spawn({
        let e = e.clone();
        async move { e.run().await }
    });
    // 默认关闭：不监听，也不碰凭据库
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(*e.state().borrow(), EndpointState::Off);
    assert_eq!(token().await, None);

    let (a, b) = (free_port().await, free_port().await);
    set("mcp.port", json!(a)).await;
    set("mcp.enabled", json!(true)).await;
    settled(&e, |s| *s == EndpointState::Running { port: a }).await;
    let first = token().await.unwrap();
    assert_eq!(first.len(), 64);
    assert_eq!(status(a, &first).await, 200);
    assert!(file.exists());

    // 换端口：旧的关掉，令牌不变
    set("mcp.port", json!(b)).await;
    settled(&e, |s| *s == EndpointState::Running { port: b }).await;
    assert!(closed(a).await);
    assert_eq!(status(b, &first).await, 200);
    // 无关的设置不影响它
    set("mcp.read_only", json!(true)).await;
    // 换令牌：旧的立即失效
    let second = e.reset_token().await.unwrap();
    assert_ne!(first, second);
    assert_eq!(token().await.as_deref(), Some(&*second));
    assert_eq!(status(b, &first).await, 401);
    assert_eq!(status(b, &second).await, 200);

    // 端口被占用：报错，不自动换；让出后改一下设置就重试
    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let busy = other.local_addr().unwrap().port();
    set("mcp.port", json!(busy)).await;
    let EndpointState::Failed(err) = settled(&e, |s| matches!(s, EndpointState::Failed(_))).await
    else {
        unreachable!()
    };
    assert_eq!(err.context["reason"], "port_in_use", "{err:?}");
    assert_eq!(err.context["port"], busy);
    assert!(!file.exists());
    drop(other);
    e.apply().await;
    assert_eq!(*e.state().borrow(), EndpointState::Running { port: busy });

    set("mcp.enabled", json!(false)).await;
    settled(&e, |s| *s == EndpointState::Off).await;
    assert!(closed(busy).await);
    assert!(!file.exists());
    // 关着的时候也能换令牌
    let third = e.reset_token().await.unwrap();
    assert_eq!(*e.state().borrow(), EndpointState::Off);
    set("mcp.enabled", json!(true)).await;
    settled(&e, |s| *s == EndpointState::Running { port: busy }).await;
    assert_eq!(status(busy, &third).await, 200);

    // 退出之后不再打开
    e.close().await;
    assert!(closed(busy).await);
    set("mcp.port", json!(a)).await;
    e.apply().await;
    assert_eq!(*e.state().borrow(), EndpointState::Off);
    run.abort();
    // 端口的范围
    let err = w.app.config_set("mcp.port", json!(80)).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::CfgInvalid);
    assert!(w.app.config_set("mcp.port", json!(70000)).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn stays_off_without_a_credential_store() {
    let port = free_port().await;
    let w = World::with_secrets(
        &format!("[mcp]\nenabled = true\nport = {port}\n"),
        std::sync::Arc::new(common::BrokenSecrets),
    );
    let e = Endpoint::new(w.app.clone());
    e.apply().await;
    let state = e.state().borrow().clone();
    let EndpointState::Failed(err) = state else {
        panic!("{state:?}")
    };
    assert_eq!(err.code, ErrorCode::IoSecretUnavailable);
    assert!(closed(port).await);
    assert!(e.reset_token().await.is_err());
}

/// 证明身份的路径不需要令牌，也不透露令牌。
#[tokio::test(flavor = "multi_thread")]
async fn proves_itself() {
    let w = World::new("");
    let s = start(&w).await;
    let port = s.port();
    let nonce = "ab".repeat(32);
    let ask = |n: &str| {
        Req::post(port, &Value::Null)
            .without("Authorization")
            .line("GET /mcp/proof")
            .with("X-Bili23-Nonce", n)
    };
    let (status, text) = ask(&nonce).send(port).await;
    assert_eq!((status, text), (200, proof(TOKEN, port, &nonce)));
    for bad in ["", "ab", &"zz".repeat(32), &"ab".repeat(33)] {
        assert_eq!(ask(bad).send(port).await.0, 400);
    }
    let web = ask(&nonce).with("Origin", "https://a.test");
    assert_eq!(web.send(port).await.0, 403);
    s.stop().await;
}

fn scan(dir: &Path, needle: &str, files: &mut usize) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            scan(&p, needle, files);
        } else if let Ok(raw) = std::fs::read(&p) {
            *files += 1;
            assert!(
                !raw.windows(needle.len()).any(|w| w == needle.as_bytes()),
                "{}",
                p.display()
            );
        }
    }
}

/// 日志开到最细，走一遍正常与被拒的请求：数据目录、日志、导出的设置、诊断包里都没有令牌。
#[tokio::test(flavor = "multi_thread")]
async fn the_token_is_never_written_down() {
    let w = World::new("");
    let logs = w.dir.path().join("logs");
    let (guard, _) = bili23_app::logging::init(&bili23_app::logging::LogOptions {
        dir: logs.clone(),
        file_prefix: "bili23-test".into(),
        stderr: None,
        file: "trace".into(),
        ansi: false,
    })
    .unwrap();
    let port = free_port().await;
    w.app.config_set("mcp.port", json!(port)).await.unwrap();
    w.app.config_set("mcp.enabled", json!(true)).await.unwrap();
    let e = Endpoint::new(w.app.clone());
    e.apply().await;
    let old = w.app.mcp_token().await.unwrap().unwrap();
    assert_eq!(status(port, &old).await, 200);
    let new = e.reset_token().await.unwrap();
    assert_eq!(status(port, &old).await, 401);
    let (code, _) = Req::post(port, &call("parse_url", &json!({"url": TWO_PARTS})))
        .set("Authorization", format!("Bearer {new}"))
        .send(port)
        .await;
    assert_eq!(code, 200);
    // 日志在后台写，等它写完再打包
    drop(guard);
    let export = w.app.config_export().await;
    let zip = w.dir.path().join("bundle.zip");
    w.app.system_doctor_bundle(zip.clone(), true).await.unwrap();
    e.close().await;

    let mut texts = vec![export];
    let mut z = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
    for i in 0..z.len() {
        texts.push(std::io::read_to_string(z.by_index(i).unwrap()).unwrap());
    }
    // 确认真的记了日志，并且进了诊断包
    assert!(texts.iter().any(|t| t.contains("missing or wrong token")));
    let mut files = 0;
    for t in [&old, &new] {
        assert!(texts.iter().all(|x| !x.contains(t.as_str())));
        scan(w.dir.path(), t, &mut files);
    }
    assert!(files > 6, "{files}");
}
