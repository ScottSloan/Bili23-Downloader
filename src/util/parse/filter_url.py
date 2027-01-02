from urllib.parse import urlparse, urlunparse, parse_qs, urlencode

from ..common.data import url_patterns

# B 站部分列表接口除关键词外还支持筛选与排序，但参数名与取值并不统一。
# 键为 url_patterns 中的解析类型标识，值为该类型允许随链接传递的筛选参数白名单
# （参数名 -> 是否按布尔值传递）。
#
# 筛选与关键词一样随链接传递，不另行维护状态：翻页、自动解析分页、解析历史都直接
# 复用链接。白名单同时起到校验作用 —— 链接里混进来的无关参数不会被发给接口。
# 白名单之外的类型不支持筛选，原样忽略链接里的这些参数。
FILTER_PARAMS = {
    "space": {
        "tid": False,
        "order": False,
    },
    "favlist": {
        "tid": False,
        "order": False,
        "type": False,
    },
    "history": {
        "business": False,
        "add_time_start": False,
        "add_time_end": False,
        "arc_min_duration": False,
        "arc_max_duration": False,
    },
    "watch_later": {
        "viewed": True,
        "asc": True,
    },
}

# 各类型链接里可以出现的筛选参数，供界面判断当前链接是否处于筛选状态
def _parser_type(url: str):
    for parser_type, pattern in url_patterns:
        if pattern.search(url):
            return parser_type

    return ""

def get_filter_params(parser_type: str) -> dict:
    return FILTER_PARAMS.get(parser_type, {})

def get_type_filter_params(url: str) -> dict:
    return get_filter_params(_parser_type(url))

def support_filter(url: str):
    return bool(get_filter_params(_parser_type(url)))

def extract_filter(url: str) -> dict:
    # 从链接中提取该类型白名单内的筛选参数，链接中没有的取默认值
    params = get_type_filter_params(url)

    if not params:
        return {}

    query = parse_qs(urlparse(url).query)

    result = {}

    for name, is_bool in params.items():
        value = query.get(name, [""])[0].strip()

        if name in query and value != "":
            if is_bool:
                result[name] = value.lower() in ("1", "true")

            else:
                result[name] = value

    return result

def set_filter_param(url: str, name: str, value):
    # 把一个筛选参数写回链接；值为空、False 或 None 时移除该参数，恢复为接口默认值。
    # 与关键词互不干扰：其余查询参数（包括关键词）原样保留。
    params = get_type_filter_params(url)

    if name not in params:
        return url

    parsed = urlparse(url)
    query = parse_qs(parsed.query)

    if value is None or value == "" or value is False:
        query.pop(name, None)

    elif value is True:
        query[name] = ["true"]

    else:
        query[name] = [str(value).strip()]

    return urlunparse(parsed._replace(query = urlencode(query, doseq = True)))
