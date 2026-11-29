# 黄金样例覆盖率

由 `python -m golden_export coverage` 生成，请勿手工编辑。

| 类别 | 说明 | 样例数 | 状态 |
|---|---|---:|---|
| `parse` | 13 类链接的解析结果（规范化树 JSON） | 10 | ✅ |
| `streams` | 取流参数与可用流列表（5 种取流接口） | 2 | ✅ |
| `wbi` | wbi 签名 | 7 | ✅ |
| `risk` | 风控参数生成（buvid_fp、bili_ticket、ExClimbWuzhi 等） | 14 | ✅ |
| `danmaku` | 弹幕 XML 与 JSON | 3 | ✅ |
| `subtitle` | 字幕各格式 | 5 | ✅ |
| `ffmpeg` | FFmpeg 产物的流信息 | 19 | ✅ |
| `sanitize` | 文件名清洗的安全规则 | 19 | ✅ |

## 13 类链接

| 类型 | 样例（✓ 成功 / ✗ 2.x 返回错误） |
|---|---|
| `video` | video_single.anon ✓、video_ugc_season.anon ✓ |
| `bangumi` | bangumi_ep.anon ✓、bangumi_md.anon ✓、bangumi_ss.anon ✓ |
| `cheese` | ❌ 缺失 |
| `lesson` | ❌ 缺失 |
| `list` | list_season.anon ✓、list_series.anon ✓ |
| `favlist` | ❌ 缺失 |
| `space` | space.anon ✓ |
| `popular` | popular_weekly.anon ✓ |
| `watch_later` | ❌ 缺失 |
| `history` | ❌ 缺失 |
| `festival` | ❌ 缺失 |
| `b23` | b23.anon ✓ |
| `audio` | ❌ 缺失 |

## 5 种取流接口

| 类型 | 样例（✓ 成功 / ✗ 2.x 返回错误） |
|---|---|
| `video` | video_single.anon ✓ |
| `bangumi` | bangumi_ss.anon ✓ |
| `cheese` | ❌ 缺失 |
| `lesson` | ❌ 缺失 |
| `audio` | ❌ 缺失 |

## 缺口

- 13 类链接：cheese 没有成功的样例
- 13 类链接：lesson 没有成功的样例
- 13 类链接：favlist 没有成功的样例
- 13 类链接：watch_later 没有成功的样例
- 13 类链接：history 没有成功的样例
- 13 类链接：festival 没有成功的样例
- 13 类链接：audio 没有成功的样例
- 5 种取流接口：cheese 没有成功的样例
- 5 种取流接口：lesson 没有成功的样例
- 5 种取流接口：audio 没有成功的样例
