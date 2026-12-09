import re


# 单独命名：剪贴板自动识别的裸 ID 只认 BV 号（固定 12 位，误判概率低），
# 按名字引用，免得靠它在 bare_id_patterns 里的位置去取
bv_id_pattern = re.compile(r"(?<![a-zA-Z0-9])[Bb][Vv][a-zA-Z0-9]{10}(?![a-zA-Z0-9])")

bare_id_patterns = [
    ("video", bv_id_pattern),
    ("video", re.compile(r"(?<![a-zA-Z0-9\u4e00-\u9fff])[Aa][Vv][0-9]+(?![a-zA-Z0-9\u4e00-\u9fff])")),
    ("bangumi", re.compile(r"(?<![a-zA-Z0-9\u4e00-\u9fff])(?:ep[0-9]+|ss[0-9]+|md[0-9]+)(?![a-zA-Z0-9\u4e00-\u9fff])")),
    ("audio", re.compile(r"(?<![a-zA-Z0-9\u4e00-\u9fff])(?:am[0-9]+|au[0-9]+)(?![a-zA-Z0-9\u4e00-\u9fff])")),
]

# 完整分发表 = URL 规则 + 裸 ID 规则。裸规则排在后面，保证 watch_later
# 链接不会被 BV 规则抢走；所有遍历 url_patterns 的调用方行为不变。
url_patterns = [
    ("video", re.compile(r"bilibili\.com/video/([a-zA-Z0-9]+)")),
    ("bangumi", re.compile(r"bilibili\.com/bangumi/(play|media)/(ss\d+|ep\d+|md\d+)")),
    ("cheese", re.compile(r"bilibili\.com/cheese/play/(ss\d+|ep\d+)")),
    ("lesson", re.compile(r"mall\.bilibili\.com/lesson/play")),
    #("live", re.compile(r"live\.bilibili\.com/(\d+)")),
    ("list", re.compile(r"space\.bilibili\.com/(\d+)/lists")),
    ("favlist", re.compile(r"space\.bilibili\.com/(\d+)/favlist")),
    ("favlist", re.compile(r"www.bilibili\.com/list/ml(\d+)")),
    ("space", re.compile(r"space\.bilibili\.com/(\d+)")),
    ("space", re.compile(r"www\.bilibili\.com/medialist/play/(\d+)")),
    ("list", re.compile(r"bilibili\.com/list/(\d+)")),
    ("popular", re.compile(r"bilibili\.com/v/popular")),
    ("watch_later", re.compile(r"bili23://watch_later")),
    ("watch_later", re.compile(r"bilibili\.com/list/watchlater")),
    ("history", re.compile(r"bili23://history")),
    ("festival", re.compile(r"bilibili\.com/festival")),
    ("b23", re.compile(r"(b23\.tv|bili2233\.cn)")),
    *bare_id_patterns
]
