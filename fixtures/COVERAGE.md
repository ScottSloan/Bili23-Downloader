# 黄金样例覆盖率

由 `python -m golden_export coverage` 生成，请勿手工编辑。

| 类别 | 说明 | 样例数 | 状态 |
|---|---|---:|---|
| `parse` | 13 类链接的解析结果（规范化树 JSON） | 34 | ✅ |
| `streams` | 取流参数与可用流列表（5 种取流接口） | 13 | ✅ |
| `wbi` | wbi 签名 | 7 | ✅ |
| `risk` | 风控参数生成（buvid_fp、bili_ticket、ExClimbWuzhi 等） | 14 | ✅ |
| `danmaku` | 弹幕 XML 与 JSON | 4 | ✅ |
| `subtitle` | 字幕各格式 | 31 | ✅ |
| `ffmpeg` | FFmpeg 产物的流信息 | 19 | ✅ |
| `sanitize` | 文件名清洗的安全规则 | 19 | ✅ |
| `url`（P1 辅助） | 链接 → 解析类型（13 类链接的分类） | 64 | ✅ |
| `naming`（P1 辅助） | 内置命名预设与命名测试用例的渲染结果 | 50 | ✅ |
| `parse_batch`（P2 辅助） | 批量解析一组稿件链接（每条只保留目标稿件） | 1 | ✅ |
| `parse_interactive`（P3 辅助） | 互动视频探查全部节点后的解析树 | 1 | ✅ |
| `cdn`（P3 辅助） | 取流响应中的下载地址与 CDN 候选（过滤、镜像改写、地区顺序） | 17 | ✅ |
| `stream_select`（P3 辅助） | 下载阶段按偏好选流（画质 / 编码 / 音质） | 10 | ✅ |

## 13 类链接

| 类型 | 样例（✓ 成功 / ✗ 2.x 返回错误） |
|---|---|
| `video` | video_497_multi.anon ✓、video_497_single.anon ✓、video_multi_p.anon ✓、video_multi_p.normal ✓、video_multi_p.vip ✓、video_single.anon ✓、video_single.normal ✓、video_single.vip ✓、video_ugc_season.anon ✓ |
| `bangumi` | bangumi_ep.anon ✓、bangumi_md.anon ✓、bangumi_ss.anon ✓、bangumi_ss.normal ✓、bangumi_ss.vip ✓ |
| `cheese` | cheese.anon ✓、cheese.normal ✓、cheese.vip ✓ |
| `lesson` | lesson.normal ✗、lesson.vip ✗ |
| `list` | list_play_target_p2.anon ✓、list_season.anon ✓、list_season_p2.anon ✓、list_series.anon ✓ |
| `favlist` | favlist.normal ✓ |
| `space` | space.anon ✓、space_p2.anon ✓ |
| `popular` | popular_weekly.anon ✓、popular_weekly.normal ✓ |
| `watch_later` | watch_later.normal ✓ |
| `history` | history.normal ✓ |
| `festival` | festival.anon ✓ |
| `b23` | b23.anon ✓ |
| `audio` | audio_am.anon ✓、audio_au.anon ✓ |

## 5 种取流接口

| 类型 | 样例（✓ 成功 / ✗ 2.x 返回错误） |
|---|---|
| `video` | video_multi_p.anon ✓、video_multi_p.normal ✓、video_multi_p.vip ✓、video_single.anon ✓、video_single.normal ✓、video_single.vip ✓ |
| `bangumi` | bangumi_ss.anon ✓、bangumi_ss.normal ✓、bangumi_ss.vip ✓ |
| `cheese` | cheese.anon ✗、cheese.normal ✗、cheese.vip ✗ |
| `lesson` | ❌ 缺失 |
| `audio` | audio_au.anon ✓ |

## 缺口

- 13 类链接：lesson 没有成功的样例
- 5 种取流接口：cheese 没有成功的样例
- 5 种取流接口：lesson 没有成功的样例
