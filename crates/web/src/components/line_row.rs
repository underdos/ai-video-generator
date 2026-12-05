use leptos::prelude::*;

use super::chip::Chip;
use super::icon::IconName;

/// pen.dev `CCkM8` · Line Row: who speaks, the Line's text, and how long it
/// runs. While `editable`, the text can be edited in place; `on_change`
/// runs when an edit is committed (the field loses focus).
///
/// The speaker chip shows `character_icon` (default: the Narrator's mic) and
/// is tinted with the accent colour for a Recurring Character (`accent`).
#[component]
pub fn LineRow(
    #[prop(into)] character: String,
    #[prop(optional)] character_icon: Option<IconName>,
    #[prop(optional)] accent: bool,
    text: RwSignal<String>,
    #[prop(into)] duration: Signal<String>,
    /// Names the text field for assistive technology, e.g. `Line 2 Scene 1`.
    #[prop(into)]
    label: Signal<String>,
    #[prop(optional, into)] editable: Signal<bool>,
    #[prop(optional)] on_change: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <div data-pencil-id="CCkM8" class="flex w-full items-start gap-[var(--space-3)] py-[var(--space-2)]">
            <Chip label=character icon=character_icon.unwrap_or(IconName::Mic) accent />
            // The text is also the element's content, so it renders without hydration.
            <textarea
                aria-label=move || label.get()
                rows="1"
                readonly=move || !editable.get()
                bind:value=text
                on:change=move |_| {
                    if let Some(on_change) = on_change {
                        on_change.run(());
                    }
                }
                class="field-sizing-content min-w-0 flex-1 resize-none rounded-[var(--radius-xs)] bg-transparent px-[var(--space-1)] outline-none text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-primary)] read-only:cursor-default not-read-only:hover:bg-[var(--surface-2)] not-read-only:focus:bg-[var(--surface-2)] not-read-only:focus:shadow-focus-ring"
            >
                {text.get_untracked()}
            </textarea>
            <span class="shrink-0 pt-[3px] font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                {move || duration.get()}
            </span>
        </div>
    }
}
