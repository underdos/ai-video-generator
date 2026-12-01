use leptos::prelude::*;

/// pen.dev `wq3uo` · Toggle Row: a title and description with a Toggle
/// (`hgMKi`, on/off) on the right. The toggle is a `role="switch"` button.
#[component]
pub fn ToggleRow(
    #[prop(into)] title: String,
    #[prop(into)] description: String,
    /// Element id of the switch; the title labels it.
    id: &'static str,
    checked: RwSignal<bool>,
) -> impl IntoView {
    let label_id = format!("{id}-label");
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
        <div data-pencil-id="wq3uo" class="flex w-full items-center gap-[var(--space-4)] py-[var(--space-3)]">
            <div class="flex flex-1 flex-col gap-[2px]">
                <span
                    id=label_id.clone()
                    class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                >
                    {title}
                </span>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {description}
                </span>
            </div>
            <button
                data-pencil-id="hgMKi"
                id=id
                type="button"
                role="switch"
                aria-labelledby=label_id
                aria-checked=move || checked.get().to_string()
                class=track
                on:click=move |_| checked.update(|on| *on = !*on)
            >
                <span class=knob></span>
            </button>
        </div>
    }
}
