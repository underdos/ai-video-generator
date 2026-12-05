use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `g4HP7C` · Character Card: a Recurring Character's Character
/// Reference thumbnail, name, role, and voice. A button that selects it;
/// `selected` gives it the accent outline (S3-01 `Tkbiv`).
#[component]
pub fn CharacterCard(
    #[prop(into)] name: String,
    #[prop(into)] role: String,
    /// `Suara: Ratna`.
    #[prop(into)]
    voice: String,
    /// The Character Reference's URL, if there is one.
    reference: Option<String>,
    #[prop(into)] selected: Signal<bool>,
) -> impl IntoView {
    let class = move || {
        if selected.get() {
            "flex w-full cursor-pointer items-center gap-[14px] p-[14px] text-left rounded-[var(--radius-lg)] bg-[var(--surface-2)] border border-[color:var(--accent)]"
        } else {
            "flex w-full cursor-pointer items-center gap-[14px] p-[14px] text-left rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)] hover:border-[color:var(--border-strong)]"
        }
    };
    let thumbnail = match reference {
        Some(src) => view! {
            <img
                data-pencil-id="mUI4C"
                src=src
                alt=""
                class="size-[64px] shrink-0 object-cover rounded-[var(--radius-md)] border border-[color:var(--accent-border)]"
            />
        }
        .into_any(),
        None => view! {
            <span
                data-pencil-id="mUI4C"
                class="size-[64px] shrink-0 rounded-[var(--radius-md)] bg-gradient-image-placeholder border border-[color:var(--accent-border)]"
            ></span>
        }
        .into_any(),
    };
    view! {
        <button
            type="button"
            data-pencil-id="g4HP7C"
            aria-pressed=move || selected.get().to_string()
            class=class
        >
            {thumbnail}
            <span data-pencil-id="FRZC4" class="flex min-w-0 flex-1 flex-col items-start gap-[var(--space-1)]">
                <span class="text-[15px] font-medium text-[color:var(--text-primary)]">{name}</span>
                <span class="line-clamp-2 text-[length:var(--text-xs)] text-[color:var(--text-muted)] empty:hidden">
                    {role}
                </span>
                <span
                    data-pencil-id="xVB1B"
                    class="flex items-center gap-[6px] px-[8px] py-[4px] rounded-[var(--radius-xs)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[length:var(--text-xs)] text-[color:var(--text-secondary)]"
                >
                    <Icon name=IconName::AudioLines size=12 />
                    {voice}
                </span>
            </span>
        </button>
    }
}
