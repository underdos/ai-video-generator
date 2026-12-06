use leptos::prelude::*;

use super::chip::Chip;
use super::icon::{Icon, IconName};

/// How long a delivery note may run, in characters (Studio cuts longer ones).
const DELIVERY_NOTE_MAX_CHARS: &str = "120";

/// pen.dev `CCkM8` · Line Row: who speaks, the Line's text, its delivery
/// note (slot `X5mQGO`), and how long it runs. While `editable`, the text
/// and the note can be edited in place; `on_change` runs when an edit is
/// committed (the field loses focus). Without `delivery` there is no note
/// slot; an empty note shows only while editable.
///
/// The Character chip shows `character_icon` (default: the Narrator's mic) and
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
    /// The Line's delivery note: how to say it.
    #[prop(optional)]
    delivery: Option<RwSignal<String>>,
) -> impl IntoView {
    let committed = move || {
        if let Some(on_change) = on_change {
            on_change.run(());
        }
    };
    let note = delivery.map(|delivery| {
        let shown = move || editable.get() || delivery.with(|note| !note.trim().is_empty());
        view! {
            <div
                data-pencil-id="X5mQGO"
                class="flex w-full items-start gap-[6px]"
                class:hidden=move || !shown()
            >
                <span class="shrink-0 pt-[3px] text-[color:var(--info)]">
                    <Icon name=IconName::MessageSquareQuote size=12 />
                </span>
                <textarea
                    data-pencil-id="lzaMM"
                    aria-label=move || format!("Catatan pembacaan {}", label.get())
                    rows="1"
                    maxlength=DELIVERY_NOTE_MAX_CHARS
                    placeholder="Catatan pembacaan: nada, penekanan, jeda"
                    readonly=move || !editable.get()
                    bind:value=delivery
                    on:change=move |_| committed()
                    class="field-sizing-content min-w-0 flex-1 resize-none rounded-[var(--radius-xs)] bg-transparent px-[var(--space-1)] outline-none text-[length:var(--text-xs)] italic leading-[1.45] text-[color:var(--text-muted)] placeholder:text-[color:var(--text-muted)] read-only:cursor-default not-read-only:hover:bg-[var(--surface-2)] not-read-only:focus:bg-[var(--surface-2)] not-read-only:focus:shadow-focus-ring"
                >
                    {delivery.get_untracked()}
                </textarea>
            </div>
        }
    });
    view! {
        <div data-pencil-id="CCkM8" class="flex w-full items-start gap-[var(--space-3)] py-[var(--space-2)]">
            <Chip label=character icon=character_icon.unwrap_or(IconName::Mic) accent />
            <div data-pencil-id="i926qM" class="flex min-w-0 flex-1 flex-col gap-[var(--space-1)]">
                // The text is also the element's content, so it renders without hydration.
                <textarea
                    aria-label=move || label.get()
                    rows="1"
                    readonly=move || !editable.get()
                    bind:value=text
                    on:change=move |_| committed()
                    class="field-sizing-content w-full resize-none rounded-[var(--radius-xs)] bg-transparent px-[var(--space-1)] outline-none text-[length:var(--text-body)] leading-[1.5] text-[color:var(--text-primary)] read-only:cursor-default not-read-only:hover:bg-[var(--surface-2)] not-read-only:focus:bg-[var(--surface-2)] not-read-only:focus:shadow-focus-ring"
                >
                    {text.get_untracked()}
                </textarea>
                {note}
            </div>
            <span class="shrink-0 pt-[3px] font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                {move || duration.get()}
            </span>
        </div>
    }
}
