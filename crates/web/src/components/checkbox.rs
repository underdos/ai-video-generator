use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `c16YJO` · Checkbox, state checked/unchecked: a native checkbox
/// drawn as the design's 18 px box, with its label. `hide_label` keeps the
/// label for screen readers only (the card around it names the choice).
#[component]
pub fn Checkbox(
    /// Form field name, also used as the element id.
    name: &'static str,
    #[prop(into)] label: String,
    checked: RwSignal<bool>,
    #[prop(optional)] hide_label: bool,
    #[prop(optional, into)] disabled: Signal<bool>,
) -> impl IntoView {
    let label_class = if hide_label {
        "sr-only"
    } else {
        "text-[length:var(--text-body)] text-[color:var(--text-primary)]"
    };
    view! {
        <label
            data-pencil-id="c16YJO"
            for=name
            class="inline-flex cursor-pointer items-center gap-[var(--space-2)]"
        >
            <input
                id=name
                name=name
                type="checkbox"
                class="peer sr-only"
                prop:checked=move || checked.get()
                checked=checked.get_untracked()
                disabled=disabled
                on:change=move |ev| checked.set(event_target_checked(&ev))
            />
            <span
                aria-hidden="true"
                class=move || {
                    if checked.get() {
                        "flex size-[18px] shrink-0 items-center justify-center rounded-[5px] bg-[var(--accent)] border border-[color:var(--accent-hover)] text-[color:var(--on-accent)] peer-focus-visible:shadow-focus-ring"
                    } else {
                        "flex size-[18px] shrink-0 items-center justify-center rounded-[5px] bg-[var(--surface)] border border-[color:var(--border-strong)] text-transparent peer-focus-visible:shadow-focus-ring"
                    }
                }
            >
                <Icon name=IconName::Check size=12 />
            </span>
            <span class=label_class>{label}</span>
        </label>
    }
}
