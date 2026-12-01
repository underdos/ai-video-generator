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
