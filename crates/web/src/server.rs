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

/// Indonesian short month names, January first.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

/// `Des` for December.
pub(crate) fn short_month(month: time::Month) -> &'static str {
    MONTHS[usize::from(u8::from(month)) - 1]
}

/// `6 Des`: `at`'s day and short month, as given.
pub(crate) fn day_month(at: time::OffsetDateTime) -> String {
    format!("{} {}", at.day(), short_month(at.month()))
}

/// `6 Des 2026`: the day `at` falls on in WIB.
pub(crate) fn wib_date(at: time::OffsetDateTime) -> String {
    let day = at.to_offset(studio::SCHEDULE_OFFSET);
    format!("{} {}", day_month(day), day.year())
}
