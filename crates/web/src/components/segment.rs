use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `nw8P1` · Segment, states active/default: one option of a
/// segmented control. A toggle button; `aria-pressed` follows `active`.
#[component]
pub fn Segment(
    #[prop(into)] label: String,
    #[prop(into)] active: Signal<bool>,
    on_select: Callback<()>,
    #[prop(optional)] icon: Option<IconName>,
    /// Shown but not selectable (e.g. a feature of a later slice).
    #[prop(optional)]
    disabled: bool,
) -> impl IntoView {
    let class = move || {
        if disabled {
            "inline-flex items-center gap-[6px] px-[14px] py-[7px] rounded-[var(--radius-pill)] border border-transparent text-[length:var(--text-sm)] font-medium text-[color:var(--text-muted)] cursor-not-allowed"
        } else if active.get() {
            "inline-flex items-center gap-[6px] px-[14px] py-[7px] rounded-[var(--radius-pill)] border border-[color:var(--accent-border)] bg-gradient-segment-active text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)] cursor-pointer"
        } else {
            "inline-flex items-center gap-[6px] px-[14px] py-[7px] rounded-[var(--radius-pill)] border border-transparent text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)] cursor-pointer"
        }
    };
    let icon_class = move || {
        if active.get() {
            "inline-flex text-[color:var(--text-primary)]"
        } else {
            "inline-flex text-[color:var(--text-muted)]"
        }
    };
    view! {
        <button
            data-pencil-id="nw8P1"
            type="button"
            aria-pressed=move || active.get().to_string()
            disabled=disabled
            class=class
            on:click=move |_| on_select.run(())
        >
            {icon
                .map(|name| {
                    view! {
                        <span class=icon_class>
                            <Icon name size=14 />
                        </span>
                    }
                })}
            {label}
        </button>
    }
}

/// pen.dev `C4IJn` · Segmented Control: a pill holding [`Segment`]s.
#[component]
pub fn SegmentedControl(
    /// Accessible name of the group.
    label: &'static str,
    children: Children,
) -> impl IntoView {
    view! {
        <div
            data-pencil-id="C4IJn"
            role="group"
            aria-label=label
            class="inline-flex items-center gap-[2px] p-[var(--space-1)] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border)]"
        >
            {children()}
        </div>
    }
}
