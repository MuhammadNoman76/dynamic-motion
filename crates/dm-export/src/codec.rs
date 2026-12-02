//! Output codecs and their FFmpeg settings.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

/// Supported output formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    /// H.264 in MP4 - plays everywhere.
    H264,
    /// H.265/HEVC in MP4 - ~40% smaller at equal quality.
    H265,
    /// VP9 in WebM - supports transparency.
    Vp9,
    /// AV1 (SVT-AV1) in MP4 - best compression.
    Av1,
    /// Apple ProRes 422 HQ in MOV - editing/mastering intermediate.
    ProRes,
    /// Apple ProRes 4444 in MOV with alpha - for compositing in NLEs.
    ProRes4444,
    /// Animated GIF with an optimised palette.
    Gif,
    /// Lossless PNG image sequence (with alpha).
    Png,
}

impl Codec {
    pub const ALL: [Codec; 8] = [
        Codec::H264,
        Codec::H265,
        Codec::Vp9,
        Codec::Av1,
        Codec::ProRes,
        Codec::ProRes4444,
        Codec::Gif,
        Codec::Png,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Codec::H264 => "h264",
            Codec::H265 => "h265",
            Codec::Vp9 => "vp9",
            Codec::Av1 => "av1",
            Codec::ProRes => "prores",
            Codec::ProRes4444 => "prores4444",
            Codec::Gif => "gif",
            Codec::Png => "png",
        }
    }

    /// Default file extension.
    pub fn extension(self) -> &'static str {
        match self {
            Codec::H264 | Codec::H265 | Codec::Av1 => "mp4",
            Codec::Vp9 => "webm",
            Codec::ProRes | Codec::ProRes4444 => "mov",
            Codec::Gif => "gif",
            Codec::Png => "png",
        }
    }

    /// Guess from an output path's extension.
    pub fn from_path(path: &Path) -> Option<Codec> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "mp4" | "m4v" | "mkv" => Codec::H264,
            "webm" => Codec::Vp9,
            "mov" => Codec::ProRes,
            "gif" => Codec::Gif,
            "png" => Codec::Png,
            _ => return None,
        })
    }

    pub fn supports_alpha(self) -> bool {
        matches!(
            self,
            Codec::Vp9 | Codec::ProRes4444 | Codec::Png | Codec::Gif
        )
    }

    pub fn supports_audio(self) -> bool {
        !matches!(self, Codec::Gif | Codec::Png)
    }

    /// Whether the encoder needs even frame dimensions (4:2:0 chroma subsampling).
    pub fn needs_even_size(self) -> bool {
        matches!(self, Codec::H264 | Codec::H265 | Codec::Vp9 | Codec::Av1)
    }

    pub fn default_crf(self) -> Option<u32> {
        match self {
            Codec::H264 => Some(18),
            Codec::H265 => Some(22),
            Codec::Vp9 => Some(28),
            Codec::Av1 => Some(30),
            _ => None,
        }
    }

    /// Output pixel format.
    pub fn pix_fmt(self, alpha: bool) -> &'static str {
        match self {
            Codec::H264 | Codec::H265 | Codec::Av1 => "yuv420p",
            Codec::Vp9 => {
                if alpha {
                    "yuva420p"
                } else {
                    "yuv420p"
                }
            }
            Codec::ProRes => "yuv422p10le",
            Codec::ProRes4444 => "yuva444p10le",
            Codec::Gif => "pal8",
            Codec::Png => "rgba",
        }
    }

    /// Encoder arguments (after the filter graph).
    pub(crate) fn encoder_args(self, crf: Option<u32>, preset: Option<&str>) -> Vec<String> {
        let crf = crf.or(self.default_crf()).unwrap_or(20).to_string();
        let v: Vec<&str> = match self {
            Codec::H264 => vec![
                "-c:v",
                "libx264",
                "-preset",
                preset.unwrap_or("medium"),
                "-crf",
                &crf,
                "-profile:v",
                "high",
                "-movflags",
                "+faststart",
            ],
            Codec::H265 => vec![
                "-c:v",
                "libx265",
                "-preset",
                preset.unwrap_or("medium"),
                "-crf",
                &crf,
                "-tag:v",
                "hvc1",
                "-x265-params",
                "log-level=error",
                "-movflags",
                "+faststart",
            ],
            Codec::Vp9 => vec![
                "-c:v",
                "libvpx-vp9",
                "-crf",
                &crf,
                "-b:v",
                "0",
                "-row-mt",
                "1",
                "-deadline",
                "good",
                "-cpu-used",
                preset.unwrap_or("2"),
            ],
            Codec::Av1 => vec![
                "-c:v",
                "libsvtav1",
                "-crf",
                &crf,
                "-preset",
                preset.unwrap_or("8"),
                "-movflags",
                "+faststart",
            ],
            Codec::ProRes => vec!["-c:v", "prores_ks", "-profile:v", "3", "-vendor", "apl0"],
            Codec::ProRes4444 => vec![
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4",
                "-alpha_bits",
                "16",
                "-vendor",
                "apl0",
            ],
            Codec::Gif => vec!["-loop", "0"],
            Codec::Png => vec![],
        };
        let mut out: Vec<String> = v.into_iter().map(String::from).collect();
        if !matches!(self, Codec::Gif | Codec::Png) {
            out.extend(
                [
                    "-colorspace",
                    "bt709",
                    "-color_primaries",
                    "bt709",
                    "-color_trc",
                    "bt709",
                    "-color_range",
                    "tv",
                ]
                .map(String::from),
            );
        }
        out
    }

    /// Audio encoder arguments.
    pub(crate) fn audio_args(self) -> Vec<String> {
        let v: &[&str] = match self {
            Codec::Vp9 => &["-c:a", "libopus", "-b:a", "192k"],
            Codec::ProRes | Codec::ProRes4444 => &["-c:a", "pcm_s16le"],
            _ => &["-c:a", "aac", "-b:a", "192k"],
        };
        v.iter().map(|s| s.to_string()).collect()
    }
}

impl fmt::Display for Codec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Codec {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(
            match s.to_ascii_lowercase().replace(['-', '_', '.'], "").as_str() {
                "h264" | "x264" | "avc" | "mp4" => Codec::H264,
                "h265" | "x265" | "hevc" => Codec::H265,
                "vp9" | "webm" => Codec::Vp9,
                "av1" => Codec::Av1,
                "prores" | "prores422" | "proreshq" | "mov" => Codec::ProRes,
                "prores4444" | "proresalpha" => Codec::ProRes4444,
                "gif" => Codec::Gif,
                "png" | "pngs" | "sequence" => Codec::Png,
                _ => {
                    return Err(format!(
                        "unknown codec {s:?} (expected one of: {})",
                        Codec::ALL.map(|c| c.name()).join(", ")
                    ));
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_guess() {
        assert_eq!("H.264".parse::<Codec>().unwrap(), Codec::H264);
        assert_eq!("prores-4444".parse::<Codec>().unwrap(), Codec::ProRes4444);
        assert_eq!(Codec::from_path(Path::new("a/b.webm")), Some(Codec::Vp9));
        assert_eq!(Codec::from_path(Path::new("x")), None);
        for c in Codec::ALL {
            assert_eq!(c.name().parse::<Codec>().unwrap(), c);
        }
    }
}
