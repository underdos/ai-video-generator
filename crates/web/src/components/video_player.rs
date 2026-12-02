use leptos::html;
use leptos::prelude::*;

use super::icon::{Icon, IconName};

/// pen.dev `eCuax` · Video Player: the video on black, and a control bar
/// with play/pause, a track that fills as it plays (click to seek), and
/// the time.
#[component]
pub fn VideoPlayer(
    /// The video's URL.
    #[prop(into)]
    src: String,
    /// Shown before it plays, e.g. the chosen thumbnail.
    poster: Option<String>,
    /// Accessible name of the play button, e.g. `Putar Final Video`.
    #[prop(into)]
    label: String,
    /// The screen's aspect class, e.g. `aspect-[9/16]`.
    aspect: &'static str,
    /// Extra layout classes, e.g. a width.
    #[prop(optional)]
    class: &'static str,
) -> impl IntoView {
    let video = NodeRef::<html::Video>::new();
    let track = NodeRef::<html::Div>::new();
    let playing = RwSignal::new(false);
    let current = RwSignal::new(0.0_f64);
    let duration = RwSignal::new(None::<f64>);

    let toggle = move || {
        let Some(video) = video.get_untracked() else {
            return;
        };
        if video.paused() {
            let _ = video.play();
        } else {
            let _ = video.pause();
        }
    };
    let sync = move || {
        if let Some(video) = video.get_untracked() {
            current.set(video.current_time());
            let length = video.duration();
            duration.set((length.is_finite() && length > 0.0).then_some(length));
        }
    };
    let seek = move |event: leptos::ev::MouseEvent| {
        let (Some(video), Some(track), Some(length)) = (
            video.get_untracked(),
            track.get_untracked(),
            duration.get_untracked(),
        ) else {
            return;
        };
        let width = f64::from(track.client_width().max(1));
        let at = (f64::from(event.offset_x()) / width).clamp(0.0, 1.0) * length;
        video.set_current_time(at);
        current.set(at);
    };
    let percent = move || match duration.get() {
        Some(length) => (current.get() / length * 100.0).clamp(0.0, 100.0),
        None => 0.0,
    };
    let time = move || {
        format!(
            "{} / {}",
            clock(current.get()),
            clock(duration.get().unwrap_or(0.0))
        )
    };

    view! {
        <div
            data-pencil-id="eCuax"
            class=format!(
                "flex shrink-0 flex-col overflow-hidden rounded-[var(--radius-lg)] bg-[var(--bg)] border border-[color:var(--border-strong)] {class}",
            )
        >
            <video
                data-pencil-id="d9aLZ9"
                node_ref=video
                src=src
                poster=poster
                preload="metadata"
                playsinline=true
                class=format!("block w-full cursor-pointer bg-gradient-image-placeholder {aspect}")
                on:click=move |_| toggle()
                on:loadedmetadata=move |_| sync()
                on:timeupdate=move |_| sync()
                on:play=move |_| playing.set(true)
                on:pause=move |_| playing.set(false)
                on:ended=move |_| playing.set(false)
            ></video>
            <div
                data-pencil-id="RCRDI"
                class="flex items-center gap-[10px] px-[14px] py-[10px] bg-[var(--surface)]"
            >
                <button
                    type="button"
                    aria-label=label
                    aria-pressed=move || playing.get().to_string()
                    on:click=move |_| toggle()
                    class="flex shrink-0 cursor-pointer text-[color:var(--text-primary)]"
                >
                    {move || {
                        let name = if playing.get() { IconName::Pause } else { IconName::Play };
                        view! { <Icon name size=16 /> }
                    }}
                </button>
                <div
                    node_ref=track
                    role="presentation"
                    on:click=seek
                    class="flex h-[12px] min-w-0 flex-1 cursor-pointer items-center"
                >
                    <div class="h-[4px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]">
                        <div
                            class="h-full rounded-[var(--radius-pill)] bg-[var(--accent)]"
                            style=move || format!("width: {:.2}%", percent())
                        ></div>
                    </div>
                </div>
                <span class="shrink-0 font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-muted)]">
                    {time}
                </span>
            </div>
        </div>
    }
}

/// `0:08`, `1:15`.
fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}
