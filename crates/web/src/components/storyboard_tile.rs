use leptos::prelude::*;

use super::audio_player::AudioPlayer;
use super::icon::{Icon, IconName};
use crate::storyboard::{TileView, TileVisual};

/// pen.dev `Vi6YX` · Storyboard Tile: one Scene's still with its number,
/// visual kind (Motion Clip, Animated Still, or Downgraded), and duration;
/// its visual description and what its visual costs; its voiced audio;
/// *Jadikan Still* / *Jadikan Motion* to switch the visual kind (S4-01), and
/// *Ulangi* (the ellipsis button) to make the still again. While the still
/// is being made again the still slot shows a spinner (the design's Scene 4
/// state).
#[component]
pub fn StoryboardTile(
    tile: TileView,
    /// `9:16` or `16:9`: the shape of the still.
    aspect_ratio: String,
    /// Asked to make this still again (the Scene id).
    on_regenerate: Callback<i64>,
    /// Asked to switch the visual kind: (Scene id, to a Motion Clip).
    on_switch: Callback<(i64, bool)>,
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
                    {kind_badge(tile.visual, tile.kind.clone())}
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
    let to_motion = tile.visual != TileVisual::MotionClip;
    // Without a video model a Scene can only be an Animated Still.
    let can_switch = !to_motion || tile.motion_cost.is_some();
    let (switch_icon, switch_label, switch_title) = if to_motion {
        (
            IconName::Clapperboard,
            "Jadikan Motion",
            format!(
                "Jadikan Motion Clip · ~{}",
                tile.motion_cost.clone().unwrap_or_default()
            ),
        )
    } else {
        (
            IconName::Image,
            "Jadikan Still",
            "Jadikan Animated Still".to_owned(),
        )
    };
    let switch = can_switch.then(|| {
        view! {
            <button
                data-pencil-id="uefQ1"
                type="button"
                disabled=move || !can_regenerate.get()
                title=switch_title
                on:click=move |_| on_switch.run((scene_id, to_motion))
                class="flex flex-1 cursor-pointer items-center justify-center gap-[8px] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-40"
            >
                <Icon name=switch_icon size=14 />
                {switch_label}
            </button>
        }
    });
    view! {
        <article
            data-pencil-id="Vi6YX"
            aria-label=format!("Scene {number}")
            class="flex min-w-0 flex-col gap-[10px]"
        >
            {still}
            <p class="text-[length:var(--text-xs)] leading-[1.4] text-[color:var(--text-secondary)]">
                {format!("{} · {}", tile.caption, tile.cost)}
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
            <div data-pencil-id="O0Gdmx" class="flex w-full gap-[6px]">
                {switch}
                <button
                    type="button"
                    disabled=disabled
                    on:click=move |_| on_regenerate.run(scene_id)
                    aria-label=format!("Ulangi still Scene {number}")
                    title="Ulangi still"
                    class="flex size-[30px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-40"
                >
                    <Icon name=IconName::Ellipsis size=16 />
                </button>
            </div>
        </article>
    }
}

/// The kind badge on the still (`x7X72`): accent for a Motion Clip, warning
/// for a Downgraded Scene, muted for an Animated Still.
fn kind_badge(visual: TileVisual, label: String) -> impl IntoView {
    match visual {
        TileVisual::MotionClip => view! {
            <span
                data-pencil-id="x7X72"
                class="flex items-center gap-[4px] px-[8px] py-[3px] rounded-[var(--radius-pill)] bg-[var(--accent)] text-[10px] text-[color:var(--on-accent)]"
            >
                <Icon name=IconName::Clapperboard size=11 />
                {label}
            </span>
        }
        .into_any(),
        TileVisual::Downgraded => view! {
            <span
                data-pencil-id="x7X72"
                class="flex items-center gap-[4px] px-[8px] py-[3px] rounded-[var(--radius-pill)] bg-[color-mix(in_srgb,black_67%,transparent)] text-[10px] text-[color:var(--warning)]"
            >
                <Icon name=IconName::ArrowDown size=11 />
                {label}
            </span>
        }
        .into_any(),
        TileVisual::AnimatedStill => view! {
            <span
                data-pencil-id="x7X72"
                class="flex items-center gap-[4px] px-[8px] py-[3px] rounded-[var(--radius-pill)] bg-[color-mix(in_srgb,black_67%,transparent)] text-[10px] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Image size=11 />
                {label}
            </span>
        }
        .into_any(),
    }
}
