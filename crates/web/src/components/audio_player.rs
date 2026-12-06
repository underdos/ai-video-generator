use leptos::html;
use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// Bar heights (px) of the design's waveform.
const BARS: [u32; 24] = [
    6, 10, 14, 8, 16, 12, 6, 10, 18, 14, 8, 12, 16, 10, 6, 12, 14, 8, 10, 6, 12, 16, 8, 10,
];

/// pen.dev `hE9BM` · Audio Player: a play/pause button, a waveform that
/// fills as the clip plays, and the time. Without `src` it is disabled.
#[component]
pub fn AudioPlayer(
    /// The clip's URL.
    #[prop(into)]
    src: Option<String>,
    /// Accessible name of the play button, e.g. `Putar contoh suara Budi`.
    #[prop(into)]
    label: String,
    /// Extra layout classes, e.g. a width.
    #[prop(optional)]
    class: &'static str,
    /// Fetch nothing before play: for a clip the server makes on first
    /// request (an Azure voice sample).
    #[prop(optional)]
    on_demand: bool,
) -> impl IntoView {
    let audio = NodeRef::<html::Audio>::new();
    let playing = RwSignal::new(false);
    let current = RwSignal::new(0.0_f64);
    let duration = RwSignal::new(None::<f64>);
    let has_src = src.is_some();

    let toggle = move |_| {
        let Some(audio) = audio.get_untracked() else {
            return;
        };
        if audio.paused() {
            let _ = audio.play();
        } else {
            let _ = audio.pause();
        }
    };
    let sync = move || {
        if let Some(audio) = audio.get_untracked() {
            current.set(audio.current_time());
            let length = audio.duration();
            duration.set((length.is_finite() && length > 0.0).then_some(length));
        }
    };
    let progress = move || match duration.get() {
        Some(length) => (current.get() / length).clamp(0.0, 1.0),
        None => 0.0,
    };
    let time = move || {
        let seconds = if playing.get() || current.get() > 0.0 {
            current.get()
        } else {
            duration.get().unwrap_or(0.0)
        };
        clock(seconds)
    };

    view! {
        <div
            data-pencil-id="hE9BM"
            class=format!(
                "flex h-[36px] shrink-0 items-center gap-[10px] px-[6px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border)] {class}",
            )
        >
            <audio
                node_ref=audio
                src=src
                preload=if on_demand { "none" } else { "metadata" }
                on:loadedmetadata=move |_| sync()
                on:timeupdate=move |_| sync()
                on:play=move |_| playing.set(true)
                on:pause=move |_| playing.set(false)
                on:ended=move |_| {
                    playing.set(false);
                    current.set(0.0);
                }
            ></audio>
            <button
                type="button"
                aria-label=label
                aria-pressed=move || playing.get().to_string()
                disabled=!has_src
                on:click=toggle
                class="flex size-[24px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-pill)] bg-[var(--accent)] text-[color:var(--on-accent)] disabled:cursor-not-allowed disabled:opacity-50"
            >
                {move || {
                    let name = if playing.get() { IconName::Pause } else { IconName::Play };
                    view! { <Icon name size=12 class="fill-current" /> }
                }}
            </button>
            <div aria-hidden="true" class="flex h-[20px] min-w-0 flex-1 items-center gap-[2px] overflow-hidden">
                {BARS
                    .iter()
                    .enumerate()
                    .map(|(index, height)| {
                        let played = move || {
                            (index as f64) < progress() * BARS.len() as f64
                        };
                        view! {
                            <span
                                class=move || {
                                    if played() {
                                        "w-[2px] shrink-0 rounded-[1px] bg-[var(--accent-hover)]"
                                    } else {
                                        "w-[2px] shrink-0 rounded-[1px] bg-[var(--border-strong)]"
                                    }
                                }
                                style=format!("height: {height}px")
                            ></span>
                        }
                    })
                    .collect_view()}
            </div>
            <span class="shrink-0 pr-[4px] font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-muted)]">
                {time}
            </span>
        </div>
    }
}

/// `0:08`, `1:15`.
fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}
