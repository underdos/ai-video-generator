//! Seam 3: a Coded Scene file goes in, an MP4 or sample frames come out, in
//! a real headless Chromium with no network (#76). Fixture Scenes are 1-2 s
//! at small sizes, because only one render runs at a time per machine.

mod common;

use std::time::Duration;

use common::{Scratch, dimensions, ffprobe, fixture, middle_pixel, renderer};
use renderer::{PageReport, RenderError, RenderRequest};

fn request(name: &str, width: u32, height: u32) -> RenderRequest {
    RenderRequest::new(fixture(name), width, height)
}

#[tokio::test]
async fn the_same_frame_is_byte_identical_across_two_runs() {
    let renderer = renderer();
    let first = renderer
        .samples(&request("three.html", 320, 180))
        .await
        .unwrap();
    let second = renderer
        .samples(&request("three.html", 320, 180))
        .await
        .unwrap();
    // Three.js, GSAP and the Inter font all load from the bundle, offline.
    assert_eq!(first.report, PageReport::default());
    assert_eq!(first.frames.len(), 3);
    for (a, b) in first.frames.iter().zip(&second.frames) {
        assert_eq!(a.jpeg, b.jpeg, "frame at {:?} differs between runs", a.at);
    }
    // The cube really moved between the samples, so the check is not trivial.
    assert_ne!(first.frames[0].jpeg, first.frames[1].jpeg);
}

#[tokio::test]
async fn a_request_to_an_outside_url_is_aborted_and_reported() {
    let result = renderer()
        .samples(&request("external.html", 160, 90))
        .await
        .unwrap();
    let blocked = &result.report.blocked_requests;
    assert!(
        blocked
            .iter()
            .any(|url| url.starts_with("https://example.com/steal")),
        "{blocked:?}"
    );
    assert!(
        blocked
            .iter()
            .any(|url| url.starts_with("http://203.0.113.7/pixel.png")),
        "{blocked:?}"
    );
    // The Scene's own page was served, so it was not reported.
    assert!(
        !blocked.iter().any(|url| url.contains("scene.local")),
        "{blocked:?}"
    );
}

#[tokio::test]
async fn an_infinite_loop_in_seek_is_killed_by_the_timeout() {
    let mut req = request("infinite.html", 160, 90);
    req.timeout = Some(Duration::from_secs(4));
    let started = std::time::Instant::now();
    let error = renderer().samples(&req).await.unwrap_err();
    assert!(matches!(error, RenderError::TimedOut(_)), "{error:?}");
    assert!(started.elapsed() < Duration::from_secs(15));
}

#[test]
fn the_timeout_is_twenty_times_the_duration_plus_thirty_seconds() {
    assert_eq!(
        renderer::timeout_for(Duration::from_secs(10)),
        Duration::from_secs(230)
    );
}

#[tokio::test]
async fn a_thrown_error_is_reported_as_a_page_error() {
    let scratch = Scratch::new();
    let result = renderer()
        .render(&request("throws.html", 160, 90), &scratch.path("out.mp4"))
        .await
        .unwrap();
    let errors = &result.report.page_errors;
    assert!(errors.iter().any(|e| e.contains("boom")), "{errors:?}");
    // The same error on every frame is listed once.
    assert_eq!(errors.len(), 1, "{errors:?}");
}

#[tokio::test]
async fn a_scene_without_seek_is_refused() {
    let error = renderer()
        .samples(&request("no_seek.html", 160, 90))
        .await
        .unwrap_err();
    assert!(matches!(error, RenderError::SceneNotReady(_)), "{error:?}");
}

#[tokio::test]
async fn the_mp4_has_the_right_duration_size_and_fps() {
    let scratch = Scratch::new();
    let out = scratch.path("scene.mp4");
    let result = renderer()
        .render(&request("color.html", 320, 180), &out)
        .await
        .unwrap();
    assert_eq!(result.duration, Duration::from_secs(2));
    assert_eq!(result.frames, 60);
    assert!(result.render_ratio > 0.0);
    assert_eq!(dimensions(&out), (320, 180));
    assert_eq!(ffprobe(&out, "stream=r_frame_rate").trim(), "30/1");
    let seconds: f64 = ffprobe(&out, "format=duration").trim().parse().unwrap();
    assert!((seconds - 2.0).abs() < 0.05, "duration {seconds}");
    // Nothing but the MP4 is left behind.
    assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 1);
}

#[tokio::test]
async fn the_preview_is_480p_on_the_short_side() {
    let scratch = Scratch::new();
    let out = scratch.path("preview.mp4");
    let result = renderer()
        .preview(&request("color.html", 1920, 1080), &out)
        .await
        .unwrap();
    assert_eq!(dimensions(&out), (854, 480));
    assert_eq!(result.frames, 60);
}

#[tokio::test]
async fn the_sample_frames_are_at_25_50_and_75_percent_of_the_duration() {
    let samples = renderer()
        .samples(&request("color.html", 320, 180))
        .await
        .unwrap();
    let times: Vec<Duration> = samples.frames.iter().map(|f| f.at).collect();
    assert_eq!(
        times,
        [
            Duration::from_millis(500),
            Duration::from_millis(1000),
            Duration::from_millis(1500)
        ]
    );
    // The red channel is t / 2 * 255 in the fixture: 64, 128, 191.
    for (frame, expected) in samples.frames.iter().zip([64i32, 128, 191]) {
        let red = i32::from(middle_pixel(&frame.jpeg)[0]);
        assert!((red - expected).abs() <= 8, "red {red} at {:?}", frame.at);
        let file = Scratch::new();
        std::fs::write(file.path("f.jpg"), &frame.jpeg).unwrap();
        assert_eq!(dimensions(&file.path("f.jpg")), (320, 180));
    }
}

#[tokio::test]
async fn a_second_render_waits_for_the_first() {
    let renderer = renderer();
    let req = request("color.html", 320, 180);
    let (a, b) = tokio::join!(renderer.samples(&req), renderer.samples(&req));
    let (a, b) = (a.unwrap(), b.unwrap());
    let (first, second) = if a.waited <= b.waited { (a, b) } else { (b, a) };
    // The second one could not start until the first one let go of the slot.
    // (Other tests in this binary use the same slot, so `waited` is not 0.)
    assert!(
        second.waited + Duration::from_millis(100) >= first.waited + first.elapsed.mul_f64(0.9),
        "waited {:?} and {:?}, first held the slot for {:?}",
        first.waited,
        second.waited,
        first.elapsed
    );
}

#[tokio::test]
async fn progress_reports_each_frame_and_a_render_that_has_to_wait() {
    use std::sync::{Arc, Mutex};

    use renderer::RenderEvent;

    let renderer = renderer();
    let scratch = Scratch::new();
    let events = |log: Arc<Mutex<Vec<RenderEvent>>>| {
        request("color.html", 160, 90).with_progress(move |event| log.lock().unwrap().push(event))
    };
    let (first, second) = (Arc::default(), Arc::default());
    let (request_a, request_b) = (events(Arc::clone(&first)), events(Arc::clone(&second)));
    let (out_a, out_b) = (scratch.path("a.mp4"), scratch.path("b.mp4"));
    let (a, b) = tokio::join!(
        renderer.render(&request_a, &out_a),
        renderer.render(&request_b, &out_b),
    );
    a.unwrap();
    b.unwrap();

    let (first, second) = (first.lock().unwrap(), second.lock().unwrap());
    // 2 s at 30 fps: every frame is reported, in order, ending at the last.
    for log in [&*first, &*second] {
        assert!(
            log.contains(&RenderEvent::Started { frames: 60 }),
            "{log:?}"
        );
        let frames: Vec<u32> = log
            .iter()
            .filter_map(|event| match event {
                RenderEvent::Frame { done, frames: 60 } => Some(*done),
                _ => None,
            })
            .collect();
        assert_eq!(frames, (1..=60).collect::<Vec<_>>());
    }
    // One of the two had to queue for the slot, and said so before starting.
    let waiting = |log: &Vec<RenderEvent>| log.first() == Some(&RenderEvent::Waiting);
    assert!(
        waiting(&first) || waiting(&second),
        "{first:?} / {second:?}"
    );
}

/// A solid green PNG, made by ffmpeg like the rest of the test media.
fn green_png(file: &std::path::Path) {
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=0x00ff00:s=16x16",
        ])
        .args(["-frames:v", "1", "-c:v", "png", "-f", "image2"])
        .arg(file)
        .status()
        .expect("ffmpeg on PATH");
    assert!(status.success());
}

#[tokio::test]
async fn a_scene_gets_the_niche_assets_it_names_and_a_request_for_another_is_aborted() {
    let scratch = Scratch::new();
    let html = scratch.path("scene.html");
    std::fs::copy(fixture("asset.html"), &html).unwrap();
    // Stored under the library's own file names, served under the asset name.
    std::fs::create_dir_all(scratch.path("niche")).unwrap();
    green_png(&scratch.path("niche/17.bin"));
    let request = RenderRequest::new(html, 160, 90).with_assets(vec![renderer::SceneAsset::new(
        "logo.png",
        scratch.path("niche/17.bin"),
    )]);

    let samples = renderer().samples(&request).await.unwrap();

    // The named asset is there: the frame is green, not black.
    let [r, g, b] = middle_pixel(&samples.frames[0].jpeg);
    assert!(g > 200 && r < 60 && b < 60, "rgb({r},{g},{b})");
    let blocked = &samples.report.blocked_requests;
    assert!(
        blocked.iter().any(|url| url.ends_with("/assets/other.png")),
        "{blocked:?}"
    );
    assert!(
        !blocked.iter().any(|url| url.contains("logo.png")),
        "{blocked:?}"
    );
}
