//! FFmpeg 命令构造（纯函数）。移植自 2.x `util/ffmpeg/command.py` 的 `FFmpegCommand`：
//! argv 的写法在 ADR-001 中属于"仅参考"，验收比对的是产物的流信息（见 `tests/ffmpeg_products.rs`）。
//!
//! 路径原样由调用方传入，这里不做任何平台相关的处理（D6）；执行与看门狗在 P3。

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// 独立音频流扩展名 → 重封装时使用的输出封装器（2.x `REMUX_AUDIO_MUXERS`，#351、#476）。
pub const REMUX_AUDIO_MUXERS: &[(&str, &str)] =
    &[("m4a", "mp4"), ("flac", "flac"), ("ec3", "eac3")];

/// 写入媒体容器的来源键标签名（W8-1，草案 03 §9）。读回时 ffprobe 的 `format.tags` 中键名不变。
pub const SOURCE_KEY_TAG: &str = "BILI23_SOURCE_KEY";

/// MKV 封面附件的 MIME 类型（2.x `COVER_ATTACHMENT_MIMETYPES`，#493）。
pub const COVER_MIMETYPES: &[(&str, &str)] = &[
    ("jpg", "image/jpeg"),
    ("png", "image/png"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
];

fn ext_lower(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn is_matroska(p: &Path) -> bool {
    ext_lower(p) == "mkv"
}

/// 要嵌入的字幕轨。MKV 保留 ASS，MP4 转为 `mov_text`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleTrack {
    /// ASS 文件
    pub file: PathBuf,
    /// 轨道标题
    pub title: Option<String>,
    /// ISO 639-2 语言码
    pub language: Option<String>,
    /// 是否默认显示
    pub default: bool,
}

/// 合并时的可选附加内容。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extras {
    /// 封面
    pub cover: Option<PathBuf>,
    /// ffmetadata 章节文件
    pub chapter: Option<PathBuf>,
    /// 字幕轨
    pub subtitles: Vec<SubtitleTrack>,
    /// 写入容器的来源键（W8-1，3.x 新增；为 `None` 时 argv 与 2.x 相同）
    pub source_key: Option<String>,
}

#[derive(Debug, Default)]
struct Command {
    inputs: Vec<(Vec<OsString>, OsString)>,
    params: Vec<OsString>,
    output: OsString,
}

impl Command {
    fn input(&mut self, path: &Path, opts: &[&str]) -> usize {
        self.inputs.push((
            opts.iter().map(OsString::from).collect(),
            path.as_os_str().to_owned(),
        ));
        self.inputs.len() - 1
    }

    fn param(&mut self, args: &[&str]) -> &mut Self {
        self.params.extend(args.iter().map(OsString::from));
        self
    }

    fn param_os(&mut self, flag: &str, value: &OsStr) -> &mut Self {
        self.params.push(flag.into());
        self.params.push(value.to_owned());
        self
    }

    /// 杜比视界的配置记录（dvcC / dvvC）需要 `-strict unofficial`，所有封装流程统一带上。
    fn allow_unofficial(&mut self) {
        self.param(&["-strict", "unofficial"]);
    }

    fn map(&mut self, maps: &[&str]) {
        for m in maps {
            self.param(&["-map", m]);
        }
    }

    fn cover(&mut self, cover: &Path, maps: &[&str], matroska: bool) {
        self.map(maps);
        if matroska {
            // MKV：封面走 Matroska 附件，不占输入索引（#493）
            let ext = ext_lower(cover);
            let mime = COVER_MIMETYPES
                .iter()
                .find(|(e, _)| *e == ext)
                .map_or("image/jpeg", |(_, m)| m);
            self.param_os("-attach", cover.as_os_str());
            self.param(&["-metadata:s:t:0", &format!("mimetype={mime}")]);
            self.param(&["-metadata:s:t:0", &format!("filename=cover.{ext}")]);
        } else {
            // MP4：封面作为一路 attached_pic 视频流写入
            let index = self.input(cover, &[]);
            self.param(&["-map", &format!("{index}:v:0")]);
            self.param(&[
                "-c:v:1",
                "png",
                "-disposition:v:1",
                "attached_pic",
                "-pix_fmt:v:1",
                "rgba",
            ]);
        }
    }

    fn subtitles(&mut self, subs: &[SubtitleTrack], matroska: bool) {
        let title_key = if matroska { "title" } else { "handler_name" };
        for (i, s) in subs.iter().enumerate() {
            let index = self.input(&s.file, &[]);
            self.param(&["-map", &format!("{index}:s:0")]);
            if let Some(t) = s.title.as_deref().filter(|t| !t.is_empty()) {
                self.param(&[&format!("-metadata:s:s:{i}"), &format!("{title_key}={t}")]);
            }
            if let Some(l) = s.language.as_deref().filter(|l| !l.is_empty()) {
                self.param(&[&format!("-metadata:s:s:{i}"), &format!("language={l}")]);
            }
            // 每条轨都显式给出 disposition，否则 FFmpeg 会把第一条字幕轨自动设为 default
            self.param(&[
                &format!("-disposition:s:{i}"),
                if s.default { "default" } else { "0" },
            ]);
        }
        self.param(&["-c:s", if matroska { "copy" } else { "mov_text" }]);
    }

    fn chapter(&mut self, chapter: &Path) {
        let index = self.input(chapter, &["-f", "ffmetadata"]);
        self.param(&["-map_chapters", &index.to_string()]);
    }

    /// 写来源键标签：MKV 为全局 tag；MP4 / M4A / MOV 需要 `use_metadata_tags` 才会写出自由键（`mdta`，
    /// 不占用 `comment`）；MP3 写成 ID3 `TXXX`，FLAC 写成 Vorbis 注释（两者由封装器按键名自动处理）。
    /// 其他封装器（例如裸 E-AC-3）不支持元数据，跳过。返回是否需要 `use_metadata_tags`。
    fn source_key(&mut self, key: Option<&str>, output: &Path) -> bool {
        let Some(key) = key.filter(|k| !k.is_empty()) else {
            return false;
        };
        let ext = ext_lower(output);
        let mp4 = matches!(ext.as_str(), "mp4" | "m4a" | "mov");
        if !mp4 && !matches!(ext.as_str(), "mkv" | "mka" | "mp3" | "flac") {
            return false;
        }
        self.param(&["-metadata", &format!("{SOURCE_KEY_TAG}={key}")]);
        mp4
    }

    fn extras(&mut self, extras: &Extras, maps: &[&str], matroska: bool) {
        if let Some(c) = &extras.cover {
            self.cover(c, maps, matroska);
        } else if !extras.subtitles.is_empty() {
            // 字幕轨的 -map 会让默认流选择失效，主流必须显式映射
            self.map(maps);
        }
        if !extras.subtitles.is_empty() {
            self.subtitles(&extras.subtitles, matroska);
        }
        if let Some(ch) = &extras.chapter {
            self.chapter(ch);
        }
        let output = PathBuf::from(&self.output);
        if self.source_key(extras.source_key.as_deref(), &output) {
            self.param(&["-movflags", "+use_metadata_tags"]);
        }
    }

    fn build(self) -> Vec<OsString> {
        let mut argv: Vec<OsString> = vec!["-y".into()];
        for (opts, path) in self.inputs {
            argv.extend(opts);
            argv.push("-i".into());
            argv.push(path);
        }
        argv.extend(self.params);
        argv.push(self.output);
        argv
    }
}

/// 视频流与音频流合并（DASH）。`hevc` 为真且输出是 MKV 时，把视频标签改为 `hvc1`（#499）。
/// 返回的 argv 不含可执行文件本身。
pub fn merge_video_audio(
    video: &Path,
    audio: &Path,
    output: &Path,
    extras: &Extras,
    hevc: bool,
) -> Vec<OsString> {
    let matroska = is_matroska(output);
    let mut c = Command {
        output: output.as_os_str().to_owned(),
        ..Command::default()
    };
    c.input(video, &[]);
    c.input(audio, &[]);
    c.param(&["-c:v", "copy", "-c:a", "copy"]);
    c.allow_unofficial();
    if matroska && hevc {
        c.param(&["-tag:v:0", "hvc1"]);
    }
    c.extras(extras, &["0:v:0", "1:a:0"], matroska);
    c.build()
}

/// FLV 分段拼接（concat 列表文件）。音频用可选映射 `0:a?`，兼容没有音轨的分段。
pub fn merge_video_parts(list_file: &Path, output: &Path, extras: &Extras) -> Vec<OsString> {
    let matroska = is_matroska(output);
    let mut c = Command {
        output: output.as_os_str().to_owned(),
        ..Command::default()
    };
    c.input(list_file, &["-f", "concat", "-safe", "0"]);
    c.param(&["-c:v", "copy", "-c:a", "copy"]);
    c.allow_unofficial();
    c.extras(extras, &["0:v:0", "0:a?"], matroska);
    c.build()
}

/// m4a 转 mp3。
pub fn convert_m4a_to_mp3(input: &Path, output: &Path) -> Vec<OsString> {
    convert_m4a_to_mp3_tagged(input, output, None)
}

/// m4a 转 mp3，并写入来源键（W8-1）。`source_key` 为 `None` 时与 [`convert_m4a_to_mp3`] 相同。
pub fn convert_m4a_to_mp3_tagged(
    input: &Path,
    output: &Path,
    source_key: Option<&str>,
) -> Vec<OsString> {
    let mut c = Command {
        output: output.as_os_str().to_owned(),
        ..Command::default()
    };
    c.input(input, &[]);
    c.param(&["-c:a", "libmp3lame", "-q:a", "2"]);
    c.source_key(source_key, output);
    c.build()
}

/// 把 DASH 的分片音频流重新封装进标准容器；输出封装器按扩展名显式指定（#351、#476）。
pub fn remux_audio(input: &Path, output: &Path) -> Vec<OsString> {
    remux_audio_tagged(input, output, None)
}

/// 同 [`remux_audio`]，并写入来源键（W8-1）。`source_key` 为 `None` 时 argv 与 2.x 相同。
pub fn remux_audio_tagged(input: &Path, output: &Path, source_key: Option<&str>) -> Vec<OsString> {
    let mut c = Command {
        output: output.as_os_str().to_owned(),
        ..Command::default()
    };
    c.input(input, &[]);
    let tagged = c.source_key(source_key, output);
    let flags = if tagged {
        "+faststart+use_metadata_tags"
    } else {
        "+faststart"
    };
    c.param(&["-c", "copy", "-movflags", flags]);
    c.allow_unofficial();
    let ext = ext_lower(output);
    if let Some((_, muxer)) = REMUX_AUDIO_MUXERS.iter().find(|(e, _)| *e == ext) {
        c.param(&["-f", muxer]);
    }
    c.build()
}

/// concat 列表文件的内容：每行 `file '<路径>'`，路径中的单引号按 concat demuxer 的规则转义。
pub fn concat_list(parts: &[PathBuf]) -> String {
    let mut out = String::new();
    for p in parts {
        out.push_str("file '");
        out.push_str(&p.to_string_lossy().replace('\'', "'\\''"));
        out.push_str("'\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[OsString]) -> Vec<String> {
        v.iter().map(|x| x.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn remux_unknown_ext_has_no_muxer() {
        let a = remux_audio(Path::new("a.m4s"), Path::new("out.ogg"));
        assert!(!s(&a).contains(&"-f".to_owned()));
        let a = remux_audio(Path::new("a.m4s"), Path::new("out.M4A"));
        assert!(s(&a).windows(2).any(|w| w == ["-f", "mp4"]));
    }

    #[test]
    fn unknown_cover_ext_defaults_to_jpeg() {
        let ex = Extras {
            cover: Some("c.bmp".into()),
            ..Extras::default()
        };
        let a = s(&merge_video_audio(
            Path::new("v"),
            Path::new("a"),
            Path::new("o.mkv"),
            &ex,
            false,
        ));
        assert!(a.contains(&"mimetype=image/jpeg".to_owned()));
        assert!(a.contains(&"filename=cover.bmp".to_owned()));
    }

    #[test]
    fn mp4_subtitles_keep_stream_mapping_and_language() {
        let ex = Extras {
            subtitles: vec![SubtitleTrack {
                file: "s.ass".into(),
                title: Some("中文".into()),
                language: Some("chi".into()),
                default: true,
            }],
            ..Extras::default()
        };
        let mp4 = Path::new("o.mp4");
        for args in [
            merge_video_audio(Path::new("v.m4s"), Path::new("a.m4s"), mp4, &ex, false),
            merge_video_parts(Path::new("list.txt"), mp4, &ex),
        ] {
            let argv = s(&args);
            for pair in [
                ["-map", "0:v:0"],
                ["-metadata:s:s:0", "handler_name=中文"],
                ["-metadata:s:s:0", "language=chi"],
                ["-disposition:s:0", "default"],
                ["-c:s", "mov_text"],
            ] {
                assert!(argv.windows(2).any(|w| w == pair), "{argv:?}");
            }
        }
    }

    #[test]
    fn subtitle_without_title_or_language() {
        let ex = Extras {
            subtitles: vec![SubtitleTrack {
                file: "s.ass".into(),
                title: None,
                language: Some(String::new()),
                default: false,
            }],
            ..Extras::default()
        };
        let a = s(&merge_video_parts(
            Path::new("l.txt"),
            Path::new("o.mkv"),
            &ex,
        ));
        assert!(!a.iter().any(|x| x.starts_with("-metadata:s:s:")));
        assert!(a.windows(2).any(|w| w == ["-map", "0:a?"]));
        assert!(a.windows(2).any(|w| w == ["-c:s", "copy"]));
    }

    #[test]
    fn source_key_tag_per_container() {
        let key = Some("bili:ugc:1:2".to_owned());
        let ex = Extras {
            source_key: key.clone(),
            ..Extras::default()
        };
        let mp4 = s(&merge_video_audio(
            Path::new("v"),
            Path::new("a"),
            Path::new("o.mp4"),
            &ex,
            false,
        ));
        assert!(
            mp4.windows(2)
                .any(|w| w == ["-metadata", "BILI23_SOURCE_KEY=bili:ugc:1:2"])
        );
        assert!(
            mp4.windows(2)
                .any(|w| w == ["-movflags", "+use_metadata_tags"])
        );
        let mkv = s(&merge_video_parts(Path::new("l"), Path::new("o.mkv"), &ex));
        assert!(mkv.contains(&"BILI23_SOURCE_KEY=bili:ugc:1:2".to_owned()));
        assert!(!mkv.contains(&"-movflags".to_owned()));
        let m4a = s(&remux_audio_tagged(
            Path::new("a"),
            Path::new("o.m4a"),
            key.as_deref(),
        ));
        assert!(
            m4a.windows(2)
                .any(|w| w == ["-movflags", "+faststart+use_metadata_tags"])
        );
        let ec3 = s(&remux_audio_tagged(
            Path::new("a"),
            Path::new("o.ec3"),
            key.as_deref(),
        ));
        assert!(!ec3.iter().any(|x| x.contains("BILI23")));
        let mp3 = s(&convert_m4a_to_mp3_tagged(
            Path::new("a"),
            Path::new("o.mp3"),
            key.as_deref(),
        ));
        assert!(mp3.contains(&"BILI23_SOURCE_KEY=bili:ugc:1:2".to_owned()));
        // 没有来源键（或为空串）时 argv 与 2.x 相同
        assert_eq!(
            remux_audio_tagged(Path::new("a"), Path::new("o.m4a"), Some("")),
            remux_audio(Path::new("a"), Path::new("o.m4a"))
        );
        assert_eq!(
            convert_m4a_to_mp3_tagged(Path::new("a"), Path::new("o.mp3"), None),
            convert_m4a_to_mp3(Path::new("a"), Path::new("o.mp3"))
        );
    }

    #[test]
    fn concat_list_escapes_quotes() {
        assert_eq!(
            concat_list(&["a'b.flv".into(), "c.flv".into()]),
            "file 'a'\\''b.flv'\nfile 'c.flv'\n"
        );
    }
}
