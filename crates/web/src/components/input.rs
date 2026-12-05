use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `NaCvY` · Input, states default/focus/error.
///
/// Focus is styled with `focus-within`; the error state is on while `error`
/// holds a message, which then replaces the help text.
#[component]
pub fn Input(
    label: &'static str,
    /// Form field name, also the element id unless `id` is given.
    name: &'static str,
    value: RwSignal<String>,
    /// Element id, when several fields on a page share a `name`.
    #[prop(optional)]
    id: Option<&'static str>,
    #[prop(optional)] placeholder: &'static str,
    /// Keeps the label for screen readers only (the design hides it).
    #[prop(optional)]
    hide_label: bool,
    #[prop(default = "text")] input_type: &'static str,
    #[prop(optional)] autocomplete: &'static str,
    #[prop(optional)] autofocus: bool,
    #[prop(optional)] help: Option<&'static str>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    /// State `disabled`: shown at half opacity and not editable.
    #[prop(optional)]
    disabled: bool,
) -> impl IntoView {
    let id = id.unwrap_or(name);
    let help_id = format!("{id}-help");
    let label_class = if hide_label {
        "sr-only"
    } else {
        "text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
    };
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
        <div
            data-pencil-id="NaCvY"
            class=if disabled {
                "flex w-full flex-col gap-[6px] opacity-50"
            } else {
                "flex w-full flex-col gap-[6px]"
            }
        >
            <label for=id class=label_class>
                {label}
            </label>
            <div class=field_class>
                <input
                    id=id
                    name=name
                    type=input_type
                    placeholder=placeholder
                    autocomplete=autocomplete
                    autofocus=autofocus
                    disabled=disabled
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
