use leptos::prelude::*;

/// The colour of a [`StatTile`]'s note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StatTone {
    #[default]
    Muted,
    Warning,
    Success,
    /// A limit is reached: the value and the note in the danger colour
    /// (S4-05 `Yuevq`).
    Danger,
}

/// pen.dev `lS8P0` · Stat Tile: a label, a big value, and a note under it.
#[component]
pub fn StatTile(
    label: &'static str,
    #[prop(into)] value: String,
    #[prop(into)] meta: String,
    #[prop(optional)] tone: StatTone,
) -> impl IntoView {
    let meta_class = match tone {
        StatTone::Muted => "text-[length:var(--text-xs)] text-[color:var(--text-muted)]",
        StatTone::Warning => "text-[length:var(--text-xs)] text-[color:var(--warning)]",
        StatTone::Success => "text-[length:var(--text-xs)] text-[color:var(--success)]",
        StatTone::Danger => "text-[length:var(--text-xs)] text-[color:var(--danger)]",
    };
    let value_class = if tone == StatTone::Danger {
        "text-[28px] font-light leading-none text-[color:var(--danger)]"
    } else {
        "text-[28px] font-light leading-none text-[color:var(--text-primary)]"
    };
    view! {
        <section
            data-pencil-id="lS8P0"
            aria-label=label
            class="flex min-w-0 flex-1 flex-col gap-[6px] p-[var(--space-4)] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <h2 class="text-[length:var(--text-xs)] font-normal text-[color:var(--text-muted)]">{label}</h2>
            <p class=value_class>{value}</p>
            <p class=meta_class>{meta}</p>
        </section>
    }
}
