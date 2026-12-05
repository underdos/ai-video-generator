use leptos::prelude::*;

use crate::components::TopBar;

#[component]
pub fn NotFound() -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(http::StatusCode::NOT_FOUND);
    }
    view! {
        <TopBar crumbs=vec!["404"] title="Halaman tidak ditemukan" />
        <main class="flex-1 p-[var(--space-6)] text-[color:var(--text-secondary)]">
            "Halaman ini belum ada."
        </main>
    }
}
