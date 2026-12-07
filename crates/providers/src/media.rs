//! A generated file as it comes back from a provider.

/// Bytes of an image, audio, or video file, and the file extension that
/// names its format (`png`, `wav`, `mp3`, `mp4`).
#[derive(Clone, PartialEq, Eq)]
pub struct Media {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
}

/// The image formats providers send and return: file extension and MIME
/// type. The first entry of a MIME type names its extension.
const IMAGE_TYPES: [(&str, &str); 5] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
];

impl Media {
    /// The MIME type of this image, from its extension; PNG when the
    /// extension names no image format.
    pub(crate) fn image_mime_type(&self) -> &'static str {
        IMAGE_TYPES
            .iter()
            .find(|(extension, _)| *extension == self.extension)
            .map_or("image/png", |(_, mime)| mime)
    }

    /// This image inline, as a base64 `data:` URI.
    pub(crate) fn data_uri(&self) -> String {
        use base64::Engine as _;
        format!(
            "data:{};base64,{}",
            self.image_mime_type(),
            base64::engine::general_purpose::STANDARD.encode(&self.bytes)
        )
    }
}

/// The file extension of an image a provider returned: from its MIME type,
/// or from its first bytes when it has none; PNG otherwise.
pub(crate) fn image_extension(mime_type: Option<&str>, bytes: &[u8]) -> &'static str {
    let named = mime_type.and_then(|mime_type| {
        IMAGE_TYPES
            .iter()
            .find(|(_, mime)| *mime == mime_type)
            .map(|(extension, _)| *extension)
    });
    match named {
        Some(extension) => extension,
        None if bytes.starts_with(b"\xff\xd8\xff") => "jpg",
        None if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => "webp",
        None => "png",
    }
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
