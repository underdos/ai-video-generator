use leptos::prelude::*;

use crate::components::{Icon, IconName, TopBar};
use crate::productions::NEW_PRODUCTION_PATH;

/// `/` · Produksi. The dashboard itself (S1-09 `IJKVE`) is built by its own
/// ticket; this is the shell's landing page.
#[component]
pub fn Productions() -> impl IntoView {
    view! {
        <TopBar crumbs=vec!["Produksi", "Semua"] title="Produksi">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
            <a
                href=NEW_PRODUCTION_PATH
                class="flex items-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]"
            >
                <Icon name=IconName::Plus />
                "Produksi Baru"
            </a>
        </TopBar>
        <main class="flex-1 overflow-y-auto p-[var(--space-6)]"></main>
    }
}
