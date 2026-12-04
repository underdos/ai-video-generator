use leptos::prelude::*;

/// pen.dev `hgMKi` · Toggle, states on/off: a switch.
#[component]
pub fn Toggle(
    checked: RwSignal<bool>,
    /// Id of the element that names the switch.
    #[prop(into)]
    labelled_by: String,
    /// Id of the element that describes the switch.
    #[prop(optional, into)]
    described_by: Option<String>,
) -> impl IntoView {
    let track = move || {
        if checked.get() {
            "flex h-[22px] w-[38px] shrink-0 cursor-pointer items-center justify-end p-[3px] rounded-[var(--radius-pill)] bg-[var(--accent)] border border-[color:var(--accent-hover)] shadow-[0_2px_12px_var(--accent-glow)]"
        } else {
            "flex h-[22px] w-[38px] shrink-0 cursor-pointer items-center justify-start p-[3px] rounded-[var(--radius-pill)] bg-[var(--surface-3)] border border-[color:var(--border-strong)]"
        }
    };
    let knob = move || {
        if checked.get() {
            "size-[16px] rounded-full bg-[var(--on-accent)]"
        } else {
            "size-[16px] rounded-full bg-[var(--text-muted)]"
        }
    };
    view! {
        <button
            data-pencil-id="hgMKi"
            type="button"
            role="switch"
            aria-checked=move || checked.get().to_string()
            aria-labelledby=labelled_by
            aria-describedby=described_by
            class=track
            on:click=move |_| checked.update(|on| *on = !*on)
        >
            <span class=knob></span>
        </button>
    }
}

/// pen.dev `wq3uo` · Toggle Row: a title and description beside a
/// [`Toggle`].
#[component]
pub fn ToggleRow(
    title: &'static str,
    #[prop(into)] description: String,
    checked: RwSignal<bool>,
    /// Prefix for the ids that tie the switch to its text; unique per page.
    id: &'static str,
) -> impl IntoView {
    let title_id = format!("{id}-title");
    let description_id = format!("{id}-description");
    view! {
        <div data-pencil-id="wq3uo" class="flex w-full items-center gap-[var(--space-4)] py-[var(--space-3)]">
            <div class="flex min-w-0 flex-1 flex-col gap-[2px]">
                <span
                    id=title_id.clone()
                    class="text-[14px] font-medium text-[color:var(--text-primary)]"
                >
                    {title}
                </span>
                <span
                    id=description_id.clone()
                    class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]"
                >
                    {description}
                </span>
            </div>
            <Toggle checked labelled_by=title_id described_by=description_id />
        </div>
    }
}
