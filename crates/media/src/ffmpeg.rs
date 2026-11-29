//! FFmpeg 命令构造（纯函数）。移植自 2.x `util/ffmpeg/command.py` 的 `FFmpegCommand`：
//! argv 的写法在 ADR-001 中属于"仅参考"，验收比对的是产物的流信息（见 `tests/ffmpeg_products.rs`）。
//!
//! 路径原样由调用方传入，这里不做任何平台相关的处理（D6）；执行与看门狗在 P3。

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// 独立音频流扩展名 → 重封装时使用的输出封装器（2.x `REMUX_AUDIO_MUXERS`，#351、#476）。
pub const REMUX_AUDIO_MUXERS: &[(&str, &str)] =
    &[("m4a", "mp4"), ("flac", "flac"), ("ec3", "eac3")];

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

/// 要嵌入的字幕轨（只有 MKV 支持）。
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

    fn subtitles(&mut self, subs: &[SubtitleTrack]) {
        for (i, s) in subs.iter().enumerate() {
            let index = self.input(&s.file, &[]);
            self.param(&["-map", &format!("{index}:s:0")]);
            if let Some(t) = s.title.as_deref().filter(|t| !t.is_empty()) {
                self.param(&[&format!("-metadata:s:s:{i}"), &format!("title={t}")]);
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
        self.param(&["-c:s", "copy"]);
    }

    fn chapter(&mut self, chapter: &Path) {
        let index = self.input(chapter, &["-f", "ffmetadata"]);
        self.param(&["-map_chapters", &index.to_string()]);
    }

    fn extras(&mut self, extras: &Extras, maps: &[&str], matroska: bool) {
        if let Some(c) = &extras.cover {
            self.cover(c, maps, matroska);
        } else if !extras.subtitles.is_empty() {
            // 字幕轨的 -map 会让默认流选择失效，主流必须显式映射
            self.map(maps);
        }
        if !extras.subtitles.is_empty() {
            self.subtitles(&extras.subtitles);
        }
        if let Some(ch) = &extras.chapter {
            self.chapter(ch);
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
    let mut c = Command {
        output: output.as_os_str().to_owned(),
        ..Command::default()
    };
    c.input(input, &[]);
    c.param(&["-c:a", "libmp3lame", "-q:a", "2"]);
    c.build()
}

/// 把 DASH 的分片音频流重新封装进标准容器；输出封装器按扩展名显式指定（#351、#476）。
pub fn remux_audio(input: &Path, output: &Path) -> Vec<OsString> {
    let mut c = Command {
        output: output.as_os_str().to_owned(),
        ..Command::default()
    };
    c.input(input, &[]);
    c.param(&["-c", "copy", "-movflags", "+faststart"]);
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
    }

    #[test]
    fn concat_list_escapes_quotes() {
        assert_eq!(
            concat_list(&["a'b.flv".into(), "c.flv".into()]),
            "file 'a'\\''b.flv'\nfile 'c.flv'\n"
        );
    }
}
