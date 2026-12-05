use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `NDD41` · Chip: a small tag, with or without a leading icon.
///
/// With `on_icon_click`, the icon becomes a button (e.g. an `X` that removes
/// the chip), named by `icon_label`. `accent` tints it with the accent
/// colour, e.g. a Recurring Character's name on a Line Row (S3-02 `TrwIz`).
#[component]
pub fn Chip(
    #[prop(into)] label: String,
    #[prop(optional)] icon: Option<IconName>,
    #[prop(optional)] on_icon_click: Option<Callback<()>>,
    #[prop(optional, into)] icon_label: String,
    #[prop(optional)] accent: bool,
) -> impl IntoView {
    let icon_color = if accent {
        "text-[color:var(--accent-hover)]"
    } else {
        "text-[color:var(--text-secondary)]"
    };
    let icon = match (icon, on_icon_click) {
        (None, _) => ().into_any(),
        (Some(icon), Some(on_click)) => view! {
            <button
                type="button"
                aria-label=icon_label
                class="flex cursor-pointer text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
                on:click=move |_| on_click.run(())
            >
                <Icon name=icon size=12 />
            </button>
        }
        .into_any(),
        (Some(icon), None) => view! { <Icon name=icon size=12 class=icon_color /> }.into_any(),
    };
    let class = if accent {
        "inline-flex items-center gap-[6px] px-[var(--space-2)] py-[var(--space-1)] rounded-[var(--radius-xs)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] text-[length:var(--text-xs)] text-[color:var(--accent-hover)]"
    } else {
        "inline-flex items-center gap-[6px] px-[var(--space-2)] py-[var(--space-1)] rounded-[var(--radius-xs)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[length:var(--text-xs)] text-[color:var(--text-secondary)]"
    };
    view! {
        <span data-pencil-id="NDD41" class=class>
            {icon}
            {label}
        </span>
    }
}
