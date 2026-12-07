//! A generated file as it comes back from a provider.

/// Bytes of an image, audio, or video file, and the file extension that
/// names its format (`png`, `wav`, `mp3`, `mp4`).
#[derive(Clone, PartialEq, Eq)]
pub struct Media {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Media({} bytes of {})", self.bytes.len(), self.extension)
    }
}

/// `9:16` for 1080×1920: the aspect ratio of a frame, as image and video
/// providers take it.
pub(crate) fn aspect_ratio(width: u32, height: u32) -> String {
    fn gcd(a: u32, b: u32) -> u32 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let divisor = gcd(width, height).max(1);
    format!("{}:{}", width / divisor, height / divisor)
}
