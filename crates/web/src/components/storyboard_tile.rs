use leptos::prelude::*;

use super::audio_player::AudioPlayer;
use super::icon::{Icon, IconName};
use crate::storyboard::TileView;

/// pen.dev `Vi6YX` · Storyboard Tile: one Scene's still with its number,
/// visual kind, and duration; its visual description; its voiced audio; and
/// *Ulangi* to make the still again. While the still is being made again
/// the still slot shows a spinner (the design's Scene 4 state).
#[component]
pub fn StoryboardTile(
    tile: TileView,
    /// `9:16` or `16:9`: the shape of the still.
    aspect_ratio: String,
    /// Asked to make this still again (the Scene id).
    on_regenerate: Callback<i64>,
    /// Off once the gate is passed.
    #[prop(into)]
    can_regenerate: Signal<bool>,
) -> impl IntoView {
    let shape = if aspect_ratio == "16:9" {
        "aspect-[16/9]"
    } else {
        "aspect-[9/16]"
    };
    let scene_id = tile.scene_id;
    let number = tile.number;
    let regenerating = tile.regenerating;
    let label = format!("S{number}");
    let still = if regenerating {
        view! {
            <div
                data-pencil-id="f7wxNo"
                role="status"
                class=format!(
                    "flex w-full flex-col items-center justify-center gap-[10px] rounded-[var(--radius-md)] border border-dashed border-[color:var(--border-strong)] bg-gradient-still-pending {shape}",
                )
            >
                <Icon
                    name=IconName::LoaderCircle
                    size=22
                    class="animate-spin text-[color:var(--accent-hover)]"
                />
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                    "Membuat ulang still…"
                </span>
                <span class="font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-muted)]">
                    {format!("Scene {number}")}
                </span>
            </div>
        }
        .into_any()
    } else {
        let image = tile.still_url.clone().map(|src| {
            view! {
                <img
                    src=src
                    alt=format!("Still Scene {number}")
                    class="absolute inset-0 size-full object-cover"
                />
            }
        });
        view! {
            <div
                data-pencil-id="f7wxNo"
                class=format!(
                    "relative flex w-full flex-col justify-between overflow-hidden p-[10px] rounded-[var(--radius-md)] border border-[color:var(--border-strong)] bg-gradient-image-placeholder {shape}",
                )
            >
                {image}
                <div class="relative flex w-full items-center justify-between">
                    <span class="px-[7px] py-[3px] rounded-[var(--radius-xs)] bg-[color-mix(in_srgb,black_67%,transparent)] font-[family-name:var(--font-mono)] text-[11px] font-semibold text-[color:var(--text-primary)]">
                        {label.clone()}
                    </span>
                    <span class="flex items-center gap-[4px] px-[8px] py-[3px] rounded-[var(--radius-pill)] bg-[color-mix(in_srgb,black_67%,transparent)] text-[10px] text-[color:var(--text-secondary)]">
                        <Icon name=IconName::Image size=11 />
                        {tile.kind.clone()}
                    </span>
                </div>
                <div class="relative flex w-full justify-end">
                    <span class="px-[7px] py-[3px] rounded-[var(--radius-xs)] bg-[color-mix(in_srgb,black_67%,transparent)] font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-primary)]">
                        {tile.duration.clone()}
                    </span>
                </div>
            </div>
        }
        .into_any()
    };
    let disabled = move || regenerating || !can_regenerate.get();
    view! {
        <article
            data-pencil-id="Vi6YX"
            aria-label=format!("Scene {number}")
            class="flex min-w-0 flex-col gap-[10px]"
        >
            {still}
            <p class="text-[length:var(--text-xs)] leading-[1.4] text-[color:var(--text-secondary)]">
                {tile.caption.clone()}
            </p>
            {tile
                .error
                .clone()
                .map(|error| {
                    view! {
                        <p
                            role="alert"
                            class="text-[length:var(--text-xs)] leading-[1.4] text-[color:var(--danger)]"
                        >
                            {format!("Gagal membuat ulang: {error}")}
                        </p>
                    }
                })}
            <AudioPlayer src=tile.audio_url.clone() label=format!("Putar suara Scene {number}") />
            <div class="flex w-full gap-[6px]">
                <button
                    type="button"
                    disabled=disabled
                    on:click=move |_| on_regenerate.run(scene_id)
                    class="flex flex-1 cursor-pointer items-center justify-center gap-[8px] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-40"
                >
                    <Icon name=IconName::RefreshCw size=14 />
                    "Ulangi"
                </button>
                // Switching the visual kind arrives with Motion Clips (Slice 4).
                <button
                    type="button"
                    disabled=true
                    aria-label=format!("Opsi lain Scene {number}")
                    class="flex size-[30px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)] disabled:cursor-not-allowed disabled:opacity-40"
                >
                    <Icon name=IconName::Ellipsis size=16 />
                </button>
            </div>
        </article>
    }
}
