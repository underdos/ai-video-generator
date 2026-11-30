use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `NaCvY` · Input, states default/focus/error.
///
/// Focus is styled with `focus-within`; the error state is on while `error`
/// holds a message, which then replaces the help text.
#[component]
pub fn Input(
    label: &'static str,
    /// Form field name, also used as the element id.
    name: &'static str,
    value: RwSignal<String>,
    #[prop(default = "text")] input_type: &'static str,
    #[prop(optional)] autocomplete: &'static str,
    #[prop(optional)] autofocus: bool,
    #[prop(optional)] help: Option<&'static str>,
    #[prop(optional, into)] error: Signal<Option<String>>,
) -> impl IntoView {
    let help_id = format!("{name}-help");
    let has_error = move || error.with(Option::is_some);
    let field_class = move || {
        if has_error() {
            "flex h-[40px] w-full items-center gap-[var(--space-2)] px-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--danger)]"
        } else {
            "flex h-[40px] w-full items-center gap-[var(--space-2)] px-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--border)] focus-within:border-[color:var(--accent)] focus-within:shadow-focus-ring"
        }
    };
    let help_text = move || error.get().or_else(|| help.map(str::to_owned));
    view! {
        <div data-pencil-id="NaCvY" class="flex w-full flex-col gap-[6px]">
            <label
                for=name
                class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
            >
                {label}
            </label>
            <div class=field_class>
                <input
                    id=name
                    name=name
                    type=input_type
                    autocomplete=autocomplete
                    autofocus=autofocus
                    aria-invalid=move || has_error().to_string()
                    aria-describedby=help_id.clone()
                    bind:value=value
                    class="h-full min-w-0 flex-1 bg-transparent outline-none text-[length:var(--text-body)] text-[color:var(--text-primary)] placeholder:text-[color:var(--text-muted)]"
                />
                {move || {
                    has_error()
                        .then(|| {
                            view! {
                                <Icon
                                    name=IconName::CircleAlert
                                    class="text-[color:var(--danger)]"
                                />
                            }
                        })
                }}
            </div>
            // Without help or error text the line is hidden, so it adds no gap.
            <p
                id=help_id
                class=move || {
                    if has_error() {
                        "text-[length:var(--text-xs)] text-[color:var(--danger)]"
                    } else {
                        "text-[length:var(--text-xs)] text-[color:var(--text-muted)] empty:hidden"
                    }
                }
            >
                {help_text}
            </p>
        </div>
    }
}
