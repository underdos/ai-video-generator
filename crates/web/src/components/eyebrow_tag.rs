use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `imTes` · Eyebrow Tag: a small accent pill above a heading.
#[component]
pub fn EyebrowTag(icon: IconName, #[prop(into)] label: String) -> impl IntoView {
    view! {
        <span
            data-pencil-id="imTes"
            class="inline-flex w-fit items-center gap-[6px] px-[12px] py-[5px] rounded-[var(--radius-pill)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] text-[length:var(--text-xs)] text-[color:var(--text-primary)]"
        >
            <Icon name=icon size=12 class="text-[color:var(--accent-hover)]" />
            {label}
        </span>
    }
}
