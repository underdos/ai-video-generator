use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `nFIUT` · Empty State: an icon, a title, a description, and a
/// call to action (children).
#[component]
pub fn EmptyState(
    icon: IconName,
    title: &'static str,
    description: &'static str,
    /// The call to action.
    children: Children,
) -> impl IntoView {
    view! {
        <div
            data-pencil-id="nFIUT"
            class="flex w-[440px] max-w-full flex-col items-center gap-[14px] px-[var(--space-6)] py-[40px] rounded-[var(--radius-lg)] border border-dashed border-[color:var(--border-strong)] bg-gradient-empty-state"
        >
            <div
                data-pencil-id="GMRCq"
                class="flex size-[52px] items-center justify-center rounded-[var(--radius-md)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] shadow-[0_0_24px_var(--accent-glow)] text-[color:var(--accent-hover)]"
            >
                <Icon name=icon size=22 />
            </div>
            <h2 class="text-[length:var(--text-h3)] font-medium text-[color:var(--text-primary)]">{title}</h2>
            <p class="w-[320px] max-w-full text-center text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]">
                {description}
            </p>
            {children()}
        </div>
    }
}
