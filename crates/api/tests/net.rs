//! 网络层集成测试：真实的 reqwest 传输层对本机服务器（P2 清单第 1 项）。
//!
//! 重点是 #509 的回归测试 `proxy_tunnel_failures_do_not_leak`：假 HTTP CONNECT 代理在"CONNECT 成功之后"
//! 制造各种失败，断言每次都在超时内失败、假代理一侧的连接全部被客户端关闭，之后的请求仍然成功。
//! reqwest 不公开连接池的状态，所以"池容量不减少"从代理一侧观察连接是否被关闭、再加"之后的请求仍成功"间接证明。

use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bili23_api::endpoints;
use bili23_api::net::{
    ApiClient, ApiRequest, CookieStore, HttpConfig, HttpTransport, Method, Payload, ProxyConfig,
    ProxyMode, Purpose, ResponseKind, Transport, TransportErrorKind, WireRequest,
};
use bili23_domain::ErrorCode;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// 读到请求头结束（`\r\n\r\n`），返回请求头文本；对端关闭时返回 `None`。
async fn read_head(s: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        match s.read(&mut byte).await {
            Ok(0) | Err(_) => return None,
            Ok(_) => buf.push(byte[0]),
        }
        if buf.ends_with(b"\r\n\r\n") {
            return Some(String::from_utf8_lossy(&buf).into_owned());
        }
    }
}

/// 一直读到对端关闭。
async fn drain(s: &mut TcpStream) {
    let mut buf = [0u8; 1024];
    while matches!(s.read(&mut buf).await, Ok(n) if n > 0) {}
}

async fn respond(s: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &[u8]) {
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        let _ = write!(head, "{k}: {v}\r\n");
    }
    head.push_str("\r\n");
    let _ = s.write_all(head.as_bytes()).await;
    let _ = s.write_all(body).await;
    let _ = s.shutdown().await;
}

#[derive(Clone, Copy, Debug)]
enum ProxyFault {
    /// CONNECT 返回 200 后立即断开
    CloseAfterConnect,
    /// CONNECT 返回 200 后发送非 TLS 数据
    GarbageAfterConnect,
    /// CONNECT 返回 200 后一直不响应
    HangAfterConnect,
    /// 要求认证
    AuthRequired,
}

/// 假 HTTP CONNECT 代理。`open` 统计尚未被客户端关闭的连接数。
async fn fake_proxy(fault: ProxyFault) -> (String, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let open = Arc::new(AtomicUsize::new(0));
    let total = Arc::new(AtomicUsize::new(0));
    let (o, t) = (open.clone(), total.clone());
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            o.fetch_add(1, Ordering::SeqCst);
            t.fetch_add(1, Ordering::SeqCst);
            let o = o.clone();
            tokio::spawn(async move {
                if let Some(head) = read_head(&mut s).await {
                    if head.starts_with("CONNECT ") {
                        if let ProxyFault::AuthRequired = fault {
                            respond(&mut s, "407 Proxy Authentication Required", &[], b"").await;
                        } else {
                            let _ = s
                                .write_all(
                                    b"HTTP/1.1 200 Connection established

",
                                )
                                .await;
                            match fault {
                                ProxyFault::CloseAfterConnect => {
                                    let _ = s.shutdown().await;
                                }
                                ProxyFault::GarbageAfterConnect => {
                                    // 等客户端发出 ClientHello 后再回垃圾数据，否则会和 200 一起被隧道读掉
                                    tokio::time::sleep(Duration::from_millis(30)).await;
                                    let _ = s
                                        .write_all(
                                            b"this is definitely not a tls server hello
",
                                        )
                                        .await;
                                }
                                _ => {}
                            }
                            drain(&mut s).await;
                        }
                    } else {
                        // 普通 http:// 请求（正向代理）：直接回一个成功的 JSON
                        respond(
                            &mut s,
                            "200 OK",
                            &[("Content-Type", "application/json")],
                            br#"{"code":0}"#,
                        )
                        .await;
                        drain(&mut s).await;
                    }
                }
                o.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    (format!("http://{addr}"), open, total)
}

fn wire(url: &str, response: ResponseKind) -> WireRequest {
    WireRequest {
        endpoint: "TEST",
        method: Method::Get,
        url: url.to_owned(),
        query: vec![],
        headers: vec![],
        body: None,
        response,
    }
}

fn via(proxy: &str, connect_timeout: Duration) -> HttpTransport {
    let mut cfg = HttpConfig::new(
        Purpose::Api,
        ProxyConfig::Manual {
            url: proxy.to_owned(),
            username: None,
            password: None,
        },
        "bili23-test",
    );
    cfg.connect_timeout = connect_timeout;
    cfg.read_timeout = connect_timeout;
    cfg.total_timeout = Some(connect_timeout * 3);
    HttpTransport::new(&cfg).unwrap()
}

async fn wait_closed(open: &AtomicUsize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while open.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(open.load(Ordering::SeqCst), 0, "仍有连接没有被客户端关闭");
}

async fn hammer(fault: ProxyFault, rounds: usize, parallel: usize, expect: TransportErrorKind) {
    let (proxy, open, total) = fake_proxy(fault).await;
    let t = Arc::new(via(&proxy, Duration::from_secs(1)));
    let started = Instant::now();
    for _ in 0..rounds {
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..parallel {
            let t = t.clone();
            set.spawn(async move {
                let r = t
                    .execute(&wire(
                        "https://api.bilibili.com/x/web-interface/nav",
                        ResponseKind::Json,
                    ))
                    .await;
                r.unwrap_err()
            });
        }
        while let Some(e) = set.join_next().await {
            let e = e.unwrap();
            assert_eq!(e.kind, expect, "{fault:?}: {e}");
            assert!(e.via_proxy);
        }
    }
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{fault:?} 用时过长"
    );
    assert!(total.load(Ordering::SeqCst) >= rounds * parallel);
    wait_closed(&open).await;
    // 同一个客户端，之后的请求仍然成功（连接池没有被占满）
    let ok = t
        .execute(&wire("http://127.0.0.1:9/ok", ResponseKind::Json))
        .await
        .unwrap();
    assert_eq!(ok.payload, Payload::Json(serde_json::json!({"code": 0})));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn proxy_tunnel_failures_do_not_leak() {
    hammer(
        ProxyFault::CloseAfterConnect,
        50,
        4,
        TransportErrorKind::ProxyTunnel,
    )
    .await;
    hammer(
        ProxyFault::GarbageAfterConnect,
        50,
        4,
        TransportErrorKind::ProxyTunnel,
    )
    .await;
    hammer(
        ProxyFault::HangAfterConnect,
        2,
        10,
        TransportErrorKind::Timeout,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn proxy_auth_and_unreachable_proxy() {
    let (proxy, open, _) = fake_proxy(ProxyFault::AuthRequired).await;
    let e = via(&proxy, Duration::from_secs(2))
        .execute(&wire("https://api.bilibili.com/", ResponseKind::Json))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::ProxyAuth, "{e}");
    wait_closed(&open).await;

    // 代理端口上没有人监听（2.x 的典型场景：代理软件退出后系统代理没有还原）。
    // Windows 上连接本机未监听的端口要约 2 秒才会被拒绝（SYN 重传），所以超时放宽到 10 秒
    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = dead.local_addr().unwrap();
    drop(dead);
    let t = via(&format!("http://{addr}"), Duration::from_secs(10));
    let e = t
        .execute(&wire("https://api.bilibili.com/", ResponseKind::Json))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::ProxyConnect, "{e}");
    let e = t
        .execute(&wire("http://api.bilibili.com/", ResponseKind::Json))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::ProxyConnect, "{e}");

    // 经 ApiClient 后的错误码与 context
    let c = ApiClient::new(Arc::new(t), Arc::new(CookieStore::new()), ProxyMode::Manual);
    let err = c
        .json(&ApiRequest::new(&endpoints::GEN_WEB_TICKET))
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::NetProxyConnect);
    assert_eq!(err.context["proxy_mode"], "manual");
    assert_eq!(err.context["via_proxy"], true);
}

/// 本机 HTTP 服务器，按路径返回不同的响应。
async fn origin() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let Some(head) = read_head(&mut s).await else {
                    return;
                };
                let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let route = path.split('?').next().unwrap_or("/");
                match route {
                    "/json" => {
                        let body = format!(r#"{{"code":0,"path":"{path}"}}"#);
                        respond(
                            &mut s,
                            "200 OK",
                            &[("Set-Cookie", "buvid3=b3; Domain=.bilibili.com; Path=/")],
                            body.as_bytes(),
                        )
                        .await;
                    }
                    "/text" => respond(&mut s, "200 OK", &[], "你好".as_bytes()).await,
                    "/bytes" => respond(&mut s, "200 OK", &[], &[0, 1, 2, 255]).await,
                    "/badjson" => respond(&mut s, "200 OK", &[], b"<html>").await,
                    "/412" => respond(&mut s, "412 Precondition Failed", &[], b"blocked").await,
                    "/redirect-out" => {
                        respond(
                            &mut s,
                            "302 Found",
                            &[("Location", "http://evil.example/")],
                            b"",
                        )
                        .await;
                    }
                    "/hang" => {
                        drain(&mut s).await;
                    }
                    _ => respond(&mut s, "404 Not Found", &[], b"").await,
                }
            });
        }
    });
    format!("http://{addr}")
}

fn direct(read_timeout: Duration) -> HttpTransport {
    let mut cfg = HttpConfig::new(Purpose::Api, ProxyConfig::Disabled, "bili23-test");
    cfg.read_timeout = read_timeout;
    cfg.connect_timeout = Duration::from_secs(10);
    HttpTransport::new(&cfg).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn direct_transport_payloads_and_errors() {
    let base = origin().await;
    let t = direct(Duration::from_secs(1));

    let mut req = wire(&format!("{base}/json"), ResponseKind::Json);
    req.query = vec![("a".into(), "1 2".into())];
    let r = t.execute(&req).await.unwrap();
    assert_eq!(r.status, 200);
    let Payload::Json(v) = &r.payload else {
        panic!("{r:?}")
    };
    assert_eq!(v["path"], "/json?a=1+2");
    assert_eq!(r.headers_named("set-cookie").count(), 1);

    let r = t
        .execute(&wire(&format!("{base}/text"), ResponseKind::Text))
        .await
        .unwrap();
    assert_eq!(r.payload, Payload::Text("你好".into()));
    let r = t
        .execute(&wire(&format!("{base}/bytes"), ResponseKind::Bytes))
        .await
        .unwrap();
    assert_eq!(r.payload, Payload::Bytes(vec![0, 1, 2, 255]));
    let r = t
        .execute(&wire(&format!("{base}/text"), ResponseKind::RedirectUrl))
        .await
        .unwrap();
    assert_eq!(r.payload, Payload::Redirect(format!("{base}/text")));
    let r = t
        .execute(&wire(&format!("{base}/412"), ResponseKind::Json))
        .await
        .unwrap();
    assert_eq!(
        (r.status, r.payload),
        (412, Payload::Text("blocked".into()))
    );

    let e = t
        .execute(&wire(&format!("{base}/badjson"), ResponseKind::Json))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::Decode);
    let e = t
        .execute(&wire(
            &format!("{base}/redirect-out"),
            ResponseKind::RedirectUrl,
        ))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::RedirectBlocked, "{e}");
    assert!(!e.message.contains("w_rid"));
    let e = t
        .execute(&wire(&format!("{base}/hang"), ResponseKind::Json))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::Timeout, "{e}");
    assert!(!e.via_proxy);

    let dead = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = dead.local_addr().unwrap();
    drop(dead);
    // reqwest 的读超时也覆盖"等待响应头"的阶段，Windows 上被拒绝要约 2 秒，这里用更长的读超时
    let e = direct(Duration::from_secs(10))
        .execute(&wire(&format!("http://{addr}/"), ResponseKind::Json))
        .await
        .unwrap_err();
    assert_eq!(e.kind, TransportErrorKind::Connect, "{e}");

    // POST + JSON 请求体、原样请求体
    let mut post = wire(&format!("{base}/json"), ResponseKind::Json);
    post.method = Method::Post;
    post.body = Some(bili23_api::net::Body::Json(serde_json::json!({"k": 1})));
    assert_eq!(t.execute(&post).await.unwrap().status, 200);
    post.body = Some(bili23_api::net::Body::Raw {
        content_type: "text/plain".into(),
        data: b"x".to_vec(),
    });
    post.headers = vec![("X-Test".into(), "1".into())];
    assert_eq!(t.execute(&post).await.unwrap().status, 200);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dns_failure_is_classified() {
    let t = direct(Duration::from_secs(5));
    let e = t
        .execute(&wire(
            "http://bili23-next-test.invalid/",
            ResponseKind::Json,
        ))
        .await
        .unwrap_err();
    assert!(
        matches!(
            e.kind,
            TransportErrorKind::Dns | TransportErrorKind::Connect
        ),
        "{e}"
    );
}

/// 长跑压测每轮之间的间隔，见 [`proxy_tunnel_failures_long_run`]。
const ROUND_GAP: Duration = Duration::from_secs(5);

/// #509 的长时间版本（ADR-003"验证方式"：连续运行 2 小时以上）。只在本机手动运行：
/// `cargo nextest run -p bili23-api --test net --run-ignored only`，时长由 `BILI23_LEAK_MINUTES` 指定（默认 120）。
///
/// 每轮约新建 340 条连接，由客户端主动关闭，关闭后在本机进入 `TIME_WAIT` 状态（Windows 默认 120 秒）。
/// 不节流时建连速度会超过临时端口（Windows 默认 16384 个）的回收速度，约 50 分钟后报 os error 10048，
/// 那是测试本身耗尽了端口，不是泄漏（期间 `ESTABLISHED` 数保持平稳）。所以每轮之间等 `ROUND_GAP`，
/// 把速度压到约 50 条/秒。泄漏由每次 `hammer` 结尾的 `wait_closed` 判定。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "长时间压测，本机手动运行（P2 清单第 10 项）"]
async fn proxy_tunnel_failures_long_run() {
    let minutes: u64 = std::env::var("BILI23_LEAK_MINUTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    let until = Instant::now() + Duration::from_secs(minutes * 60);
    let mut rounds = 0u64;
    while Instant::now() < until {
        hammer(
            ProxyFault::CloseAfterConnect,
            20,
            8,
            TransportErrorKind::ProxyTunnel,
        )
        .await;
        hammer(
            ProxyFault::GarbageAfterConnect,
            20,
            8,
            TransportErrorKind::ProxyTunnel,
        )
        .await;
        hammer(
            ProxyFault::HangAfterConnect,
            1,
            16,
            TransportErrorKind::Timeout,
        )
        .await;
        rounds += 1;
        tokio::time::sleep(ROUND_GAP).await;
    }
    eprintln!("proxy leak long run: {rounds} rounds in {minutes} min");
}
