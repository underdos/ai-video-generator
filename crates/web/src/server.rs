//! What every server function needs: Studio, and the reply to an error
//! the Operator cannot act on.

use leptos::prelude::*;

/// The Studio the app provides to server functions.
pub(crate) fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

/// Logs `error` and answers with a generic server error.
pub(crate) fn internal(error: impl std::fmt::Display) -> ServerFnError {
    tracing::error!(%error, "server function failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}
