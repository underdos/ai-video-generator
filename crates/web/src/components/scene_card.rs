use leptos::ev::KeyboardEvent;
use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `VCyoo` · Scene Card: the Scene's number, beat and title, where
/// it sits in the video, its visual description, and its Lines (children,
/// e.g. [`super::LineRow`]s).
///
/// While `editable`, the description can be edited in place (`on_change`
/// runs when an edit is committed) and the drag handle moves the Scene: the
/// page handles dragging; arrow keys on the handle call `on_move` with -1
/// or +1.
#[component]
pub fn SceneCard(
    #[prop(into)] number: Signal<usize>,
    #[prop(into)] title: String,
    #[prop(into)] timing: Signal<String>,
    description: RwSignal<String>,
    #[prop(optional, into)] editable: Signal<bool>,
    #[prop(optional, into)] highlighted: Signal<bool>,
    #[prop(optional)] on_change: Option<Callback<()>>,
    #[prop(optional)] on_move: Option<Callback<i32>>,
    children: Children,
) -> impl IntoView {
    let card_class = move || {
        if highlighted.get() {
            "flex w-full flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--accent)] shadow-[0_0_18px_var(--accent-glow)]"
        } else {
            "flex w-full flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        }
    };
    let heading = title.clone();
    view! {
        <article data-pencil-id="VCyoo" class=card_class>
            <div class="flex w-full items-center gap-[10px]">
                <span class="flex h-[28px] w-[28px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] font-semibold text-[color:var(--accent-hover)]">
                    {move || number.get()}
                </span>
                <h3 class="min-w-0 flex-1 text-[15px] font-medium text-[color:var(--text-primary)]">
                    {title}
                </h3>
                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {move || timing.get()}
                </span>
                <button
                    type="button"
                    data-pencil-id="BPl4T"
                    disabled=move || !editable.get()
                    aria-label=format!("Pindahkan Scene: {heading}")
                    title="Seret untuk memindahkan, atau pakai panah atas/bawah"
                    class="flex h-[28px] w-[28px] shrink-0 cursor-grab items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)] disabled:cursor-default disabled:opacity-40"
                    on:keydown=move |ev: KeyboardEvent| {
                        let step = match ev.key().as_str() {
                            "ArrowUp" => -1,
                            "ArrowDown" => 1,
                            _ => return,
                        };
                        ev.prevent_default();
                        if let Some(on_move) = on_move {
                            on_move.run(step);
                        }
                    }
                >
                    <Icon name=IconName::GripVertical size=16 />
                </button>
            </div>
            <div class="flex w-full items-start gap-[10px] p-[var(--space-3)] rounded-[var(--radius-sm)] bg-[var(--bg-raised)] border border-[color:var(--border)]">
                <Icon name=IconName::Image size=14 class="mt-[3px] shrink-0 text-[color:var(--text-muted)]" />
                <textarea
                    aria-label="Deskripsi visual"
                    rows="1"
                    readonly=move || !editable.get()
                    bind:value=description
                    on:change=move |_| {
                        if let Some(on_change) = on_change {
                            on_change.run(());
                        }
                    }
                    class="field-sizing-content min-w-0 flex-1 resize-none rounded-[var(--radius-xs)] bg-transparent outline-none text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)] read-only:cursor-default not-read-only:focus:text-[color:var(--text-primary)]"
                >
                    {description.get_untracked()}
                </textarea>
            </div>
            <div class="flex w-full flex-col">{children()}</div>
        </article>
    }
}
