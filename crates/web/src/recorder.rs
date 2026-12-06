//! Recording a take in the browser (spec #41, US 20, 21): the microphone
//! through `MediaRecorder`, and uploading a take (recorded or chosen as a
//! file) to the Recording Gate's take route. Works in desktop Chrome and
//! on phones over HTTPS; browsers only offer the microphone to secure
//! pages.

/// Why the microphone could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MicError {
    /// The Operator (or the browser's site settings) refused the
    /// microphone.
    Denied,
    /// There is no microphone.
    NotFound,
    /// The page cannot record: not served over HTTPS, or the browser has
    /// no `MediaRecorder`.
    Unsupported,
    Other(String),
}

impl MicError {
    /// What the Operator is told.
    pub fn message(&self) -> String {
        match self {
            MicError::Denied => "Izin mikrofon ditolak. Buka pengaturan situs di browser, \
                                 izinkan Mikrofon, lalu tekan rekam lagi."
                .into(),
            MicError::NotFound => {
                "Tidak ada mikrofon yang terdeteksi. Sambungkan mikrofon, lalu coba lagi.".into()
            }
            MicError::Unsupported => "Browser ini tidak bisa merekam di halaman ini. Perekaman \
                                      butuh HTTPS dan browser yang mendukung MediaRecorder. \
                                      Anda tetap bisa upload file."
                .into(),
            MicError::Other(reason) => format!("Mikrofon tidak bisa dipakai: {reason}"),
        }
    }

    /// The error for a `getUserMedia` refusal named `name` (a DOMException
    /// name).
    pub fn from_dom_name(name: &str, message: &str) -> Self {
        match name {
            "NotAllowedError" | "PermissionDeniedError" | "SecurityError" => MicError::Denied,
            "NotFoundError" | "DevicesNotFoundError" | "OverconstrainedError" => MicError::NotFound,
            "NotSupportedError" | "TypeError" => MicError::Unsupported,
            _ => MicError::Other(message.to_owned()),
        }
    }
}

/// The container types tried in order: Chrome and Firefox record WebM,
/// Safari (iPhone) records MP4.
#[cfg(feature = "hydrate")]
const MIME_TYPES: [&str; 4] = [
    "audio/webm;codecs=opus",
    "audio/webm",
    "audio/mp4",
    "audio/ogg;codecs=opus",
];

#[cfg(feature = "hydrate")]
pub use browser::{Recording, upload};

#[cfg(feature = "hydrate")]
mod browser {
    use std::cell::RefCell;
    use std::rc::Rc;

    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Blob, BlobEvent, BlobPropertyBag, FormData, MediaRecorder, MediaRecorderOptions,
        MediaStream, MediaStreamConstraints, RequestInit, Response,
    };

    use super::{MIME_TYPES, MicError};
    use crate::recording_gate::{TAKE_FIELD, TakeOutcome};

    /// A take being recorded from the microphone.
    pub struct Recording {
        recorder: MediaRecorder,
        stream: MediaStream,
        chunks: Rc<RefCell<Vec<Blob>>>,
        _on_data: Closure<dyn FnMut(BlobEvent)>,
    }

    impl Recording {
        /// Asks for the microphone and starts recording.
        pub async fn start() -> Result<Recording, MicError> {
            let window = web_sys::window().ok_or(MicError::Unsupported)?;
            // Only secure pages (HTTPS, localhost) get `mediaDevices`.
            let devices = js_sys::Reflect::get(&window.navigator(), &"mediaDevices".into())
                .ok()
                .filter(|devices| !devices.is_undefined() && !devices.is_null())
                .ok_or(MicError::Unsupported)?;
            let devices: web_sys::MediaDevices = devices.unchecked_into();
            let has_recorder =
                js_sys::Reflect::has(&window, &"MediaRecorder".into()).unwrap_or(false);
            if !has_recorder {
                return Err(MicError::Unsupported);
            }
            let constraints = MediaStreamConstraints::new();
            constraints.set_audio(&JsValue::TRUE);
            let asked = devices
                .get_user_media_with_constraints(&constraints)
                .map_err(dom_error)?;
            let stream: MediaStream = JsFuture::from(asked)
                .await
                .map_err(dom_error)?
                .unchecked_into();
            let options = MediaRecorderOptions::new();
            if let Some(mime) = MIME_TYPES
                .into_iter()
                .find(|mime| MediaRecorder::is_type_supported(mime))
            {
                options.set_mime_type(mime);
            }
            let recorder =
                MediaRecorder::new_with_media_stream_and_media_recorder_options(&stream, &options)
                    .map_err(dom_error)?;
            let chunks = Rc::new(RefCell::new(Vec::new()));
            let collected = chunks.clone();
            let on_data = Closure::<dyn FnMut(BlobEvent)>::new(move |event: BlobEvent| {
                if let Some(data) = event.data().filter(|data| data.size() > 0.0) {
                    collected.borrow_mut().push(data);
                }
            });
            recorder.set_ondataavailable(Some(on_data.as_ref().unchecked_ref()));
            recorder.start().map_err(dom_error)?;
            Ok(Recording {
                recorder,
                stream,
                chunks,
                _on_data: on_data,
            })
        }

        /// Stops recording, releases the microphone, and returns the take.
        pub async fn stop(self) -> Result<Blob, MicError> {
            let recorder = self.recorder.clone();
            let stopped = js_sys::Promise::new(&mut |resolve, _reject| {
                recorder.set_onstop(Some(&resolve));
            });
            self.recorder.stop().map_err(dom_error)?;
            let _ = JsFuture::from(stopped).await;
            self.recorder.set_onstop(None);
            self.recorder.set_ondataavailable(None);
            for track in self.stream.get_tracks().iter() {
                track.unchecked_into::<web_sys::MediaStreamTrack>().stop();
            }
            let parts = js_sys::Array::new();
            for chunk in self.chunks.borrow().iter() {
                parts.push(chunk);
            }
            let properties = BlobPropertyBag::new();
            properties.set_type(&self.recorder.mime_type());
            Blob::new_with_blob_sequence_and_options(&parts, &properties).map_err(dom_error)
        }

        /// Stops recording and throws the take away.
        pub fn cancel(self) {
            let _ = self.recorder.stop();
            for track in self.stream.get_tracks().iter() {
                track.unchecked_into::<web_sys::MediaStreamTrack>().stop();
            }
        }
    }

    /// Uploads `take` (named `file_name`) to `url`, the take route.
    pub async fn upload(url: &str, take: &Blob, file_name: &str) -> TakeOutcome {
        match try_upload(url, take, file_name).await {
            Ok(outcome) => outcome,
            Err(_) => TakeOutcome::Failed,
        }
    }

    async fn try_upload(url: &str, take: &Blob, file_name: &str) -> Result<TakeOutcome, JsValue> {
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
        let form = FormData::new()?;
        form.append_with_blob_and_filename(TAKE_FIELD, take, file_name)?;
        let init = RequestInit::new();
        init.set_method("POST");
        init.set_body(&form);
        let response: Response = JsFuture::from(window.fetch_with_str_and_init(url, &init))
            .await?
            .unchecked_into();
        if response.status() == 413 {
            return Ok(TakeOutcome::TooLarge);
        }
        let text = JsFuture::from(response.text()?).await?;
        let text = text.as_string().unwrap_or_default();
        Ok(serde_json::from_str(&text).unwrap_or(TakeOutcome::Failed))
    }

    fn dom_error(error: JsValue) -> MicError {
        let name = js_sys::Reflect::get(&error, &"name".into())
            .ok()
            .and_then(|name| name.as_string())
            .unwrap_or_default();
        let message = js_sys::Reflect::get(&error, &"message".into())
            .ok()
            .and_then(|message| message.as_string())
            .unwrap_or_default();
        MicError::from_dom_name(&name, &message)
    }
}

#[cfg(test)]
mod tests {
    use super::MicError;

    #[test]
    fn a_refused_microphone_has_its_own_message() {
        let denied = MicError::from_dom_name("NotAllowedError", "Permission denied");
        assert_eq!(denied, MicError::Denied);
        assert!(denied.message().contains("Izin mikrofon ditolak"));
        assert_eq!(
            MicError::from_dom_name("NotFoundError", "Requested device not found"),
            MicError::NotFound
        );
        assert_ne!(denied.message(), MicError::NotFound.message());
    }
}
