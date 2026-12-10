#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use renderer::Renderer;

/// The renderer under test: `CHROME_BIN` is a real `chrome-headless-shell`,
/// as `ffmpeg` is a real binary on `PATH` (see ENV.md).
pub fn renderer() -> Renderer {
    Renderer::from_env().expect("set CHROME_BIN to a chrome-headless-shell binary (see ENV.md)")
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// A fresh scratch directory, removed on drop.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("renderer-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `(width, height)` of an image or video, read with `ffprobe`.
pub fn dimensions(file: &Path) -> (u32, u32) {
    let out = ffprobe(file, "stream=width,height");
    let mut numbers = out.lines().map(|l| l.trim().parse::<u32>().unwrap());
    (numbers.next().unwrap(), numbers.next().unwrap())
}

pub fn ffprobe(file: &Path, entries: &str) -> String {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            entries,
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(file)
        .output()
        .expect("ffprobe on PATH");
    assert!(output.status.success(), "ffprobe failed");
    String::from_utf8(output.stdout).unwrap()
}

/// The `[r, g, b]` of a JPEG's middle pixel, decoded by `ffmpeg`.
pub fn middle_pixel(jpeg: &[u8]) -> [u8; 3] {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            "-",
            "-vf",
            "scale=1:1:flags=area",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("ffmpeg on PATH");
    child.stdin.take().unwrap().write_all(jpeg).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.stdout.len(), 3, "ffmpeg should output one rgb pixel");
    [out.stdout[0], out.stdout[1], out.stdout[2]]
}

/// The brightest luma (0-255) in the bottom `fraction` of a JPEG (or, with
/// `top`, in the rest), decoded by `ffmpeg`.
pub fn max_luma(jpeg: &[u8], bottom_fraction: f64, bottom: bool) -> u8 {
    use std::io::Write;
    use std::process::Stdio;
    let crop = if bottom {
        format!("crop=iw:ih*{bottom_fraction}:0:ih*(1-{bottom_fraction})")
    } else {
        format!("crop=iw:ih*(1-{bottom_fraction}):0:0")
    };
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i", "-", "-vf"])
        .arg(format!("{crop},format=gray"))
        .args(["-f", "rawvideo", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("ffmpeg on PATH");
    child.stdin.take().unwrap().write_all(jpeg).unwrap();
    let out = child.wait_with_output().unwrap();
    *out.stdout.iter().max().expect("ffmpeg decoded some pixels")
}
