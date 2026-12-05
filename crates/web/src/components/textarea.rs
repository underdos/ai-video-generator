use leptos::prelude::*;

/// pen.dev `WtD56` · Textarea: a label over a 96 px multi-line field. The
/// error state is on while `error` holds a message.
#[component]
pub fn Textarea(
    label: &'static str,
    /// Form field name, also used as the element id.
    name: &'static str,
    value: RwSignal<String>,
    #[prop(optional)] placeholder: &'static str,
    #[prop(optional, into)] error: Signal<Option<String>>,
) -> impl IntoView {
    let help_id = format!("{name}-help");
    let has_error = move || error.with(Option::is_some);
    let field_class = move || {
        if has_error() {
            "h-[96px] w-full resize-y p-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--danger)] outline-none text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-primary)] placeholder:text-[color:var(--text-muted)]"
        } else {
            "h-[96px] w-full resize-y p-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--border)] outline-none focus:border-[color:var(--accent)] focus:shadow-focus-ring text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-primary)] placeholder:text-[color:var(--text-muted)]"
        }
    };
    view! {
        <div data-pencil-id="WtD56" class="flex w-full flex-col gap-[6px]">
            <label
                for=name
                class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
            >
                {label}
            </label>
            // The text is also the element's content, so it renders without hydration.
            <textarea
                id=name
                name=name
                placeholder=placeholder
                aria-invalid=move || has_error().to_string()
                aria-describedby=help_id.clone()
                bind:value=value
                class=field_class
            >
                {value.get_untracked()}
            </textarea>
            <p
                id=help_id
                class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden"
            >
                {move || error.get()}
            </p>
        </div>
    }
}
