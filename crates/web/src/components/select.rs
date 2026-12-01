use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `VAUvW` · Select: a label over a native `<select>` with the
/// design's chevron.
#[component]
pub fn Select(
    label: &'static str,
    /// Form field name, also used as the element id.
    name: &'static str,
    /// The selected option's value.
    value: RwSignal<String>,
    /// `(value, label)` pairs, in order.
    #[prop(into)]
    options: Signal<Vec<(String, String)>>,
    /// Shown but not usable, e.g. a setting whose slice has not landed.
    #[prop(optional, into)]
    disabled: Signal<bool>,
) -> impl IntoView {
    view! {
        <div data-pencil-id="VAUvW" class="flex w-full flex-col gap-[6px]">
            <label
                for=name
                class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
            >
                {label}
            </label>
            <div class="relative flex h-[40px] w-full items-center rounded-[var(--radius-sm)] bg-[var(--surface)] border border-[color:var(--border)] focus-within:border-[color:var(--accent)] focus-within:shadow-focus-ring">
                <select
                    id=name
                    name=name
                    disabled=disabled
                    on:change=move |ev| value.set(event_target_value(&ev))
                    class="h-full w-full min-w-0 appearance-none bg-transparent pl-[var(--space-3)] pr-[36px] outline-none text-[length:var(--text-body)] text-[color:var(--text-primary)] cursor-pointer disabled:cursor-not-allowed disabled:text-[color:var(--text-muted)]"
                >
                    {move || {
                        options
                            .get()
                            .into_iter()
                            .map(|(option, text)| {
                                let this = option.clone();
                                let selected = move || value.with(|v| *v == this);
                                view! {
                                    <option
                                        value=option
                                        selected=selected
                                        class="bg-[var(--surface)] text-[color:var(--text-primary)]"
                                    >
                                        {text}
                                    </option>
                                }
                            })
                            .collect_view()
                    }}
                </select>
                <Icon
                    name=IconName::ChevronDown
                    class="pointer-events-none absolute right-[var(--space-3)] text-[color:var(--text-muted)]"
                />
            </div>
        </div>
    }
}
