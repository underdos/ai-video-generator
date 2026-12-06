use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Options under a heading in a [`Select`] (`<optgroup>`), e.g. one voice
/// provider's voices. A disabled group shows only its heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionGroup {
    pub label: String,
    /// `(value, label)` pairs, in order.
    pub options: Vec<(String, String)>,
    pub disabled: bool,
}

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
    /// Grouped options after `options`.
    #[prop(optional, into)]
    groups: Signal<Vec<OptionGroup>>,
) -> impl IntoView {
    let option = move |(option, text): (String, String)| {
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
    };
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
                    {move || options.get().into_iter().map(option).collect_view()}
                    {move || {
                        groups
                            .get()
                            .into_iter()
                            .map(|group| {
                                view! {
                                    <optgroup label=group.label disabled=group.disabled>
                                        {group.options.into_iter().map(option).collect_view()}
                                    </optgroup>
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
