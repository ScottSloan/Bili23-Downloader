# FFmpeg 组件需求清单

| 项 | 内容 |
|---|---|
| 用途 | 3.x 实际用到的 FFmpeg 组件。随包 FFmpeg（ADR-005 §3，`tools/ffmpeg.lock.toml`）必须全部具备；`cargo xtask ffmpeg check` 按这份清单核对；`bili23 doctor`（P4 起）也按它核对，经 app 的 `system.doctor` 用例调用（CLI 不能直接依赖 media，ADR-004 D4）（#476 的教训） |
| 依据 | `crates/media/src/ffmpeg.rs` 构造的 argv（合并、封面、字幕、章节、FLV 分段、m4a 转 mp3、音频重封装），以及 `crates/media/tests/ffmpeg_products.rs` 的 19 个场景；同时覆盖 2.x 依赖的封装器 |
| 来源 | 与 [ScottSloan/ffmpeg-build](https://github.com/ScottSloan/ffmpeg-build) 的 `components.txt` 一致（2026-11-30，`v9.0.1-1`） |

## 同步约定

1. 这份清单与 ffmpeg-build 的 `components.txt` **双向同步**，两边的组件集合必须相同。
2. 3.x 新增 argv 用到新组件时：先在 ffmpeg-build 中加入组件并发布新 Release → 本仓库在同一个 PR 中更新 `tools/ffmpeg.lock.toml` 与本清单 → 本机用新版本跑一遍产物比对（`cargo xtask pre-release --skip-realfs`；单独跑 `cargo nextest run -p bili23-media` 时要设置 `BILI23_FFMPEG_DIR` 指向随包 FFmpeg，只设 `BILI23_REQUIRE_FFMPEG=1` 而不设目录时测试直接失败）；打 `v3.*` tag 之前，`cargo xtask pre-release` 会再跑一遍（ADR-009：`release.yml` 已不再运行 `ffmpeg-products`）。
3. ffmpeg-build 调整组件时（例如为 ffprobe 增加解复用器），在升级锁定文件的 PR 中同步本清单。
4. 下面代码块的格式与 `components.txt` 完全相同：`<类别> <名字> [<名字> ...]`；`cargo xtask ffmpeg check` 只读取两个标记之间的内容。parser 没有运行期的列表命令，从 `ffmpeg -version` 的 `configuration:` 一行中核对。

<!-- components:begin -->
```text
demuxer  mov flv concat ffmetadata image2 ass mp3 matroska flac eac3
muxer    mp4 ipod matroska flv mp3 flac eac3
decoder  h264 hevc av1 aac flac ac3 eac3 mjpeg png webp ass
encoder  png libmp3lame flac mjpeg ass
parser   h264 hevc av1 aac flac ac3 mjpeg
bsf      h264_mp4toannexb
filter   scale format aresample aformat null anull copy
protocol file pipe concat
```
<!-- components:end -->

## 已知限制

- 随包的 `v9.0.1-1` 缺少 `mov_text` 编码器。启用 MP4 内嵌字幕时会保留视频并提示跳过字幕。使用带此编码器的 FFmpeg 即可嵌入文本字幕，MKV 的 ASS 字幕不受影响。
- 构建中没有 AV1 软件解码器，把 avif 图片嵌入 MP4 会失败（MKV 附件不需要解码，不受影响）。2.x 也一样。3.x 自 #564 起嵌入主文件只用 jpg / png，另存格式为 webp / avif 时按 jpg 再取一次，不会遇到这个限制（推迟事项 DONE-33）。
- 没有 lavfi 与任何视频编码器，所以产物比对的输入不能现场合成，改为入库的小文件（`fixtures/ffmpeg-inputs/`，P3 清单 Q9）。
- 直播录制（3.0 之后）如果要支持 HLS-TS，需要加入 `mpegts` 解复用器与 `aac_adtstoasc`（R3 §6.5）。
