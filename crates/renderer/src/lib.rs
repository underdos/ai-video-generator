//! Renders a Coded Scene (one HTML file, ADR-0009) to an MP4, a preview, or
//! sample frames, in headless Chromium, offline.
//!
//! The renderer drives a pinned `chrome-headless-shell` over the Chrome
//! DevTools Protocol from Rust; there is no Node runtime. The binary comes
//! from `CHROME_BIN` ([`Renderer::from_env`]).
//!
//! # How a render works
//!
//! 1. Chromium starts with SwiftShader WebGL and a viewport of the target
//!    size, and every request is paused with CDP `Fetch`. Only the Scene's
//!    folder, `vendor/` ([`vendor`]), the folders in
//!    [`RenderRequest::allowed`] and the Scene Kit are served; everything
//!    else is aborted and listed in [`PageReport::blocked_requests`].
//! 2. The Scene is loaded and its `window.DURATION` read.
//! 3. For each frame, `seek(t)` runs and a JPEG screenshot is piped into
//!    `ffmpeg`'s stdin (libx264, yuv420p, 30 fps). No frame touches the disk.
//! 4. Chromium is killed when the render ends, however it ends. A render that
//!    takes longer than [`timeout_for`] its duration is killed too.
//!
//! One render runs at a time in the whole process, through a semaphore: a
//! second caller waits for its turn ([`VideoRender::waited`]).
//!
//! # Why not `chromiumoxide`
//!
//! The renderer needs about eight commands and four events, and has to answer
//! `Fetch.requestPaused` for every request while it awaits other commands.
//! A 100-line client over `tokio-tungstenite` (already a dependency) does
//! that, with nothing to learn about a large crate's handler model and one
//! less dependency tree to build and audit. See `cdp.rs`.

mod cdp;
mod chrome;
pub mod kit;
pub mod lint;
pub mod look;
mod serve;
pub mod templates;
pub mod vendor;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::Semaphore;
use tokio::time::timeout_at;

use cdp::{Cdp, CdpError, Event};
use chrome::Chrome;
pub use serve::{ASSETS_PREFIX, AllowedDir, SceneAsset};
use serve::{Files, ORIGIN, Served};

/// Frames per second of every render.
pub const FPS: u32 = 30;
/// The short side of a preview, in pixels.
pub const PREVIEW_SHORT_SIDE: u32 = 480;
/// Where in the Scene the sample frames are taken, as fractions of `DURATION`.
pub const SAMPLE_POINTS: [f64; 3] = [0.25, 0.5, 0.75];
/// The most distinct page errors kept.
const MAX_PAGE_ERRORS: usize = 20;
/// JPEG quality of each frame.
const JPEG_QUALITY: u32 = 92;

/// One render at a time across the worker (ADR-0009, Limits).
static RENDER_SLOT: Semaphore = Semaphore::const_new(1);

/// How long a Scene of `duration` may take before Chromium is killed: 20×
/// its duration plus 30 s.
pub fn timeout_for(duration: Duration) -> Duration {
    duration * 20 + Duration::from_secs(30)
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("CHROME_BIN is not set; point it at a chrome-headless-shell binary")]
    NoChrome,
    #[error("could not start Chromium: {0}")]
    Launch(String),
    #[error("the Scene did not render within {0:?}; Chromium was killed")]
    TimedOut(Duration),
    /// The page loaded but is not a Coded Scene: no `seek`, or no usable
    /// `DURATION`.
    #[error("not a Coded Scene: {0}")]
    SceneNotReady(String),
    #[error("a Scene's width and height must be even and at least 2 px, got {0}x{1}")]
    BadSize(u32, u32),
    #[error("Chromium: {0}")]
    Browser(String),
    #[error("ffmpeg failed: {0}")]
    Ffmpeg(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl From<CdpError> for RenderError {
    fn from(error: CdpError) -> Self {
        Self::Browser(error.to_string())
    }
}

/// What to render.
#[derive(Debug, Clone)]
pub struct RenderRequest {
    /// The Scene's HTML file; its folder is what the Scene may load.
    pub scene: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// More folders the Scene may read, such as the Scene Kit.
    pub allowed: Vec<AllowedDir>,
    /// The Niche's assets the Scene names, served at `/assets/<name>`. A
    /// request for any other asset is aborted.
    pub assets: Vec<SceneAsset>,
    /// Overrides [`timeout_for`] (tests use a short one).
    pub timeout: Option<Duration>,
    /// Told how a video render goes (see [`RenderEvent`]).
    pub progress: Option<Progress>,
}

/// How a video render goes, for a page that shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderEvent {
    /// Another render holds the one slot: this one waits for its turn.
    /// Sent once, before [`RenderEvent::Started`].
    Waiting,
    /// The slot is taken and the Scene is loaded; it has `frames` frames.
    Started { frames: u32 },
    /// `done` of `frames` frames are rendered.
    Frame { done: u32, frames: u32 },
}

/// A listener for [`RenderEvent`]s. It runs on the render's own task, so it
/// must not block.
#[derive(Clone)]
pub struct Progress(Arc<dyn Fn(RenderEvent) + Send + Sync>);

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Progress(..)")
    }
}

impl Progress {
    fn send(&self, event: RenderEvent) {
        (self.0)(event);
    }
}

impl RenderRequest {
    pub fn new(scene: impl Into<PathBuf>, width: u32, height: u32) -> Self {
        Self {
            scene: scene.into(),
            width,
            height,
            fps: FPS,
            allowed: Vec::new(),
            assets: Vec::new(),
            timeout: None,
            progress: None,
        }
    }

    /// Lets the Scene load `assets` (and no other Niche asset).
    #[must_use]
    pub fn with_assets(mut self, assets: Vec<SceneAsset>) -> Self {
        self.assets = assets;
        self
    }

    /// Reports the render's progress to `listener`.
    #[must_use]
    pub fn with_progress(mut self, listener: impl Fn(RenderEvent) + Send + Sync + 'static) -> Self {
        self.progress = Some(Progress(Arc::new(listener)));
        self
    }

    /// The same Scene at 480 px on the short side, with the same aspect ratio.
    pub fn preview_size(&self) -> (u32, u32) {
        let (short, long) = (self.width.min(self.height), self.width.max(self.height));
        let scaled_long =
            (f64::from(long) * f64::from(PREVIEW_SHORT_SIDE) / f64::from(short)).round() as u32;
        let scaled_long = scaled_long + scaled_long % 2;
        if self.width <= self.height {
            (PREVIEW_SHORT_SIDE, scaled_long)
        } else {
            (scaled_long, PREVIEW_SHORT_SIDE)
        }
    }
}

/// What went wrong inside the page, for the Quality Check.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageReport {
    /// Uncaught exceptions and `console.error` calls, each message once.
    pub page_errors: Vec<String>,
    /// URLs the Scene asked for that were not allowed (aborted), and files
    /// inside the sandbox that do not exist.
    pub blocked_requests: Vec<String>,
}

/// A rendered MP4.
#[derive(Debug, Clone)]
pub struct VideoRender {
    /// The Scene's `DURATION`.
    pub duration: Duration,
    pub frames: u32,
    /// Seconds spent rendering and encoding the frames per second of video:
    /// the number the 720 px fallback (ADR-0009) looks at. Starting Chromium
    /// and loading the page are not counted.
    pub render_ratio: f64,
    /// How long this render waited for the one render slot.
    pub waited: Duration,
    /// How long it then held the slot, launch to cleanup.
    pub elapsed: Duration,
    pub report: PageReport,
}

/// One screenshot of a Scene.
#[derive(Debug, Clone)]
pub struct SampleFrame {
    /// The moment in the Scene.
    pub at: Duration,
    pub jpeg: Vec<u8>,
}

/// Frames at [`SAMPLE_POINTS`] of the Scene.
#[derive(Debug, Clone)]
pub struct Samples {
    pub duration: Duration,
    pub frames: Vec<SampleFrame>,
    pub waited: Duration,
    pub elapsed: Duration,
    pub report: PageReport,
}

/// Renders Scenes with one Chromium binary.
#[derive(Debug, Clone)]
pub struct Renderer {
    chrome: PathBuf,
    ffmpeg: PathBuf,
}

impl Renderer {
    pub fn new(chrome: impl Into<PathBuf>) -> Self {
        Self {
            chrome: chrome.into(),
            ffmpeg: PathBuf::from("ffmpeg"),
        }
    }

    /// The binary named by `CHROME_BIN`.
    pub fn from_env() -> Result<Self, RenderError> {
        std::env::var_os("CHROME_BIN")
            .filter(|path| !path.is_empty())
            .map(Self::new)
            .ok_or(RenderError::NoChrome)
    }

    #[must_use]
    pub fn with_ffmpeg(mut self, ffmpeg: impl Into<PathBuf>) -> Self {
        self.ffmpeg = ffmpeg.into();
        self
    }

    /// Renders the whole Scene to an MP4 at the request's size. `out` appears
    /// only when the render is complete.
    pub async fn render(
        &self,
        request: &RenderRequest,
        out: &Path,
    ) -> Result<VideoRender, RenderError> {
        self.render_at(request, request.width, request.height, out)
            .await
    }

    /// Renders the whole Scene at 480 px on the short side (Telegram preview).
    pub async fn preview(
        &self,
        request: &RenderRequest,
        out: &Path,
    ) -> Result<VideoRender, RenderError> {
        let (width, height) = request.preview_size();
        self.render_at(request, width, height, out).await
    }

    /// Three screenshots at 25%, 50% and 75% of the Scene's duration, for the
    /// Quality Check.
    pub async fn samples(&self, request: &RenderRequest) -> Result<Samples, RenderError> {
        check_size(request.width, request.height)?;
        let (waited, _slot) = take_slot(None).await;
        let started = Instant::now();
        let session = Session::start(self, request, request.width, request.height).await?;
        let duration = session.duration;
        let mut frames = Vec::new();
        for point in SAMPLE_POINTS {
            let at = duration.mul_f64(point);
            session.seek(at).await?;
            frames.push(SampleFrame {
                at,
                jpeg: session.screenshot().await?,
            });
        }
        let report = session.finish().await;
        Ok(Samples {
            duration,
            frames,
            waited,
            elapsed: started.elapsed(),
            report,
        })
    }

    async fn render_at(
        &self,
        request: &RenderRequest,
        width: u32,
        height: u32,
        out: &Path,
    ) -> Result<VideoRender, RenderError> {
        check_size(width, height)?;
        let (waited, _slot) = take_slot(request.progress.as_ref()).await;
        let started = Instant::now();
        let mut session = Session::start(self, request, width, height).await?;
        let duration = session.duration;
        let frames = (duration.as_secs_f64() * f64::from(request.fps)).round() as u32;
        if let Some(progress) = &request.progress {
            progress.send(RenderEvent::Started { frames });
        }

        let partial = partial_path(out);
        let result = self
            .encode(
                &mut session,
                request.fps,
                frames,
                &partial,
                request.progress.as_ref(),
            )
            .await;
        let report = session.finish().await;
        match result {
            Ok(render_time) => {
                tokio::fs::rename(&partial, out).await?;
                Ok(VideoRender {
                    duration,
                    frames,
                    render_ratio: render_time.as_secs_f64() / duration.as_secs_f64(),
                    waited,
                    elapsed: started.elapsed(),
                    report,
                })
            }
            Err(error) => {
                let _ = tokio::fs::remove_file(&partial).await;
                Err(error)
            }
        }
    }

    /// Seeks and screenshots every frame into `ffmpeg`. Returns the time the
    /// loop took.
    async fn encode(
        &self,
        session: &mut Session,
        fps: u32,
        frames: u32,
        partial: &Path,
        progress: Option<&Progress>,
    ) -> Result<Duration, RenderError> {
        let mut ffmpeg = Command::new(&self.ffmpeg)
            .args(["-y", "-loglevel", "error", "-f", "image2pipe", "-framerate"])
            .arg(fps.to_string())
            .args(["-c:v", "mjpeg", "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "20"])
            .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"])
            .arg(partial)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| RenderError::Ffmpeg(format!("{}: {e}", self.ffmpeg.display())))?;
        let mut stdin = ffmpeg.stdin.take().expect("stdin is piped");
        let started = Instant::now();
        let mut failed = None;
        for frame in 0..frames {
            let at = Duration::from_secs_f64(f64::from(frame) / f64::from(fps));
            let jpeg = match async {
                session.seek(at).await?;
                session.screenshot().await
            }
            .await
            {
                Ok(jpeg) => jpeg,
                Err(error) => {
                    failed = Some(error);
                    break;
                }
            };
            if stdin.write_all(&jpeg).await.is_err() {
                // ffmpeg stopped reading; its stderr says why.
                break;
            }
            if let Some(progress) = progress {
                progress.send(RenderEvent::Frame {
                    done: frame + 1,
                    frames,
                });
            }
        }
        drop(stdin);
        if let Some(error) = failed {
            let _ = ffmpeg.kill().await;
            return Err(error);
        }
        let output = ffmpeg.wait_with_output().await?;
        if !output.status.success() {
            return Err(RenderError::Ffmpeg(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }
        Ok(started.elapsed())
    }
}

fn check_size(width: u32, height: u32) -> Result<(), RenderError> {
    if width < 2 || height < 2 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err(RenderError::BadSize(width, height));
    }
    Ok(())
}

async fn take_slot(
    progress: Option<&Progress>,
) -> (Duration, tokio::sync::SemaphorePermit<'static>) {
    let queued = Instant::now();
    if let Ok(permit) = RENDER_SLOT.try_acquire() {
        return (queued.elapsed(), permit);
    }
    if let Some(progress) = progress {
        progress.send(RenderEvent::Waiting);
    }
    let permit = RENDER_SLOT
        .acquire()
        .await
        .expect("the slot is never closed");
    (queued.elapsed(), permit)
}

fn partial_path(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .map_or_else(Default::default, |n| n.to_string_lossy());
    out.with_file_name(format!(".{name}.partial.mp4"))
}

/// One Chromium with one loaded Scene.
struct Session {
    chrome: Option<Chrome>,
    cdp: Cdp,
    cdp_session: String,
    report: Arc<Mutex<PageReport>>,
    events: tokio::task::JoinHandle<()>,
    duration: Duration,
    /// When the render is killed.
    deadline: tokio::time::Instant,
    limit: Duration,
}

impl Session {
    async fn start(
        renderer: &Renderer,
        request: &RenderRequest,
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError> {
        let scene_dir = request
            .scene
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let scene_name = request
            .scene
            .file_name()
            .ok_or_else(|| RenderError::SceneNotReady("the Scene path has no file name".into()))?
            .to_string_lossy()
            .into_owned();
        let files = Files::new(scene_dir, &request.allowed, &request.assets)?;

        // Until the Scene says how long it is, the budget is the fixed 30 s.
        let started = tokio::time::Instant::now();
        let first_limit = request.timeout.unwrap_or(Duration::from_secs(30));
        let deadline = started + first_limit;
        let mut session = timeout_at(
            deadline,
            Self::open(renderer, files, width, height, &scene_name),
        )
        .await
        .map_err(|_| RenderError::TimedOut(first_limit))??;
        session.limit = first_limit;
        session.deadline = deadline;

        let duration = session.guarded(session.read_duration()).await?;
        session.duration = duration;
        let limit = request.timeout.unwrap_or_else(|| timeout_for(duration));
        session.limit = limit;
        session.deadline = started + limit;
        Ok(session)
    }

    async fn open(
        renderer: &Renderer,
        files: Files,
        width: u32,
        height: u32,
        scene_name: &str,
    ) -> Result<Self, RenderError> {
        let (chrome, ws_url) = Chrome::launch(&renderer.chrome, width, height).await?;
        let (cdp, events) = Cdp::connect(&ws_url).await?;
        let target = cdp
            .call(None, "Target.createTarget", json!({ "url": "about:blank" }))
            .await?;
        let target_id = target["targetId"].as_str().unwrap_or_default();
        let attached = cdp
            .call(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target_id, "flatten": true }),
            )
            .await?;
        let cdp_session = attached["sessionId"]
            .as_str()
            .ok_or_else(|| RenderError::Browser("no session for the page".into()))?
            .to_string();

        let report = Arc::new(Mutex::new(PageReport::default()));
        let events = tokio::spawn(handle_events(
            events,
            cdp.clone(),
            cdp_session.clone(),
            Arc::new(files),
            report.clone(),
        ));
        let page = |method: &'static str, params: Value| {
            let cdp = cdp.clone();
            let session = cdp_session.clone();
            async move { cdp.call(Some(&session), method, params).await }
        };
        page("Page.enable", json!({})).await?;
        page("Runtime.enable", json!({})).await?;
        page(
            "Fetch.enable",
            json!({ "patterns": [{ "urlPattern": "*" }] }),
        )
        .await?;
        page(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false }),
        )
        .await?;
        page(
            "Page.navigate",
            json!({ "url": format!("{ORIGIN}/{scene_name}") }),
        )
        .await?;
        Ok(Self {
            chrome: Some(chrome),
            cdp,
            cdp_session,
            report,
            events,
            duration: Duration::ZERO,
            deadline: tokio::time::Instant::now(),
            limit: Duration::ZERO,
        })
    }

    /// Waits for the page to load and returns the Scene's `DURATION`.
    async fn read_duration(&self) -> Result<Duration, RenderError> {
        // `seek` exists once the page (modules included) has run; fonts are
        // waited for so the first frame is not drawn in a fallback face.
        let ready = r#"(async () => {
            if (document.readyState !== 'complete') {
                await new Promise((resolve) => addEventListener('load', resolve, { once: true }));
            }
            await document.fonts.ready;
            return { seek: typeof window.seek, duration: Number(window.DURATION) };
        })()"#;
        let state = self.evaluate(ready, true).await?;
        if state["seek"] != "function" {
            return Err(RenderError::SceneNotReady(
                "the page does not define window.seek".into(),
            ));
        }
        let seconds = state["duration"].as_f64().unwrap_or(f64::NAN);
        if !seconds.is_finite() || seconds <= 0.0 {
            return Err(RenderError::SceneNotReady(
                "window.DURATION is not a positive number of seconds".into(),
            ));
        }
        Ok(Duration::from_secs_f64(seconds))
    }

    /// Runs `window.seek(at)`. A throw is a page error, not a failed render.
    async fn seek(&self, at: Duration) -> Result<(), RenderError> {
        let expression = format!("window.seek({})", at.as_secs_f64());
        let value = self.guarded(self.evaluate_raw(&expression, false)).await?;
        if let Some(details) = value.get("exceptionDetails") {
            let message = exception_message(details);
            record_error(&self.report, message);
        }
        Ok(())
    }

    async fn screenshot(&self) -> Result<Vec<u8>, RenderError> {
        let shot = self
            .guarded(self.cdp.call(
                Some(&self.cdp_session),
                "Page.captureScreenshot",
                json!({ "format": "jpeg", "quality": JPEG_QUALITY }),
            ))
            .await?;
        base64::engine::general_purpose::STANDARD
            .decode(shot["data"].as_str().unwrap_or_default())
            .map_err(|e| RenderError::Browser(format!("bad screenshot data: {e}")))
    }

    async fn evaluate(&self, expression: &str, await_promise: bool) -> Result<Value, RenderError> {
        let value = self
            .guarded(self.evaluate_raw(expression, await_promise))
            .await?;
        if let Some(details) = value.get("exceptionDetails") {
            return Err(RenderError::SceneNotReady(exception_message(details)));
        }
        Ok(value["result"]["value"].clone())
    }

    async fn evaluate_raw(&self, expression: &str, await_promise: bool) -> Result<Value, CdpError> {
        self.cdp
            .call(
                Some(&self.cdp_session),
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": await_promise,
                }),
            )
            .await
    }

    /// Runs `work` until the render's deadline; at the deadline the caller
    /// gets `TimedOut` and the session is dropped, which kills Chromium.
    async fn guarded<T, E: Into<RenderError>>(
        &self,
        work: impl std::future::Future<Output = Result<T, E>>,
    ) -> Result<T, RenderError> {
        match timeout_at(self.deadline, work).await {
            Ok(result) => result.map_err(Into::into),
            Err(_) => Err(RenderError::TimedOut(self.limit)),
        }
    }

    /// Kills Chromium and returns what the page reported.
    async fn finish(mut self) -> PageReport {
        if let Some(chrome) = self.chrome.take() {
            chrome.kill().await;
        }
        self.events.abort();
        self.report.lock().unwrap().clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.events.abort();
    }
}

fn exception_message(details: &Value) -> String {
    details["exception"]["description"]
        .as_str()
        .or_else(|| details["text"].as_str())
        .unwrap_or("unknown error")
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

fn record_error(report: &Mutex<PageReport>, message: String) {
    let mut report = report.lock().unwrap();
    if report.page_errors.len() < MAX_PAGE_ERRORS && !report.page_errors.contains(&message) {
        report.page_errors.push(message);
    }
}

/// Answers every request the page makes and collects its errors, until the
/// connection closes.
async fn handle_events(
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    cdp: Cdp,
    session: String,
    files: Arc<Files>,
    report: Arc<Mutex<PageReport>>,
) {
    while let Some(event) = events.recv().await {
        if event.session_id.as_deref() != Some(session.as_str()) {
            continue;
        }
        match event.method.as_str() {
            "Fetch.requestPaused" => {
                let request_id = event.params["requestId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let url = event.params["request"]["url"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let answer = match files.resolve(&url).await {
                    Served::Body { body, content_type } => (
                        "Fetch.fulfillRequest",
                        json!({
                            "requestId": request_id,
                            "responseCode": 200,
                            "responseHeaders": [{ "name": "Content-Type", "value": content_type }],
                            "body": base64::engine::general_purpose::STANDARD.encode(body),
                        }),
                    ),
                    Served::Missing => {
                        note_blocked(&report, url);
                        (
                            "Fetch.fulfillRequest",
                            json!({ "requestId": request_id, "responseCode": 404 }),
                        )
                    }
                    Served::Blocked => {
                        note_blocked(&report, url);
                        (
                            "Fetch.failRequest",
                            json!({ "requestId": request_id, "errorReason": "BlockedByClient" }),
                        )
                    }
                };
                let _ = cdp.call(Some(&session), answer.0, answer.1).await;
            }
            "Runtime.exceptionThrown" => {
                record_error(
                    &report,
                    exception_message(&event.params["exceptionDetails"]),
                );
            }
            "Runtime.consoleAPICalled" if event.params["type"] == "error" => {
                let text = event.params["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|arg| {
                        arg["value"]
                            .as_str()
                            .or_else(|| arg["description"].as_str())
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                record_error(&report, format!("console.error: {text}"));
            }
            _ => {}
        }
    }
}

fn note_blocked(report: &Mutex<PageReport>, url: String) {
    let mut report = report.lock().unwrap();
    if !report.blocked_requests.contains(&url) {
        report.blocked_requests.push(url);
    }
}
