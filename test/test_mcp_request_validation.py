"""
util/mcp/protocol.py 与 util/mcp/server.py —— 畸形请求必须拿到 JSON-RPC 错误体。

params 与 _meta 的类型完全由客户端决定：JSON-RPC 允许 params 是数组，协议也没
给 _meta 规定类型。而版本探测（get_request_version / is_modern_request）在
Dispatcher 的错误处理之外执行，请求头校验更是连 Dispatcher 都还没进，
两处都直接对 params 调 .get —— 一条 params 写成数组的请求会让 AttributeError
一路穿过 do_POST，连接被直接断开。

客户端此时收到的不是 -32602，而是"对端关闭了连接"：它无法区分"我写错了参数"
和"服务器挂了"，也就无从自我修正。这与 protocol.py 里"业务错误要交回给模型"
的设计相反，后者至少还能带上原因。

这里钉住四件事：版本探测与请求头校验对任意 params / _meta 都不抛异常；
params 或 _meta 不是对象时由 Dispatcher 明确拒绝；空数组按"没带参数"放行；
工具的 arguments 只有缺省才当成空对象。
"""

from util.mcp.protocol import (
    Dispatcher, get_request_version, is_modern_request,
    INVALID_PARAMS, MODERN_VERSION, PROTOCOL_VERSION_KEY,
)
from util.mcp.server import MCPRequestHandler

from email.message import Message
from types import SimpleNamespace

import pytest


# 覆盖面只到协议层：工具的 schema 与执行不在本次范围内
class FakeTools:
    def __init__(self):
        self.calls = []

    def list_schemas(self):
        return []

    def has(self, name):
        return name == "known"

    def call(self, name, arguments):
        self.calls.append(arguments)

        return {"content": [], "isError": False, "arguments": arguments}


def dispatch(**fields):
    message = {"jsonrpc": "2.0", "method": "tools/list"}
    message.update(fields)

    return Dispatcher(FakeTools()).handle(message)


def call_tool(**fields):
    """走 tools/call 的完整分发，用于观察工具实际收到的 arguments"""

    tools = FakeTools()

    message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "known"}}
    message.update(fields)

    return Dispatcher(tools).handle(message), tools


def fake_handler(**headers):
    message = Message()

    for key, value in headers.items():
        message[key.replace("_", "-")] = value

    # _check_headers 只读 self.headers，其余属性都用不上
    return SimpleNamespace(headers = message)


# 空数组不在其中：它等价于"没带参数"，见 TestEmptyArrayParams
NON_OBJECT_PARAMS = [
    pytest.param([1], id = "array"),
    pytest.param(["nested"], id = "array-of-strings"),
    pytest.param("keyword", id = "string"),
    pytest.param(7, id = "integer"),
    pytest.param(True, id = "boolean"),
]


class TestParamsMustBeAnObject:
    @pytest.mark.parametrize("params", NON_OBJECT_PARAMS)
    def test_rejected_with_invalid_params(self, params):
        status, response = dispatch(id = 1, params = params)

        # 200 而不是 400：消息是成形的 JSON-RPC 请求，只是参数不合法。
        # 与 _call_tool 的 INVALID_PARAMS 保持同一状态码，客户端不必按
        # "是不是传输层失败"分两套逻辑
        assert status == 200
        assert response["id"] == 1
        assert response["error"]["code"] == INVALID_PARAMS
        assert "params must be an object" in response["error"]["message"]

    @pytest.mark.parametrize("params", NON_OBJECT_PARAMS)
    def test_notification_gets_no_error_body(self, params):
        # 规范要求对通知不响应，因此回 202 且不带响应体，与正常通知路径一致
        status, response = dispatch(params = params)

        assert status == 202
        assert response is None

    @pytest.mark.parametrize("params", [None, {}, {"_meta": {}}])
    def test_valid_shapes_still_work(self, params):
        status, response = dispatch(id = 2, params = params)

        assert status == 200
        assert response["result"]["tools"] == []

    def test_missing_params_still_works(self):
        status, response = dispatch(id = 3)

        assert status == 200
        assert response["result"]["tools"] == []


class TestEmptyArrayParams:
    """
    "params": [] 与省略字段同义

    不少通用 JSON-RPC 库在没有参数时默认发空数组。严格拒绝会让这类客户端在
    握手后的第一条通知（notifications/initialized）上就失败，而它并没有写错
    任何东西 —— MCP 的方法本来就不收位置参数，空数组等于没传
    """

    @pytest.mark.parametrize("method", ["ping", "tools/list", "initialize"])
    def test_empty_array_is_treated_as_absent(self, method):
        status, response = dispatch(id = 4, method = method, params = [])

        assert status == 200
        assert "result" in response

    def test_empty_array_notification_is_accepted(self):
        status, response = dispatch(method = "notifications/initialized", params = [])

        assert status == 202
        assert response is None

    def test_empty_array_does_not_break_version_probe(self):
        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": []}

        assert get_request_version(message) == ""
        assert is_modern_request(message) is False


class TestMetaMustBeAnObject:
    """
    _meta 非对象时不能静默按 legacy 处理

    静默降级的后果是 tools/list 不带 resultType / ttlMs / cacheScope，modern
    客户端会整个拒收这份结果，却完全看不出问题出在 _meta 的类型上
    """

    @pytest.mark.parametrize("meta", NON_OBJECT_PARAMS)
    def test_rejected_with_invalid_params(self, meta):
        status, response = dispatch(id = 5, params = {"_meta": meta})

        assert status == 200
        assert response["error"]["code"] == INVALID_PARAMS
        assert "params._meta must be an object" in response["error"]["message"]

    def test_notification_gets_no_error_body(self):
        status, response = dispatch(method = "notifications/initialized", params = {"_meta": ["2026-07-28"]})

        assert status == 202
        assert response is None

    def test_valid_meta_still_works(self):
        status, response = dispatch(id = 6, params = {"_meta": {PROTOCOL_VERSION_KEY: MODERN_VERSION}})

        assert status == 200
        assert response["result"]["resultType"] == "complete"


class TestToolArgumentsMustBeAnObject:
    """
    空的假值不能当成"没有参数"

    arguments 写成 []、""、0、false 时，旧代码把它们当空对象，工具按无参执行，
    模型看到的是"缺少必填参数"，于是去补参数 —— 真正的原因（类型写错）被藏住
    """

    @pytest.mark.parametrize("arguments", [[], "", 0, False])
    def test_falsey_non_object_is_rejected(self, arguments):
        (status, response), tools = call_tool(params = {"name": "known", "arguments": arguments})

        assert status == 200
        assert response["error"]["code"] == INVALID_PARAMS
        assert response["error"]["message"] == "Tool arguments must be an object"
        # 拒绝的同时不能真的去执行工具
        assert tools.calls == []

    @pytest.mark.parametrize("arguments", [None, {}])
    def test_missing_arguments_means_no_arguments(self, arguments):
        (status, response), tools = call_tool(params = {"name": "known", "arguments": arguments})

        assert status == 200
        assert response["result"]["isError"] is False
        assert tools.calls == [{}]

    def test_absent_key_means_no_arguments(self):
        (status, response), tools = call_tool()

        assert status == 200
        assert tools.calls == [{}]


class TestVersionProbeNeverRaises:
    """版本探测跑在 Dispatcher 的 try 之外，抛异常等于连接直接断掉"""

    @pytest.mark.parametrize("params", NON_OBJECT_PARAMS + [[]])
    def test_params_of_any_type(self, params):
        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": params}

        assert get_request_version(message) == ""
        assert is_modern_request(message) is False

    @pytest.mark.parametrize("meta", NON_OBJECT_PARAMS)
    def test_meta_of_any_type(self, meta):
        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": meta}}

        assert get_request_version(message) == ""
        assert is_modern_request(message) is False

    def test_modern_version_is_still_detected(self):
        message = {
            "jsonrpc": "2.0", "id": 1, "method": "tools/list",
            "params": {"_meta": {PROTOCOL_VERSION_KEY: MODERN_VERSION}},
        }

        assert get_request_version(message) == MODERN_VERSION
        assert is_modern_request(message) is True

    def test_legacy_initialize_version_is_still_detected(self):
        message = {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}

        assert get_request_version(message) == "2025-06-18"
        assert is_modern_request(message) is False


class TestHeaderCheckNeverRaises:
    """请求头校验发生在 Dispatcher 之前，这里抛异常则连错误体都发不出去"""

    @pytest.mark.parametrize("params", NON_OBJECT_PARAMS + [[]])
    def test_illegal_params_pass_through_to_dispatcher(self, params):
        handler = fake_handler()

        # 返回 None 表示头与体没有矛盾，交回 Dispatcher 拒绝非法 params
        assert MCPRequestHandler._check_headers(handler, {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": params}) is None

    @pytest.mark.parametrize("meta", NON_OBJECT_PARAMS)
    def test_illegal_meta_passes_through(self, meta):
        handler = fake_handler()

        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": meta}}

        assert MCPRequestHandler._check_headers(handler, message) is None

    @pytest.mark.parametrize("params", NON_OBJECT_PARAMS + [[]])
    def test_mcp_name_header_does_not_mask_params_error(self, params):
        """
        params 不是对象时不该先报 Mcp-Name 错位

        头校验在 Dispatcher 之前执行：若照常拿 {} 去比对，客户端拿到的是
        "Mcp-Name header does not match body value ''"，看不到"params 必须是对象"
        这个真正的原因
        """

        handler = fake_handler(Mcp_Name = "parse_url")

        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params}

        assert MCPRequestHandler._check_headers(handler, message) is None

    def test_mcp_name_mismatch_is_still_reported(self):
        handler = fake_handler(Mcp_Name = "parse_url")

        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "download"}}

        error = MCPRequestHandler._check_headers(handler, message)

        assert error is not None
        assert "Mcp-Name" in error["error"]["message"]

    def test_mcp_name_match_is_accepted(self):
        handler = fake_handler(Mcp_Name = "parse_url")

        message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "parse_url"}}

        assert MCPRequestHandler._check_headers(handler, message) is None

    def test_modern_header_mismatch_is_still_reported(self):
        handler = fake_handler(MCP_Protocol_Version = "2025-06-18")

        message = {
            "jsonrpc": "2.0", "id": 1, "method": "tools/list",
            "params": {"_meta": {PROTOCOL_VERSION_KEY: MODERN_VERSION}},
        }

        error = MCPRequestHandler._check_headers(handler, message)

        assert error is not None
        assert "MCP-Protocol-Version" in error["error"]["message"]

    def test_matching_modern_headers_are_accepted(self):
        handler = fake_handler(MCP_Protocol_Version = MODERN_VERSION, Mcp_Method = "tools/list")

        message = {
            "jsonrpc": "2.0", "id": 1, "method": "tools/list",
            "params": {"_meta": {PROTOCOL_VERSION_KEY: MODERN_VERSION}},
        }

        assert MCPRequestHandler._check_headers(handler, message) is None