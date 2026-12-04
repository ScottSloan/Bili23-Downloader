"""
util/common/data/url_pattern.py —— 链接到解析类型的分发表。

这张表是**顺序敏感**的：space.bilibili.com/{mid}/lists 与 /favlist 都能被
兜底的 space 规则匹配上，只有排在它之前才会被正确识别。调整表内顺序
（哪怕只是"整理一下"）就会把个人空间以外的类型全部吞掉，而这类回归
在界面上表现为"解析出来的是 UP 主主页而不是收藏夹"，不易第一时间归因。
"""

from util.common.data import url_patterns

import pytest


def match_parser_type(url: str):
    """复刻 search_url.get_keyword_param 与各 parser 的分发逻辑：取首个命中的规则"""
    for parser_type, pattern in url_patterns:
        if pattern.search(url):
            return parser_type

    return None


@pytest.mark.parametrize(
    "url, expected",
    [
        # ---- 规则 1：video ----
        ("https://www.bilibili.com/video/BV1xx411c7mD", "video"),
        ("www.bilibili.com/video/BV1xx411c7mD?p=3", "video"),
        ("bilibili.com/video/BV1xx411c7mD", "video"),

        # ---- 规则 2：bangumi（play/media 与 ss/ep/md 的组合） ----
        ("https://www.bilibili.com/bangumi/play/ep123", "bangumi"),
        ("https://www.bilibili.com/bangumi/play/ss123", "bangumi"),
        ("https://www.bilibili.com/bangumi/media/md123", "bangumi"),
        ("https://www.bilibili.com/bangumi/media/ss123", "bangumi"),
        # 无 scheme 无 www：剪贴板里常见的形态，search 子串匹配应跳过前缀直接命中
        ("bilibili.com/bangumi/play/ep123", "bangumi"),

        # ---- 规则 3：cheese ----
        ("https://www.bilibili.com/cheese/play/ss123", "cheese"),
        ("https://www.bilibili.com/cheese/play/ep123", "cheese"),
        ("bilibili.com/cheese/play/ss123", "cheese"),

        # ---- 规则 4：lesson ----
        ("https://mall.bilibili.com/lesson/play?id=1", "lesson"),
        ("https://mall.bilibili.com/lesson/play", "lesson"),
        ("mall.bilibili.com/lesson/play", "lesson"),

        # ---- 规则 5/6/8：space 下的 lists / favlist / space 兜底 ----
        # 顺序敏感：以下三条都能被兜底的 space 规则匹配，靠表内顺序区分
        ("https://space.bilibili.com/123/lists", "list"),
        ("space.bilibili.com/123/lists/456?type=season", "list"),
        ("https://space.bilibili.com/123/favlist", "favlist"),
        ("space.bilibili.com/123/favlist?fid=789", "favlist"),
        ("https://space.bilibili.com/123", "space"),

        # ---- 规则 7：收藏夹 /list/ml{id} ----
        ("https://www.bilibili.com/list/ml456", "favlist"),

        # ---- 规则 9：medialist 播放页，映射到 space ----
        ("https://www.bilibili.com/medialist/play/123456", "space"),
        ("www.bilibili.com/medialist/play/123456", "space"),

        # ---- 规则 10：合集 /list/{id}（顺序敏感：ml 是收藏夹、纯数字才是合集）----
        ("https://www.bilibili.com/list/456", "list"),
        ("bilibili.com/list/456", "list"),

        # 合集/系列播放页链接：路径里的 oid、bvid 不得把解析类型抢走
        ("https://www.bilibili.com/list/456?oid=789&bvid=BV1xx411c7mD", "list"),
        ("https://www.bilibili.com/list/456?sid=789", "list"),
        ("https://www.bilibili.com/list/456?sid=789&oid=123&bvid=BV1xx411c7mD", "list"),

        # ---- 规则 11：popular ----
        # 可以解析https://www.bilibili.com/v/popular/weekly?num=401此类有参数的，裸链接无法识别
        ("https://www.bilibili.com/v/popular/weekly", "popular"),
        # 目前无法解析，该链接会再网页中自动变为https://www.bilibili.com/v/popular/all，同样无法解析
        ("https://www.bilibili.com/v/popular", "popular"),
        ("bilibili.com/v/popular", "popular"),

        # ---- 规则 13：网页版稍后再看 ----
        # /list/watchlater 必须排在裸 BV 规则之前，否则 ?bvid=BV... 会把整条链接判成单个视频
        ("https://www.bilibili.com/list/watchlater?bvid=BV1xx411c7mD", "watch_later"),
        ("https://www.bilibili.com/list/watchlater/", "watch_later"),
        ("https://www.bilibili.com/list/watchlater?oid=xxx", "watch_later"),
        ("https://www.bilibili.com/list/watchlater?oid=xxx&bvid=BV1xx411c7mD&spm_id_from=xxx", "watch_later"),
        ("bilibili.com/list/watchlater?bvid=BV1xx411c7mD", "watch_later"),

        # ---- 规则 12/14：程序内部伪协议 ----
        ("bili23://watch_later", "watch_later"),
        ("bili23://history", "history"),

        # ---- 规则 15：festival ----
        ("https://www.bilibili.com/festival/abc", "festival"),
        ("https://www.bilibili.com/festival", "festival"),
        ("bilibili.com/festival/abc", "festival"),

        # ---- 规则 16：b23 短链（含无 scheme 形态） ----
        ("https://b23.tv/abcdef", "b23"),
        ("https://bili2233.cn/abcdef", "b23"),
        ("b23.tv/AbCdEf", "b23"),
        ("bili2233.cn/AbCdEf", "b23"),

        # ---- 裸 BV：真实的 BV 号 12 位
        ("BV1xx411c7mD", "video"),

        # ---- 裸弱特征短标识：独立存在（前后是行首行尾）时识别 ----
        ("av1230", "video"),
        ("ep456", "bangumi"),
        ("ss456", "bangumi"),
        ("md123", "bangumi"),
        ("au789", "audio"),
        ("am789", "audio"),

        # 裸弱特征 + 空格 + 其他内容：短标识本身是独立的，应识别。
        # 这是有意的边界 —— 短标识周围的空白就是「独立」的判据
        ("ss123 是第几集", "bangumi"),
        ("au789 号用户", "audio"),

        # 半角标点包围 = 独立：file.md5.txt 里的 md5 前后是点号，不在排除集
        # [a-zA-Z0-9\u4e00-\u9fff] 里，按设计应识别
        ("file.md5.txt", "bangumi"),
    ],
)
def test_dispatch(url, expected):
    assert match_parser_type(url) == expected


def test_query_string_does_not_affect_dispatch():
    # 搜索关键词随链接传递，附加查询参数不得改变解析类型
    assert match_parser_type("https://space.bilibili.com/123?keyword=x") == "space"
    assert match_parser_type("https://space.bilibili.com/123/favlist?keyword=x") == "favlist"


# ---- BV/av 中文紧贴也识别（强特征）----

@pytest.mark.parametrize("text, expected", [
    ("看看BV1xx411c7mD吧", "video"),
    ("BV1xx411c7mD这是标题", "video"),
    ("BV1xx411c7mD 这是标题", "video")
])
def test_bv_adjacent_to_chinese(text, expected):
    # BV 号固定 12 位、日常中文里不会出现，中文紧贴的也应该识别。
    assert match_parser_type(text) == expected


# ---- BV 后向断言：更长字母数字串里不硬截 ----

def test_bv_followed_by_letter_not_matched():
    # 真实 BV 号恒为 12 位。BV1Yb1pzDE5gextra 是 17 位，不应被截前 12 位识别
    assert match_parser_type("BV1xx411c7mDextra") is None


# ---- 弱特征短标识内嵌在中文/英文里不识别 ----

@pytest.mark.parametrize("text", [
    "用md5",
    "md5校验",
    "这个文件用md5做哈希",
    "am789月",
    "看am789",
    "音乐am789不错",
    "评分ep123很高",
    "看看ep123",
    "ep123好",
    "看看av1230吧",
    "看这个av1230",
    "av1230看",
    "看看ss456吧",
    "看这个ss456",
    "ss456看",
    "看看au789吧",
    "看这个au789",
    "au789看"
])
def test_weak_id_inside_text_not_matched(text):
    # av/md/ss/ep/am/au 前后是中文时不识别，避免日常中文里误触发
    assert match_parser_type(text) is None


# ---- 英文单词里的子串不命中 ----

@pytest.mark.parametrize("text", [
    "",
    "今天天气不错",
    # av 子串
    "have a nice day",
    "save file",
    "java code",
    "avatar image",
    "travel plan",
    "average score",
    "bravo123",
    # bv 子串
    "obvious",
    "subversion",
    # ep/ss 子串
    "step1 finish",
    "keep2 going",
    "class1 setup",
    "pass2 done",
    "success3",
    # md 子串（前后是英文字母数字，不是半角点号）
    "cmd5",
    # am/au 子串
    "team123",
    "exam2",
    "program1",
    "bureau123",
    "plateau1",
])
def test_english_words_not_matched(text):
    assert match_parser_type(text) is None

def test_bare_id_patterns_have_no_capture_group():
    from util.common.data.url_pattern import bare_id_patterns

    assert len(bare_id_patterns) == 4, (
        f"裸规则数量变化（当前 {len(bare_id_patterns)} 条），需确认新规则是否也用 group(0)："
        f"{[p.pattern for _, p in bare_id_patterns]}"
    )

    for parser_type, pattern in bare_id_patterns:
        assert pattern.groups == 0, (
            f"裸规则 {parser_type} ({pattern.pattern}) 含捕获组，下游统一用 group(0)，"
            "若确需 group(1) 请同步排查所有调用方"
        )

def test_ml_without_www_not_matched():
    """
    /list/ml{id} 规则显式要求 www. 前缀，无 www 的形态不命中任何规则。

    这是规则本身的约束（bilibili.com/list/ml456 在 B 站不会出现在地址栏），
    不是本次改动引入的。如需支持无 www 形态，应单独改规则 7 的正则。
    """
    assert match_parser_type("bilibili.com/list/ml456") is None

def test_unknown_url():
    assert match_parser_type("https://example.com/") is None