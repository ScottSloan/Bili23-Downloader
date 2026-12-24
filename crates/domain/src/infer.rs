//! 由媒体信息推断收编文件的画质、编码与音质（草案 03 §9）。

use crate::{
    AudioQuality, AudioTrack, DynamicRange, MediaInfo, VariantKind, VariantProfile, VideoCodec,
    VideoQuality, VideoTrack,
};

/// 由媒体信息推断收编文件的变体：补上画质、编码、音质。画质按分辨率、帧率与动态范围推断，
/// 分不出的（1080P 与 1080P 高码率）按较低的一档；音质按编码与码率。推断不出的保持未知。
#[must_use]
pub fn infer_profile(mut profile: VariantProfile, info: &MediaInfo) -> VariantProfile {
    if let Some(v) = info.video.first() {
        profile.video_quality = video_quality(v).map(|q| q.as_str().to_owned());
        profile.video_codec = match v.codec.as_str() {
            "h264" => Some(VideoCodec::Avc),
            "hevc" => Some(VideoCodec::Hevc),
            "av1" => Some(VideoCodec::Av1),
            _ => None,
        }
        .map(|c| c.as_str().to_owned());
    }
    if let Some(a) = info.audio.first() {
        profile.audio_quality = audio_quality(a).map(|q| q.as_str().to_owned());
    }
    if !info.video.is_empty() || !info.audio.is_empty() {
        profile.kind = match (info.video.is_empty(), info.audio.is_empty()) {
            (false, false) => VariantKind::Av,
            (false, true) => VariantKind::VideoOnly,
            _ => VariantKind::AudioOnly,
        };
        profile.inferred = true;
    }
    profile
}

fn video_quality(v: &VideoTrack) -> Option<VideoQuality> {
    // 宽银幕、竖屏的视频只有一边达到标准尺寸；编码时可能裁掉几个像素，留 5% 的余量
    let (long, short) = (v.width.max(v.height), v.width.min(v.height));
    let reaches = |l: u32, s: u32| long * 100 >= l * 95 || short * 100 >= s * 95;
    let high_fps = v.frame_rate > 50.0;
    if short == 0 {
        return None;
    }
    Some(match v.dynamic_range {
        DynamicRange::DolbyVision => VideoQuality::DolbyVision,
        DynamicRange::Hdr10 | DynamicRange::Hlg => VideoQuality::Hdr,
        DynamicRange::Sdr if reaches(7680, 4320) => VideoQuality::Q8K,
        DynamicRange::Sdr if reaches(3840, 2160) => VideoQuality::Q4K,
        DynamicRange::Sdr if reaches(1920, 1080) && high_fps => VideoQuality::Q1080P60,
        DynamicRange::Sdr if reaches(1920, 1080) => VideoQuality::Q1080P,
        DynamicRange::Sdr if reaches(1280, 720) => VideoQuality::Q720P,
        DynamicRange::Sdr if reaches(852, 480) => VideoQuality::Q480P,
        DynamicRange::Sdr => VideoQuality::Q360P,
    })
}

fn audio_quality(a: &AudioTrack) -> Option<AudioQuality> {
    match a.codec.as_str() {
        "flac" => Some(AudioQuality::HiRes),
        "eac3" => Some(AudioQuality::DolbyAtmos),
        "aac" => match a.bit_rate {
            0 => None,
            170_000.. => Some(AudioQuality::K192),
            90_000.. => Some(AudioQuality::K132),
            _ => Some(AudioQuality::K64),
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_inference() {
        let q = |w, h, fps, dr| {
            let info = MediaInfo {
                video: vec![VideoTrack {
                    codec: "h264".into(),
                    profile: String::new(),
                    width: w,
                    height: h,
                    frame_rate: fps,
                    bit_depth: 8,
                    dynamic_range: dr,
                    bit_rate: 0,
                }],
                ..MediaInfo::default()
            };
            let p = infer_profile(VariantProfile::of_kind(VariantKind::Av), &info);
            assert!(p.inferred);
            assert_eq!(p.kind, VariantKind::VideoOnly);
            p.video_quality.unwrap()
        };
        let sdr = DynamicRange::Sdr;
        for (w, h, fps, want) in [
            (1920, 1080, 30.0, "1080P"),
            (1920, 804, 23.976, "1080P"),
            (1080, 1920, 60.0, "1080P60"),
            (1916, 1076, 30.0, "1080P"),
            (3840, 1608, 24.0, "4K"),
            (1280, 720, 60.0, "720P"),
            (852, 480, 30.0, "480P"),
            (640, 360, 30.0, "360P"),
            (426, 240, 30.0, "360P"),
        ] {
            assert_eq!(q(w, h, fps, sdr), want, "{w}x{h}");
        }
        assert_eq!(
            q(3840, 2160, 60.0, DynamicRange::DolbyVision),
            "DOLBY_VISION"
        );
        assert_eq!(q(3840, 2160, 60.0, DynamicRange::Hdr10), "HDR");
        let a = |codec: &str, bit_rate| {
            audio_quality(&AudioTrack {
                codec: codec.into(),
                atmos: false,
                channels: 2,
                sample_rate: 48000,
                bit_rate,
                language: String::new(),
                title: String::new(),
            })
        };
        assert_eq!(a("aac", 192_000), Some(AudioQuality::K192));
        assert_eq!(a("aac", 128_000), Some(AudioQuality::K132));
        assert_eq!(a("aac", 0), None);
        assert_eq!(a("flac", 0), Some(AudioQuality::HiRes));
        assert_eq!(a("mp3", 320_000), None);
        // 读不出内容时不改动，也不算推断
        let p = VariantProfile::of_kind(VariantKind::Av);
        assert_eq!(infer_profile(p.clone(), &MediaInfo::default()), p);
    }
}
