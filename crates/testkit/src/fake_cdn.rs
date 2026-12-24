//! 假 CDN（P3 执行清单第 6 项"故障注入套件"）：每个"节点"是本机回环上的一个独立监听端口，
//! 因此在下载器看来每个节点的 `host:port` 都不同，节点健康度可以按主机区分。
//!
//! 只实现下载器用到的那部分 HTTP/1.1：GET / HEAD、`Range: bytes=a-b` / `bytes=a-`、Keep-Alive。
//! 每个"节点 × 对象"可以设置一种行为（返回状态码、不响应、发一半断开、区间不符、无 Content-Type……），
//! 可以只对前 N 次请求生效，用来模拟短暂故障。
//!
//! 不访问外网，也不依赖任何真实的 B 站地址（R6 §2.5 第 6 条）。

use std::collections::HashMap;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// 节点对某个对象的行为。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Behavior {
    /// 正常：支持 Range，带 Content-Type、Content-Length、ETag
    Ok,
    /// 返回给定的状态码（正文为 `text/plain`）
    Status(u16),
    /// 接受连接、读完请求后一直不响应（模拟读停滞）
    Hang,
    /// 响应头正常，发出这么多字节的正文后断开连接
    DropAfter(usize),
    /// 返回 206，但 Content-Range 的起点比请求的多 1（节点给的不是所请求的区间，#449）
    WrongRange,
    /// 忽略 Range，返回 200 和整个文件
    IgnoreRange,
    /// 正文中每 4096 字节翻转一个字节（MD5 校验应当失败）
    Corrupt,
    /// 正常，但不带 Content-Type（R6 §2.5 用例 C）
    NoContentType,
    /// 返回 200 的 HTML 页面（运营商劫持页之类）
    Html,
    /// 正常，但限速到每秒这么多字节
    Slow(usize),
    /// HEAD 返回给定的状态码（`text/html`），GET 正常（2.x #569：upos-sz-mirrorcosov 对 HEAD 回 567、对 Range GET 回 206）
    HeadStatus(u16),
}

/// 对象。
#[derive(Debug, Clone)]
pub struct Object {
    /// 内容
    pub data: Arc<Vec<u8>>,
    /// ETag（不含引号）；为 `None` 时不发 ETag（PCDN）
    pub etag: Option<String>,
}

#[derive(Debug, Clone)]
struct Rule {
    behavior: Behavior,
    /// 先放过这么多次请求（按正常处理）
    skip: usize,
    /// 之后生效的次数；None 表示一直生效
    times: Option<usize>,
}

#[derive(Debug, Default)]
struct State {
    objects: HashMap<String, Object>,
    /// (节点, 对象) → 规则
    behaviors: HashMap<(String, String), Rule>,
    hits: HashMap<String, usize>,
    /// 节点 → 收到的 HEAD 请求数
    heads: HashMap<String, usize>,
    /// 节点 → 发出的正文字节数
    sent: HashMap<String, u64>,
}

/// 一个节点。
#[derive(Debug, Clone)]
pub struct Node {
    /// 节点名
    pub name: String,
    /// 监听地址
    pub addr: SocketAddr,
}

/// 假 CDN。丢弃时各节点的监听任务随运行时一起结束。
#[derive(Debug, Clone)]
pub struct FakeCdn {
    nodes: Vec<Node>,
    state: Arc<Mutex<State>>,
    open: Arc<AtomicUsize>,
}

impl FakeCdn {
    /// 启动若干节点（必须在 tokio 运行时中调用）。
    ///
    /// # Panics
    ///
    /// 无法在回环地址上监听时。
    pub async fn start(names: &[&str]) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let open = Arc::new(AtomicUsize::new(0));
        let mut nodes = Vec::new();
        for name in names {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("addr");
            nodes.push(Node {
                name: (*name).to_owned(),
                addr,
            });
            let state = state.clone();
            let open = open.clone();
            let node = (*name).to_owned();
            tokio::spawn(async move {
                while let Ok((sock, _)) = listener.accept().await {
                    let state = state.clone();
                    let open = open.clone();
                    let node = node.clone();
                    open.fetch_add(1, Ordering::SeqCst);
                    tokio::spawn(async move {
                        let _ = serve(sock, &node, &state).await;
                        open.fetch_sub(1, Ordering::SeqCst);
                    });
                }
            });
        }
        Self { nodes, state, open }
    }

    /// 全部节点。
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    fn node(&self, name: &str) -> &Node {
        self.nodes
            .iter()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("没有节点 {name}"))
    }

    /// 节点的 `host:port`。
    pub fn host(&self, node: &str) -> String {
        self.node(node).addr.to_string()
    }

    /// 对象在某个节点上的地址。
    pub fn url(&self, node: &str, object: &str) -> String {
        format!("http://{}/{object}?node={node}", self.node(node).addr)
    }

    /// 放入一个对象（所有节点共用）。
    ///
    /// # Panics
    ///
    /// 内部锁中毒时。
    pub fn put(&self, name: &str, data: Vec<u8>, etag: Option<String>) {
        self.state.lock().unwrap().objects.insert(
            name.to_owned(),
            Object {
                data: Arc::new(data),
                etag,
            },
        );
    }

    /// 设置节点对对象的行为，一直生效。
    pub fn set(&self, node: &str, object: &str, behavior: Behavior) {
        self.set_times(node, object, behavior, None);
    }

    /// 设置节点对对象的行为，只对接下来的 `times` 次请求生效（之后恢复正常）。
    ///
    /// # Panics
    ///
    /// 内部锁中毒时。
    pub fn set_times(&self, node: &str, object: &str, behavior: Behavior, times: Option<usize>) {
        self.set_window(node, object, behavior, 0, times);
    }

    /// 先放过 `skip` 次请求，之后的 `times` 次按 `behavior` 处理（例如跳过探测的 HEAD，只让分片请求出错）。
    ///
    /// # Panics
    ///
    /// 内部锁中毒时。
    pub fn set_window(
        &self,
        node: &str,
        object: &str,
        behavior: Behavior,
        skip: usize,
        times: Option<usize>,
    ) {
        self.state.lock().unwrap().behaviors.insert(
            (node.to_owned(), object.to_owned()),
            Rule {
                behavior,
                skip,
                times,
            },
        );
    }

    /// 节点收到的请求数。
    ///
    /// # Panics
    ///
    /// 内部锁中毒时。
    pub fn hits(&self, node: &str) -> usize {
        self.state
            .lock()
            .unwrap()
            .hits
            .get(node)
            .copied()
            .unwrap_or(0)
    }

    /// 节点收到的 HEAD 请求数。
    ///
    /// # Panics
    ///
    /// 内部锁中毒时。
    pub fn heads(&self, node: &str) -> usize {
        self.state
            .lock()
            .unwrap()
            .heads
            .get(node)
            .copied()
            .unwrap_or(0)
    }

    /// 节点发出的正文字节数（用于检查续传有没有重复下载）。
    ///
    /// # Panics
    ///
    /// 内部锁中毒时。
    pub fn sent(&self, node: &str) -> u64 {
        self.state
            .lock()
            .unwrap()
            .sent
            .get(node)
            .copied()
            .unwrap_or(0)
    }

    /// 当前仍然打开的连接数（用于检查连接是否被释放）。
    pub fn open_connections(&self) -> usize {
        self.open.load(Ordering::SeqCst)
    }
}

struct Req {
    method: String,
    object: String,
    range: Option<(u64, Option<u64>)>,
}

async fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Req> {
    let mut line = String::new();
    if reader.read_line(&mut line).await.ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let mut range = None;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).await.ok()? == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.trim().eq_ignore_ascii_case("range")
        {
            range = parse_range(v.trim());
        }
    }
    let path = target.split_once('?').map_or(target.as_str(), |(p, _)| p);
    Some(Req {
        method,
        object: path.trim_start_matches('/').to_owned(),
        range,
    })
}

fn parse_range(v: &str) -> Option<(u64, Option<u64>)> {
    let spec = v.strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start = a.parse().ok()?;
    let end = if b.is_empty() {
        None
    } else {
        Some(b.parse().ok()?)
    };
    Some((start, end))
}

async fn serve(sock: TcpStream, node: &str, state: &Mutex<State>) -> std::io::Result<()> {
    let mut reader = BufReader::new(sock);
    while let Some(req) = read_request(&mut reader).await {
        let (object, behavior) = {
            let mut st = state.lock().unwrap();
            *st.hits.entry(node.to_owned()).or_default() += 1;
            let key = (node.to_owned(), req.object.clone());
            let behavior = match st.behaviors.get_mut(&key) {
                Some(rule) if rule.skip > 0 => {
                    rule.skip -= 1;
                    Behavior::Ok
                }
                Some(Rule {
                    behavior,
                    times: Some(n),
                    ..
                }) if *n > 0 => {
                    *n -= 1;
                    behavior.clone()
                }
                Some(Rule {
                    behavior,
                    times: None,
                    ..
                }) => behavior.clone(),
                _ => Behavior::Ok,
            };
            (st.objects.get(&req.object).cloned(), behavior)
        };
        let head = req.method.eq_ignore_ascii_case("HEAD");
        if head {
            *state
                .lock()
                .unwrap()
                .heads
                .entry(node.to_owned())
                .or_default() += 1;
        }
        let sent = |n: usize| {
            *state
                .lock()
                .unwrap()
                .sent
                .entry(node.to_owned())
                .or_default() += n as u64;
        };
        let keep = respond(reader.get_mut(), object, &behavior, req.range, head, &sent).await?;
        if !keep {
            return Ok(());
        }
    }
    Ok(())
}

async fn write_simple(
    sock: &mut TcpStream,
    status: u16,
    ctype: &str,
    body: &[u8],
    head: bool,
) -> std::io::Result<()> {
    let hdr = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    sock.write_all(hdr.as_bytes()).await?;
    if !head {
        sock.write_all(body).await?;
    }
    Ok(())
}

/// 返回连接是否可以继续复用。
#[allow(clippy::too_many_lines)] // 每种行为一个分支，拆开反而不好读
async fn respond(
    sock: &mut TcpStream,
    object: Option<Object>,
    behavior: &Behavior,
    range: Option<(u64, Option<u64>)>,
    head: bool,
    sent: &(dyn Fn(usize) + Sync),
) -> std::io::Result<bool> {
    let Some(obj) = object else {
        write_simple(sock, 404, "text/plain", b"no such object", head).await?;
        return Ok(true);
    };
    match behavior {
        Behavior::Status(code) => {
            write_simple(sock, *code, "text/plain", b"denied", head).await?;
            return Ok(true);
        }
        Behavior::HeadStatus(code) if head => {
            write_simple(sock, *code, "text/html", b"", head).await?;
            return Ok(true);
        }
        Behavior::Hang => {
            // 不响应，直到客户端放弃并关闭连接
            let mut sink = [0u8; 1024];
            loop {
                match tokio::io::AsyncReadExt::read(sock, &mut sink).await {
                    Ok(0) | Err(_) => return Ok(false),
                    Ok(_) => {}
                }
            }
        }
        Behavior::Html => {
            write_simple(
                sock,
                200,
                "text/html; charset=utf-8",
                b"<html>blocked</html>",
                head,
            )
            .await?;
            return Ok(true);
        }
        _ => {}
    }
    let total = obj.data.len() as u64;
    let use_range = range.filter(|_| *behavior != Behavior::IgnoreRange);
    let (status, start, end) = match use_range {
        Some((s, e)) => {
            let e = e
                .unwrap_or(total.saturating_sub(1))
                .min(total.saturating_sub(1));
            if s >= total || s > e {
                let hdr = format!(
                    "HTTP/1.1 416 X\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\n\r\n"
                );
                sock.write_all(hdr.as_bytes()).await?;
                return Ok(true);
            }
            (206, s, e)
        }
        None => (200, 0, total.saturating_sub(1)),
    };
    let len = if total == 0 { 0 } else { end - start + 1 };
    let mut hdr =
        format!("HTTP/1.1 {status} X\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\n");
    if *behavior != Behavior::NoContentType {
        hdr.push_str("Content-Type: video/mp4\r\n");
    }
    if let Some(etag) = &obj.etag {
        let _ = write!(hdr, "ETag: \"{etag}\"\r\n");
    }
    if status == 206 {
        let shown = if *behavior == Behavior::WrongRange {
            start + 1
        } else {
            start
        };
        let _ = write!(hdr, "Content-Range: bytes {shown}-{end}/{total}\r\n");
    }
    hdr.push_str("\r\n");
    sock.write_all(hdr.as_bytes()).await?;
    if head || len == 0 {
        return Ok(true);
    }
    #[allow(clippy::cast_possible_truncation)] // 测试数据都很小
    let body = &obj.data[start as usize..=end as usize];
    match behavior {
        Behavior::DropAfter(n) => {
            let body = &body[..(*n).min(body.len())];
            sock.write_all(body).await?;
            sock.flush().await?;
            sent(body.len());
            return Ok(false);
        }
        Behavior::Corrupt => {
            let mut b = body.to_vec();
            for i in (0..b.len()).step_by(4096) {
                b[i] ^= 0xFF;
            }
            sock.write_all(&b).await?;
            sent(b.len());
        }
        Behavior::Slow(rate) => {
            let step = (*rate / 10).max(1);
            for part in body.chunks(step) {
                sock.write_all(part).await?;
                sock.flush().await?;
                sent(part.len());
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        _ => {
            sock.write_all(body).await?;
            sent(body.len());
        }
    }
    Ok(true)
}
