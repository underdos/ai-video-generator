use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `gFyoC` · Toast: a success message with a close button. Place it
/// with a positioning wrapper (see [`ToastHost`]).
#[component]
pub fn Toast(#[prop(into)] message: String, on_close: Callback<()>) -> impl IntoView {
    view! {
        <div
            data-pencil-id="gFyoC"
            role="status"
            class="flex w-[340px] max-w-full items-center gap-[var(--space-3)] rounded-[var(--radius-md)] border border-[color:var(--border-strong)] bg-[var(--surface-2)] px-[14px] py-[var(--space-3)] shadow-[0_12px_32px_color-mix(in_srgb,var(--bg)_60%,transparent)]"
        >
            <Icon name=IconName::CircleCheck size=18 class="text-[color:var(--success)]" />
            <p class="min-w-0 flex-1 text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                {message}
            </p>
            <button
                type="button"
                aria-label="Tutup"
                class="cursor-pointer text-[color:var(--text-muted)]"
                on:click=move |_| on_close.run(())
            >
                <Icon name=IconName::X size=14 />
            </button>
        </div>
    }
}

/// How long a toast stays before it closes itself.
const TOAST_LIFETIME: std::time::Duration = std::time::Duration::from_secs(5);

/// Shows `message` as a [`Toast`] in the bottom-right corner while it holds
/// one, and clears it after a few seconds or on close.
#[component]
pub fn ToastHost(message: RwSignal<Option<String>>) -> impl IntoView {
    Effect::new(move |_| {
        if let Some(shown) = message.get() {
            set_timeout(
                move || {
                    if message.get_untracked().as_deref() == Some(shown.as_str()) {
                        message.set(None);
                    }
                },
                TOAST_LIFETIME,
            );
        }
    });
    let close = Callback::new(move |()| message.set(None));
    view! {
        <div aria-live="polite" class="fixed right-[var(--space-6)] bottom-[var(--space-6)] z-50">
            {move || {
                message.get().map(|text| view! { <Toast message=text on_close=close /> })
            }}
        </div>
    }
}
