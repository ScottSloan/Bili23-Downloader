//! 画质、音质、编码的**唯一码表**（R1 C8、草案 02 §4.2）。
//!
//! 命名变量 `video_quality` / `audio_quality` / `video_codec` 的取值、媒体库的 `Variant.profile`、
//! 配置中的清晰度偏好都使用这里的稳定代码，不再使用界面译文（切换界面语言时文件名不变）。
//! 代码沿用 2.x 的内部键（`util/common/data/media_info.py:1-60`），数字是 Web 端接口中的取值。

use crate::content::code_enum;

code_enum! {
    /// 画质。
    VideoQuality {
        /// 8K 超高清（qn 127）
        Q8K => "8K",
        /// 杜比视界（qn 126）
        DolbyVision => "DOLBY_VISION",
        /// HDR 真彩（qn 125）
        Hdr => "HDR",
        /// 4K SDR 增强（qn 122）
        Q4KSdr => "4K_SDR",
        /// 4K 超高清（qn 120）
        Q4K => "4K",
        /// 1080P 60 帧（qn 116）
        Q1080P60 => "1080P60",
        /// 1080P 高码率（qn 112）
        Q1080PPlus => "1080P+",
        /// 智能修复（qn 100）
        Ai => "AI",
        /// 1080P 高清（qn 80）
        Q1080P => "1080P",
        /// 720P 准高清（qn 64）
        Q720P => "720P",
        /// 480P 标清（qn 32）
        Q480P => "480P",
        /// 360P 流畅（qn 16）
        Q360P => "360P",
    }
}

impl VideoQuality {
    /// Web 端接口中的 `qn`。
    pub const fn qn(self) -> u32 {
        match self {
            Self::Q8K => 127,
            Self::DolbyVision => 126,
            Self::Hdr => 125,
            Self::Q4KSdr => 122,
            Self::Q4K => 120,
            Self::Q1080P60 => 116,
            Self::Q1080PPlus => 112,
            Self::Ai => 100,
            Self::Q1080P => 80,
            Self::Q720P => 64,
            Self::Q480P => 32,
            Self::Q360P => 16,
        }
    }

    /// 由 `qn` 查找。
    pub fn from_qn(qn: u32) -> Option<Self> {
        Self::ALL.iter().copied().find(|q| q.qn() == qn)
    }
}

code_enum! {
    /// 音质。
    AudioQuality {
        /// Hi-Res 无损（30251）
        HiRes => "HI_RES",
        /// 杜比全景声（30250）
        DolbyAtmos => "DOLBY_ATMOS",
        /// 192 kbps（30280）
        K192 => "192K",
        /// 132 kbps（30232）
        K132 => "132K",
        /// 64 kbps（30216）
        K64 => "64K",
    }
}

impl AudioQuality {
    /// Web 端接口中的音频流 `id`。
    pub const fn id(self) -> u32 {
        match self {
            Self::HiRes => 30251,
            Self::DolbyAtmos => 30250,
            Self::K192 => 30280,
            Self::K132 => 30232,
            Self::K64 => 30216,
        }
    }

    /// 由音频流 `id` 查找。
    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.iter().copied().find(|q| q.id() == id)
    }
}

code_enum! {
    /// 视频编码。
    VideoCodec {
        /// H.264（codecid 7）
        Avc => "AVC",
        /// H.265（codecid 12）
        Hevc => "HEVC",
        /// AV1（codecid 13）
        Av1 => "AV1",
    }
}

impl VideoCodec {
    /// Web 端接口中的 `codecid`。
    pub const fn codecid(self) -> u32 {
        match self {
            Self::Avc => 7,
            Self::Hevc => 12,
            Self::Av1 => 13,
        }
    }

    /// 由 `codecid` 查找。
    pub fn from_codecid(id: u32) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.codecid() == id)
    }

    /// 由 RFC 6381 编码串的前缀（`avc1.640032` 的 `avc1`）查找（2.x `media_info.py` 的 `video_codec_prefix_map`）。
    pub fn from_rfc6381(codecs: &str) -> Option<Self> {
        match codecs.split('.').next()? {
            "avc1" => Some(Self::Avc),
            "hev1" | "hvc1" | "dvh1" => Some(Self::Hevc),
            "av01" => Some(Self::Av1),
            _ => None,
        }
    }
}

code_enum! {
    /// 音频编码。
    AudioCodec {
        /// AAC LC（`mp4a.40.2`）
        Aac => "AAC",
        /// FLAC（`fLaC`）
        Flac => "FLAC",
        /// E-AC-3（杜比，`ec-3`）
        Eac3 => "EAC3",
    }
}

impl AudioCodec {
    /// 由 RFC 6381 编码串查找。
    pub fn from_rfc6381(codecs: &str) -> Option<Self> {
        match codecs {
            "mp4a.40.2" => Some(Self::Aac),
            "fLaC" | "flac" => Some(Self::Flac),
            "ec-3" => Some(Self::Eac3),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_ids_roundtrip_and_are_unique() {
        for q in VideoQuality::ALL {
            assert_eq!(VideoQuality::from_qn(q.qn()), Some(*q));
            assert_eq!(VideoQuality::from_code(q.as_str()), Some(*q));
        }
        for q in AudioQuality::ALL {
            assert_eq!(AudioQuality::from_id(q.id()), Some(*q));
        }
        for c in VideoCodec::ALL {
            assert_eq!(VideoCodec::from_codecid(c.codecid()), Some(*c));
        }
        assert_eq!(VideoQuality::from_qn(200), None);
        assert_eq!(AudioQuality::from_id(30300), None);
        assert_eq!(VideoCodec::from_codecid(20), None);
    }

    #[test]
    fn rfc6381_prefixes() {
        assert_eq!(
            VideoCodec::from_rfc6381("avc1.640032"),
            Some(VideoCodec::Avc)
        );
        assert_eq!(
            VideoCodec::from_rfc6381("hev1.1.6.L120.90"),
            Some(VideoCodec::Hevc)
        );
        assert_eq!(
            VideoCodec::from_rfc6381("dvh1.08.07"),
            Some(VideoCodec::Hevc)
        );
        assert_eq!(
            VideoCodec::from_rfc6381("av01.0.08M.08"),
            Some(VideoCodec::Av1)
        );
        assert_eq!(VideoCodec::from_rfc6381("vp09"), None);
        assert_eq!(AudioCodec::from_rfc6381("mp4a.40.2"), Some(AudioCodec::Aac));
        assert_eq!(AudioCodec::from_rfc6381("fLaC"), Some(AudioCodec::Flac));
        assert_eq!(AudioCodec::from_rfc6381("ec-3"), Some(AudioCodec::Eac3));
        assert_eq!(AudioCodec::from_rfc6381("opus"), None);
    }

    #[test]
    fn codes_are_filename_safe() {
        let codes = VideoQuality::ALL
            .iter()
            .map(|q| q.as_str())
            .chain(AudioQuality::ALL.iter().map(|q| q.as_str()))
            .chain(VideoCodec::ALL.iter().map(|c| c.as_str()))
            .chain(AudioCodec::ALL.iter().map(|c| c.as_str()));
        for code in codes {
            assert!(!code.chars().any(|c| "<>:\"/\\|?* ".contains(c)), "{code}");
        }
    }
}
