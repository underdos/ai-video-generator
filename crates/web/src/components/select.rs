use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Options under a heading in a [`Select`] (`<optgroup>`), e.g. one voice
/// provider's voices. A disabled group shows only its heading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionGroup {
    pub label: String,
    /// `(value, label)` pairs, in order.
    pub options: Vec<(String, String)>,
    pub disabled: bool,
    /// The design node the group is drawn from, if the design draws it.
    pub pencil_id: Option<&'static str>,
    /// `(value, design node)` of the options the design draws.
    pub option_pencil_ids: Vec<(String, &'static str)>,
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
    /// The screen's node for this select, when the design names one;
    /// otherwise the component's `VAUvW`.
    #[prop(optional)]
    pencil_id: Option<&'static str>,
    /// The design node of the select's open menu, if the design draws it.
    #[prop(optional)]
    menu_pencil_id: Option<&'static str>,
) -> impl IntoView {
    let option = move |(option, text): (String, String), pencil_id: Option<&'static str>| {
        let this = option.clone();
        let selected = move || value.with(|v| *v == this);
        view! {
            <option
                value=option
                selected=selected
                data-pencil-id=pencil_id
                class="bg-[var(--surface)] text-[color:var(--text-primary)]"
            >
                {text}
            </option>
        }
    };
    view! {
        <div
            data-pencil-id=pencil_id.unwrap_or("VAUvW")
            class="flex w-full flex-col gap-[6px]"
        >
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
                    data-pencil-id=menu_pencil_id
                    disabled=disabled
                    on:change=move |ev| value.set(event_target_value(&ev))
                    class="h-full w-full min-w-0 appearance-none bg-transparent pl-[var(--space-3)] pr-[36px] outline-none text-[length:var(--text-body)] text-[color:var(--text-primary)] cursor-pointer disabled:cursor-not-allowed disabled:text-[color:var(--text-muted)]"
                >
                    {move || {
                        options
                            .get()
                            .into_iter()
                            .map(|pair| option(pair, None))
                            .collect_view()
                    }}
                    {move || {
                        groups
                            .get()
                            .into_iter()
                            .map(|group| {
                                let ids = group.option_pencil_ids;
                                let options = group
                                    .options
                                    .into_iter()
                                    .map(|pair| {
                                        let id = ids
                                            .iter()
                                            .find(|(value, _)| *value == pair.0)
                                            .map(|(_, id)| *id);
                                        option(pair, id)
                                    })
                                    .collect_view();
                                view! {
                                    <optgroup
                                        label=group.label
                                        disabled=group.disabled
                                        data-pencil-id=group.pencil_id
                                    >
                                        {options}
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
