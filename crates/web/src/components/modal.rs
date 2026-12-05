use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `xbtjG` · Modal: a dialog over a blurred overlay, with a header
/// (title, description, close link). Put [`ModalBody`] and [`ModalFooter`]
/// inside it.
#[component]
pub fn Modal(
    #[prop(into)] title: String,
    #[prop(into)] description: String,
    /// Where the close icon leads (the page under the modal).
    close_href: &'static str,
    /// Width of the panel in px (the design uses 520 and 560).
    #[prop(default = 520)]
    width: u32,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="fixed inset-0 z-50 flex items-center justify-center bg-[color-mix(in_srgb,var(--bg)_80%,transparent)] backdrop-blur-[6px] p-[var(--space-4)]">
            <div
                data-pencil-id="xbtjG"
                role="dialog"
                aria-modal="true"
                aria-labelledby="modal-title"
                style=format!("width: {width}px")
                class="flex max-h-full max-w-full flex-col overflow-hidden rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border-strong)] shadow-[0_24px_64px_color-mix(in_srgb,black_80%,transparent)]"
            >
                <div
                    data-pencil-id="fxsAa"
                    class="flex gap-[var(--space-3)] px-[var(--space-5)] py-[20px] bg-gradient-modal-header"
                >
                    <div class="flex flex-1 flex-col gap-[var(--space-1)]">
                        <h2
                            id="modal-title"
                            class="text-[length:18px] font-medium text-[color:var(--text-primary)]"
                        >
                            {title}
                        </h2>
                        <p class="text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                            {description}
                        </p>
                    </div>
                    <a
                        href=close_href
                        aria-label="Tutup"
                        class="flex h-fit text-[color:var(--text-muted)] hover:text-[color:var(--text-primary)]"
                    >
                        <Icon name=IconName::X size=18 />
                    </a>
                </div>
                {children()}
            </div>
        </div>
    }
}

/// The Modal's body slot (`kWpKL`).
#[component]
pub fn ModalBody(children: Children) -> impl IntoView {
    view! {
        <div
            data-pencil-id="kWpKL"
            class="flex flex-col gap-[var(--space-4)] overflow-y-auto px-[var(--space-5)] pt-[var(--space-2)] pb-[20px]"
        >
            {children()}
        </div>
    }
}

/// The Modal's footer (`txDQr`): actions aligned right.
#[component]
pub fn ModalFooter(children: Children) -> impl IntoView {
    view! {
        <div
            data-pencil-id="txDQr"
            class="flex items-center justify-end gap-[10px] px-[var(--space-5)] py-[14px] bg-[var(--bg-raised)] border-t border-[color:var(--border)]"
        >
            {children()}
        </div>
    }
}
