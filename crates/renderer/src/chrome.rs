//! Starting and stopping the `chrome-headless-shell` process.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

use crate::RenderError;

/// A running browser. Dropping it kills the process and removes its profile.
pub(crate) struct Chrome {
    child: Child,
    profile: PathBuf,
}

impl Chrome {
    /// Starts `binary` with software WebGL (SwiftShader) and a window of
    /// `width` × `height`, and returns it with its browser DevTools URL.
    pub(crate) async fn launch(
        binary: &Path,
        width: u32,
        height: u32,
    ) -> Result<(Self, String), RenderError> {
        let profile =
            std::env::temp_dir().join(format!("renderer-chrome-{}", uuid::Uuid::new_v4()));
        let mut command = Command::new(binary);
        command
            .args([
                "--remote-debugging-port=0",
                // Chromium's own sandbox needs user namespaces, which a
                // container may not grant. The page is isolated by request
                // interception and a process that is killed when it is done.
                "--no-sandbox",
                "--disable-dev-shm-usage",
                "--use-gl=angle",
                "--use-angle=swiftshader",
                "--enable-unsafe-swiftshader",
                "--ignore-gpu-blocklist",
                "--hide-scrollbars",
                "--mute-audio",
                "--force-device-scale-factor=1",
                "--disable-extensions",
                "--disable-background-networking",
                // Nothing resolves: a request that slipped past `Fetch`
                // would still find no host.
                "--host-resolver-rules=MAP * ~NOTFOUND",
            ])
            .arg(format!("--window-size={width},{height}"))
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command
            .spawn()
            .map_err(|e| RenderError::Launch(format!("{}: {e}", binary.display())))?;
        let chrome_stderr = child.stderr.take().expect("stderr is piped");
        let mut lines = BufReader::new(chrome_stderr).lines();
        let chrome = Self { child, profile };

        let url = tokio::time::timeout(Duration::from_secs(20), async {
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(url) = line.split("DevTools listening on ").nth(1) {
                    return Some(url.trim().to_string());
                }
            }
            None
        })
        .await
        .ok()
        .flatten()
        .ok_or_else(|| RenderError::Launch("Chromium did not report a DevTools address".into()))?;
        // Keep draining stderr so Chromium never blocks on a full pipe.
        tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
        Ok((chrome, url))
    }

    /// Kills the process and waits for it.
    pub(crate) async fn kill(mut self) {
        let _ = self.child.kill().await;
    }
}

impl Drop for Chrome {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}
