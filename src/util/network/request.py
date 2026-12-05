from PySide6.QtCore import Signal, QObject, Slot

from ..common._json import loads
from ..common.config import config
from ..common.enum import ProxyMode

from threading import Lock
from enum import Enum
import logging
import ssl
import os

# 不在模块顶层导入 httpx：本模块会被解析、预览等界面模块间接引入，而导入 httpx 需要连带加载
# httpcore 等一系列模块（约 0.1 秒）。改为在真正用到的函数内导入，把这笔开销留给后台预热线程。

logging.getLogger("httpx").setLevel(logging.WARNING)

logger = logging.getLogger(__name__)

# 建立连接（含 TLS 握手）与收发数据的超时必须分开设置。
# httpcore 把 start_tls 也算在 connect 超时里，而 TLS 握手要等服务端返回完整证书链，
# 在虚拟机、弱网或代理链路下 5 秒经常不够，实测会抛 "_ssl.c:1015: The handshake operation timed out"。
# 读写超时则不宜放宽：请求已经发出还迟迟没有响应时，尽快失败重试比干等更划算。
CONNECT_TIMEOUT = 15.0
READ_WRITE_TIMEOUT = 5.0
# 等待空闲连接单独放宽，避免高并发下把排队时间算成请求超时
POOL_TIMEOUT = 30.0

# 封面加载线程池上限就有 16，叠加解析线程后并发请求数远超 10。
# 连接数不够时后来的请求要排队等空闲连接，而排队时间同样计入超时，
# 批量解析边下载时很容易把解析请求本身拖成 PoolTimeout。
MAX_CONNECTIONS = 48
MAX_KEEPALIVE_CONNECTIONS = 24

def get_limits():
    # limits 必须交给 HTTPTransport，不能传给 Client：
    # httpx.Client._init_transport 遇到显式传入的 transport 会直接返回它，limits 参数被完全忽略
    # （原先写在 Client 上的 32 / 16 从未生效，实际用的是 httpx 默认的 100 / 20）
    import httpx

    return httpx.Limits(max_connections = MAX_CONNECTIONS, max_keepalive_connections = MAX_KEEPALIVE_CONNECTIONS)

def get_timeout():
    import httpx

    return httpx.Timeout(READ_WRITE_TIMEOUT, connect = CONNECT_TIMEOUT, pool = POOL_TIMEOUT)

_client = None
_client_lock = Lock()

_ssl_context = None
_ssl_context_lock = Lock()

# client.cookies 由解析、下载、封面等多个线程共用，httpx 的 Cookies 只是 cookiejar 的薄封装，
# 遍历时并没有加锁。登录流程在 GUI 线程写、请求线程在读，撞上就会抛 RuntimeError，
# 因此本模块内所有对 cookies 的读写都必须持有这把锁
_cookies_lock = Lock()

def get_ssl_context():
    # httpx 默认会为每个 Client / HTTPTransport 重新构建 SSLContext，加载完整的 CA 根证书列表耗时约 170ms。
    # 由于全局的证书配置是一致的，此处只构建一次并复用，创建 Client 的开销可降至微秒级。
    global _ssl_context

    if _ssl_context is None:
        with _ssl_context_lock:
            if _ssl_context is None:
                _ssl_context = _create_ssl_context()

    return _ssl_context

def _create_ssl_context():
    # 证书来源的优先级与 httpx 默认行为保持一致：优先使用环境变量指定的证书，否则回退到 certifi 提供的证书列表
    try:
        if cert_file := os.environ.get("SSL_CERT_FILE"):
            context = ssl.create_default_context(cafile = cert_file)

        elif cert_dir := os.environ.get("SSL_CERT_DIR"):
            context = ssl.create_default_context(capath = cert_dir)

        else:
            import certifi

            context = ssl.create_default_context(cafile = certifi.where())

    except Exception:
        logger.exception("构建 SSL 上下文失败，已回退到系统默认证书")

        # 不带 cafile / capath 调用时，create_default_context 内部就会加载系统证书，无需再叠加
        return ssl.create_default_context()

    _load_system_certs(context)

    return context

def _load_system_certs(context: ssl.SSLContext):
    # certifi 只收录公共 CA。杀毒软件的 HTTPS 扫描、代理软件的 MITM、企业与校园的准入网关都会用自签根证书
    # 重签所有站点的证书，而这类根证书只装进系统证书存储。此时浏览器一切正常，只信任 certifi 的本程序却会对
    # 所有请求抛 CERTIFICATE_VERIFY_FAILED（unable to get local issuer certificate）。
    # 因此在 certifi 之上再叠加一份系统根证书，两者并存互补，重复的证书由 OpenSSL 自行忽略。
    # 注意：传入 cafile / capath 时 create_default_context 不会加载系统证书，必须像这样显式调用。
    try:
        context.load_default_certs()

    except Exception:
        # 叠加失败不影响上面已经加载好的证书，保持原有行为继续可用即可，不必让整个上下文构建失败
        logger.warning("加载系统根证书失败，仅使用已加载的证书列表", exc_info = True)

_tunnel_patch_lock = Lock()

def ensure_tunnel_connection_patched():
    """
    修补 httpcore 代理隧道连接建立失败时不释放连接池槽位的问题（Issue #509）

    经 HTTP 代理访问 https 时，httpcore 先向代理发 CONNECT，拿到 200 后再在隧道里做 TLS 握手。
    httpcore 1.0.9 的 TunnelHTTPConnection 在「CONNECT 已成功、TLS 握手失败或超时」时不会关闭底层连接：
    那条连接停在 ACTIVE 状态，is_closed / has_expired / is_idle 全是 False，连接池永远不会回收它。
    每超时一次就永久少一个槽位，攒满上限后所有请求都只能排队排到 PoolTimeout，只有重启程序才能恢复 ——
    批量下载经本地代理跑上几十分钟后整条队列停摆，正是这么来的。直连与 SOCKS 代理在失败时
    都会把连接标记为失效，不受影响。

    修法是在隧道尚未建成就抛异常时主动关掉底层连接，连接池随后按「已关闭」把它清理掉。
    依赖 _connected / _connection 两个私有属性，httpcore 改了内部实现时只记日志、不打补丁，
    test_proxy_tunnel_leak.py 会在那时失败，提醒重新确认上游是否已经修复。
    """
    # 必须先导入包本身，再导入子模块，不能省。httpx 0.28 把 import httpcore 推迟到了
    # HTTPTransport.__init__ 里，启动时检查更新（经 get_env_mounts 走到这里）与全局 client
    # （先建直连 transport）会在两个线程上同时首次导入 httpcore。直接导入子模块时，
    # 导入系统先锁 httpcore._sync.http_proxy 再回头锁父包；另一边 import httpcore 则是
    # 先锁父包、执行 __init__ 时再锁子模块 —— 加锁顺序相反，被死锁检测撞上后一边拿到
    # 「partially initialized module」，另一边因父包导入失败被移出 sys.modules 而抛
    # KeyError('httpcore._sync')。先 import httpcore 会等对方把整个包初始化完，顺序就一致了
    import httpcore  # noqa: F401

    from httpcore._sync.http_proxy import TunnelHTTPConnection

    with _tunnel_patch_lock:
        original = TunnelHTTPConnection.handle_request

        if getattr(original, "_bili23_tunnel_patch", False):
            return

        # 补丁读的两个私有属性都在 __init__ 里赋值，名字会出现在它的 co_names 中
        if not {"_connected", "_connection"} <= set(TunnelHTTPConnection.__init__.__code__.co_names):
            logger.warning("httpcore 的代理隧道连接实现已变化，未应用连接泄漏补丁")
            return

        def handle_request(self, request):
            try:
                return original(self, request)

            except BaseException:
                # 隧道已建成后的失败由内层连接自己处理，与直连的行为一致，这里不插手
                if not self._connected:
                    try:
                        self._connection.close()

                    except Exception:
                        logger.debug("关闭建立失败的代理隧道连接时出错", exc_info = True)

                raise

        handle_request._bili23_tunnel_patch = True
        TunnelHTTPConnection.handle_request = handle_request

def get_mounts(proxies = None):
    import httpx

    if proxies:
        ensure_tunnel_connection_patched()

        proxy_url = proxies.get("http") or proxies.get("https")

        return {
            "http://": httpx.HTTPTransport(proxy = proxy_url, retries = 5, limits = get_limits(), verify = get_ssl_context()),
            "https://": httpx.HTTPTransport(proxy = proxy_url, retries = 5, limits = get_limits(), verify = get_ssl_context())
        }
    else:
        return None

def _get_environment_proxies():
    # 直接复用 httpx 自身的解析实现，保证 NO_PROXY 里的域名、IPv4、IPv6、localhost 等各种写法
    # 与 httpx 默认行为完全一致，不去手抄一份容易出现偏差的解析逻辑
    try:
        from httpx._utils import get_environment_proxies

        return get_environment_proxies()

    except ImportError:
        logger.warning("当前 httpx 版本未提供 get_environment_proxies，已跳过系统代理设置")

        return {}

def get_env_mounts():
    # httpx 只在未显式传入 transport 时才会读取环境变量（Windows / macOS 上还包括系统代理设置）中的代理，
    # 见 httpx._client 中的 allow_env_proxies = trust_env and transport is None。
    # 本项目为了设置 retries 并复用全局 SSLContext，一律显式传入 transport，系统代理因此被静默绕过：
    # 用户明明开着代理，程序却直连 bilibili，部分网络环境下会被服务端重置连接（Error 10054），
    # 表现为二维码登录等请求直接失败。这里把系统代理手动还原成 mounts，补回 httpx 的默认行为。
    import httpx

    mounts = {}

    for pattern, proxy_url in _get_environment_proxies().items():
        if proxy_url is None:
            # NO_PROXY 命中的地址，None 表示改用 Client 的默认 transport，即直连
            mounts[pattern] = None
        else:
            ensure_tunnel_connection_patched()

            try:
                # httpx 对 http(s) 代理不使用 retries，此处与 get_mounts 一样只依赖代理本身的连接行为
                mounts[pattern] = httpx.HTTPTransport(proxy = proxy_url, limits = get_limits(), verify = get_ssl_context())

            except Exception as e:
                # httpx 不认识的代理协议（如 socks4）会抛 ValueError，socks5 缺少 socksio 依赖时会抛 ImportError。
                # 这里只跳过这一条挂载，不要让整个 Client 创建失败，该地址的行为退化为直连
                logger.warning("系统代理挂载 %s 创建失败，已忽略：%s", pattern, e)

    return mounts or None

def get_proxy_mounts():
    # 按用户选择的代理模式生成 httpx Client 使用的 mounts，解析与下载共用同一套判定：
    # 不启用代理 → None（直连）；使用系统代理 → 从环境变量还原；手动设置 → 使用程序内配置的代理服务器
    from .proxy import Proxy

    match config.get(config.proxy_mode):
        case ProxyMode.MANUAL:
            return get_mounts(Proxy().get_proxies())

        case ProxyMode.SYSTEM:
            return get_env_mounts()

        case _:
            return None

def _resolve_client_proxy(mounts):
    """
    找出访问 B 站（https）时实际经过的代理，返回 (代理模式, 不含账号密码的代理地址)，直连时返回 None。

    以 mounts 为准而不是只看 proxy_mode：选了「使用系统代理」但系统里根本没开代理，
    或者那条挂载因协议不支持被跳过（见 get_env_mounts），请求其实都是直连的。
    """
    import httpx

    if not mounts:
        return None

    match config.get(config.proxy_mode):
        case ProxyMode.MANUAL:
            from .proxy import Proxy

            proxy_url = (Proxy().get_proxies() or {}).get("https")

        case ProxyMode.SYSTEM:
            proxies = _get_environment_proxies()

            proxy_url = next((proxies[pattern] for pattern in ("https://", "all://") if mounts.get(pattern) is not None), None)

        case _:
            proxy_url = None

    if not proxy_url:
        return None

    try:
        url = httpx.URL(proxy_url)

        address = f"{url.host}:{url.port}" if url.port else url.host

    except Exception:
        # 地址格式不合法时 transport 本身就建不起来，走不到这里；保险起见只是不展示地址
        address = ""

    return config.get(config.proxy_mode), address

def get_client_proxy():
    """全局 client 访问 B 站时经过的代理，见 _resolve_client_proxy。client 尚未创建时为 None"""
    return _client_proxy

# 代理模式需要重启才生效（config.proxy_mode 带 restart = True），设置里的当前值未必是 client 正在用的。
# 网络出错时要告诉用户「是哪个代理连不上」，只能以建 client 那一刻记下的为准
_client_proxy = None

def _create_client():
    global _client_proxy

    import httpx

    transport = httpx.HTTPTransport(retries = 3, limits = get_limits(), verify = get_ssl_context())

    mounts = get_proxy_mounts()

    _client_proxy = _resolve_client_proxy(mounts)

    match config.get(config.proxy_mode):
        case ProxyMode.MANUAL:
            logger.info("已启用手动代理，类型：%s，服务器：%s:%s", config.get(config.proxy_type), config.get(config.proxy_server), config.get(config.proxy_port))

        case ProxyMode.SYSTEM:
            # 系统代理地址可能带有账号密码，不写进日志
            logger.info("已启用系统代理，挂载数量：%s", len(mounts) if mounts else 0)

    return httpx.Client(
        timeout = get_timeout(),
        mounts = mounts,
        transport = transport,
        follow_redirects = True,
        verify = get_ssl_context()
    )


def _apply_cookies(client_obj, cookies: dict):
    with _cookies_lock:
        for key, value in cookies.items():
            client_obj.cookies.set(
                name = key,
                value = value,
                domain = ".bilibili.com",
                path = "/"
            )


def set_client_cookies(cookies: dict):
    # 供登录流程写入 Cookie，写入必须走这里，不要直接操作 client.cookies
    _apply_cookies(_ensure_client(), cookies)


def delete_client_cookies(keys, domain: str = ".bilibili.com", path: str = "/"):
    client_obj = _ensure_client()

    with _cookies_lock:
        for key in keys:
            try:
                client_obj.cookies.delete(key, domain = domain, path = path)

            except KeyError:
                pass


def snapshot_client_cookies() -> dict:
    # 遍历 cookiejar 取快照。httpx 的 Cookies 不是线程安全的，读取时同样要持锁，
    # 否则与登录流程的写入撞上会抛 RuntimeError
    with _cookies_lock:
        return dict(_ensure_client().cookies)


def _load_persisted_cookies():
    return get_cookies()


def _ensure_client():
    global _client

    if _client is None:
        with _client_lock:
            if _client is None:
                _client = _create_client()
                _apply_cookies(_client, _load_persisted_cookies())

    return _client


def get_client():
    return _ensure_client()


class _LazyClientProxy:
    def __getattr__(self, name):
        return getattr(get_client(), name)

    def __repr__(self):
        return repr(get_client())


client = _LazyClientProxy()

class RequestType(Enum):
    GET = 0
    POST = 1
    HEAD = 2

class ResponseType(Enum):
    TEXT = 0
    JSON = 1
    BYTES = 2
    HEADERS = 3
    REDIRECT_URL = 4
    RESPONSE = 5         # 返回完整的 Response 对象，供需要访问更多信息的情况使用

class SyncNetWorkRequest:
    def __init__(self, url: str, request_type: RequestType = RequestType.GET, params: dict = None, response_type: ResponseType = ResponseType.JSON, raise_for_status: bool = True, json_data: dict = None, data: dict = None, content_type: str = None, extra_headers: dict = None):
        self.url = url
        self.params = params
        self.request_type = request_type
        self.response_type = response_type
        self.raise_for_status = raise_for_status
        self.json_data = json_data
        self.data = data
        self.content_type = content_type     # 供 POST 请求使用，自动设置 Content-Type 头部
        self.extra_headers = extra_headers

        self.proxies = None

    def run(self):
        import httpx

        headers = self.get_headers()

        if self.proxies:
            # 临时 client 没有全局 client 的 cookiejar，需要带一份快照过去
            with httpx.Client(timeout = get_timeout(), mounts = get_mounts(self.proxies), follow_redirects = True, verify = get_ssl_context()) as temp_client:
                response = temp_client.request(
                    method = self.request_type.name,
                    url = self.url,
                    params = self.params,
                    json = self.json_data,
                    headers = headers,
                    cookies = snapshot_client_cookies(),
                    data = self.data
                )
        else:
            # 不再传 cookies = client.cookies：httpx 会把请求的 cookies 与 client 自身的
            # cookiejar 合并，传自己等于让每次请求都在子线程里多遍历一遍 cookiejar，
            # 与登录写入或响应回写的 Set-Cookie 撞上就会抛 RuntimeError。
            # 省略该参数时 client 本就会带上自己的 Cookie，行为不变
            response = client.request(
                method = self.request_type.name,
                url = self.url,
                params = self.params,
                json = self.json_data,
                headers = headers,
                data = self.data
            )

        if self.raise_for_status:
            response.raise_for_status()

        match self.response_type:
            case ResponseType.TEXT:
                return response.text

            case ResponseType.JSON:
                return loads(response.text)

            case ResponseType.BYTES:
                return response.content

            case ResponseType.HEADERS:
                return response.headers

            case ResponseType.REDIRECT_URL:
                return str(response.url)
            
            case ResponseType.RESPONSE:
                return response
    
    def get_headers(self):
        # 全部逐请求构造，不再改写全局 client 的 headers。
        # 该 client 被下载解析线程与 16 个封面线程共用，原先每次请求都要往上面
        # update / pop 一次 Content-Type，多线程并发时会互相串扰：A 刚设上的
        # Content-Type 可能被 B 删掉，httpx.Headers 本身也不是线程安全的。
        # httpx 会把 client.headers 与本次请求的 headers 合并（后者优先），
        # 所以这里只需要给出需要覆盖的部分。
        headers = {
            "Referer": "https://www.bilibili.com/",
            "User-Agent": config.get(config.user_agent)
        }

        if self.content_type:
            headers["Content-Type"] = self.content_type

        if self.extra_headers:
            headers.update(self.extra_headers)

        return headers

class NetworkRequestWorker(SyncNetWorkRequest, QObject):
    success = Signal(object)
    error = Signal(str)
    finished = Signal()

    def __init__(self, url: str, request_type: RequestType = RequestType.GET, params: dict = None, response_type: ResponseType = ResponseType.JSON, raise_for_status: bool = True, json_data: dict = None, data: dict = None, content_type: str = None, extra_headers: dict = None):
        SyncNetWorkRequest.__init__(self, url, request_type, params, response_type, raise_for_status, json_data, data, content_type, extra_headers)
        QObject.__init__(self)

    @Slot()
    def run(self):
        try:
            resp = super().run()

            self.success.emit(resp)

        except Exception as e:
            self.error.emit(str(e))

        finally:
            self.proxies = None

            self.finished.emit()

    def set_proxies(self, proxies: dict):
        self.proxies = proxies

def get_cookies():
    cookies = {
        "_uuid": config.get(config.uuid),
        "b_lsid": config.get(config.b_lsid),
        "b_nut": str(config.get(config.b_nut)),
        "bili_ticket": config.get(config.bili_ticket),
        "bili_ticket_expires": str(config.get(config.bili_ticket_expires)),
        "buvid_fp": config.get(config.buvid_fp),
        "buvid3": config.get(config.buvid3),
        "buvid4": config.get(config.buvid4),
        "CURRENT_FNVAL": "4048",
        "CURRENT_QUALITY": "0"
    }

    if config.get(config.is_login):
        cookies["bili_jct"] = config.get(config.bili_jct)
        cookies["DedeUserID"] = config.get(config.DedeUserID)
        cookies["DedeUserID__ckMd5"] = config.get(config.DedeUserID__ckMd5)
        cookies["SESSDATA"] = config.get(config.SESSDATA)

    return cookies

def update_cookies():
    cookies = get_cookies()
    client_obj = _ensure_client()

    _apply_cookies(client_obj, cookies)
