use leptos::html;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use std::time::Duration;

use crate::coded_scenes::{
    ApproveCodedScenes, CodedAnswer, CodedSceneView, CodedScenesView, MakeCodedTitleCard,
    RegenerateCodedScene, ResultTone, ReviseCodedScene, load_coded_scenes,
};
use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon, IconName,
    PipelineStrip, Textarea, TopBar,
};
use crate::productions::{PRODUCTIONS_PATH, production_path};

/// How often the page checks back while a Scene is being changed.
const POLL: Duration = Duration::from_secs(2);

const SERVER_ERROR: &str = "Terjadi kesalahan di server. Coba lagi sebentar lagi.";

/// `/produksi/:id/coded` · S9-03 Coded Scenes Gate · Live Preview (`dS7zm`):
/// every Coded Scene plays live in a sandboxed frame next to its voices, the
/// Scene list shows each Scene's state, and one button approves the set
/// (US 29–30, 35–36, 38). The Revision Panel (`nvr1N`) revises one Scene,
/// writes it again from its Brief or makes it a Title Card, with the
/// Scene's history (US 31–34).
#[component]
pub fn CodedScenesGate() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let gate = Resource::new(id, |id| async move {
        match id {
            Some(id) => load_coded_scenes(id).await,
            None => Ok(None),
        }
    });
    // The Scene on show survives a refresh.
    let selected = RwSignal::new(None::<usize>);
    // Check back while Claude revises a Scene, so its new preview shows.
    Effect::new(move |_| {
        let busy = gate.with(|loaded| matches!(loaded, Some(Ok(Some(view))) if view.revising));
        if busy {
            set_timeout(move || gate.refetch(), POLL);
        }
    });
    let refresh = Callback::new(move |()| gate.refetch());
    view! {
        <Title text="Coded Scenes Gate · AI Video Studio" />
        <Transition fallback=|| {
            view! { <TopBar crumbs=vec!["Produksi", "Coded Scenes Gate"] title="Coded Scenes Gate" /> }
        }>
            {move || Suspend::new(async move {
                match gate.await {
                    Ok(Some(view)) => view! { <Gate view selected refresh /> }.into_any(),
                    Ok(None) => view! { <NotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi", "Coded Scenes Gate"] title="Coded Scenes Gate" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Coded Scenes Gate belum bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            </main>
                        }
                            .into_any()
                    }
                }
            })}
        </Transition>
    }
}

#[component]
fn NotFound() -> impl IntoView {
    view! {
        <TopBar crumbs=vec!["Produksi", "404"] title="Produksi tidak ditemukan" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Produksi ini tidak ada, atau tidak memakai Coded Scene."</p>
            <A
                href=PRODUCTIONS_PATH
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke daftar Produksi"
            </A>
        </main>
    }
}

/// What the live frame is playing. `Copy`, so the animation-frame callbacks
/// can carry it.
#[derive(Clone, Copy)]
struct Player {
    frame: NodeRef<html::Iframe>,
    voices: NodeRef<html::Audio>,
    /// Index of the Scene in the frame.
    current: RwSignal<usize>,
    /// Seconds into that Scene.
    time: RwSignal<f64>,
    playing: RwSignal<bool>,
    /// Go on with the next Scene when one ends (*Putar semua*).
    all: RwSignal<bool>,
    /// Start playing as soon as the next Scene's frame has loaded.
    autoplay: RwSignal<bool>,
    /// The browser's clock (ms) when the current run started, and the
    /// Scene time it started from.
    run: RwSignal<(f64, f64)>,
}

/// The browser half of the player: a Scene is moved by `seek(t)` alone, so
/// scrubbing and playing are the same message to the frame (ADR-0009).
#[cfg(feature = "hydrate")]
mod browser {
    use leptos::html;
    use leptos::prelude::*;

    pub fn now() -> f64 {
        js_sys::Date::now()
    }

    /// Tells the sandboxed frame (opaque origin, so any target origin) to show
    /// the moment `t`.
    pub fn seek(frame: NodeRef<html::Iframe>, t: f64) {
        let Some(window) = frame
            .get_untracked()
            .and_then(|frame| frame.content_window())
        else {
            return;
        };
        let message = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&message, &"type".into(), &"seek".into());
        let _ = js_sys::Reflect::set(&message, &"t".into(), &t.into());
        let _ = window.post_message(&message, "*");
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    use leptos::html;
    use leptos::prelude::*;

    pub fn now() -> f64 {
        0.0
    }

    pub fn seek(_frame: NodeRef<html::Iframe>, _t: f64) {}
}

impl Player {
    fn pause(self) {
        self.playing.set(false);
        self.autoplay.set(false);
        if let Some(voices) = self.voices.get_untracked() {
            let _ = voices.pause();
        }
    }

    /// Plays the current Scene from the scrubber's time (from its start when
    /// it was at the end).
    fn play(self, seconds: f64) {
        if self.time.get_untracked() >= seconds - 0.05 {
            self.time.set(0.0);
        }
        let from = self.time.get_untracked();
        self.run.set((browser::now(), from));
        if let Some(voices) = self.voices.get_untracked() {
            voices.set_current_time(from);
            let _ = voices.play();
        }
        self.playing.set(true);
        self.autoplay.set(false);
    }

    /// Shows the moment `t` of the current Scene (the scrubber, or a Scene
    /// just picked), voices included.
    fn show(self, t: f64) {
        self.time.set(t);
        browser::seek(self.frame, t);
        if let Some(voices) = self.voices.get_untracked() {
            voices.set_current_time(t);
        }
        if self.playing.get_untracked() {
            self.run.set((browser::now(), t));
        }
    }

    fn pick(self, index: usize) {
        self.pause();
        self.current.set(index);
        self.time.set(0.0);
    }

    /// One animation frame while playing: the voices keep the time when they
    /// play, the browser's clock otherwise (a Scene without voices).
    fn tick(self, scenes: &'static [CodedSceneView]) {
        if !self.playing.get_untracked() {
            return;
        }
        let Some(scene) = scenes.get(self.current.get_untracked()) else {
            return;
        };
        let (started, from) = self.run.get_untracked();
        let clock = from + (browser::now() - started) / 1000.0;
        let voiced = self
            .voices
            .get_untracked()
            .filter(|voices| !voices.paused() && !voices.ended() && voices.current_time() > 0.0)
            .map(|voices| voices.current_time());
        let t = voiced.unwrap_or(clock).min(scene.seconds);
        self.time.set(t);
        browser::seek(self.frame, t);
        if t >= scene.seconds - 0.02 {
            let next = self.current.get_untracked() + 1;
            if self.all.get_untracked() && next < scenes.len() && scenes[next].ready {
                self.pause();
                self.current.set(next);
                self.time.set(0.0);
                // The next frame loads; its `load` event starts it.
                self.autoplay.set(true);
            } else {
                self.pause();
            }
            return;
        }
        request_animation_frame(move || self.tick(scenes));
    }

    /// Plays on from now, one animation frame at a time.
    fn start(self, scenes: &'static [CodedSceneView]) {
        request_animation_frame(move || self.tick(scenes));
    }
}

#[component]
fn Gate(
    view: CodedScenesView,
    selected: RwSignal<Option<usize>>,
    refresh: Callback<()>,
) -> impl IntoView {
    let id = view.id;
    let revising = view.revising;
    let call_limit = view.call_limit;
    let at_gate = view.at_gate;
    let all_ready = view.scenes.iter().all(|scene| scene.ready);
    // The Scenes outlive the page's frame callbacks.
    let scenes: &'static [CodedSceneView] = Box::leak(view.scenes.clone().into_boxed_slice());
    let first_ready = scenes.iter().position(|scene| scene.ready).unwrap_or(0);

    let player = Player {
        frame: NodeRef::new(),
        voices: NodeRef::new(),
        current: RwSignal::new(
            selected
                .get_untracked()
                .filter(|index| *index < scenes.len())
                .unwrap_or(first_ready),
        ),
        time: RwSignal::new(0.0),
        playing: RwSignal::new(false),
        all: RwSignal::new(false),
        autoplay: RwSignal::new(false),
        run: RwSignal::new((0.0, 0.0)),
    };
    Effect::new(move |_| selected.set(Some(player.current.get())));
    let scene = move || scenes.get(player.current.get());
    let seconds = move || scene().map_or(0.0, |scene| scene.seconds);

    let toggle = move || {
        if player.playing.get_untracked() {
            player.pause();
        } else if let Some(scene) = scene().filter(|scene| scene.ready) {
            player.all.set(false);
            player.play(scene.seconds);
            player.start(scenes);
        }
    };
    let play_all = move |_| {
        if player.playing.get_untracked() && player.all.get_untracked() {
            player.pause();
            return;
        }
        let Some(first) = scenes.iter().position(|scene| scene.ready) else {
            return;
        };
        player.pause();
        player.all.set(true);
        if player.current.get_untracked() == first {
            player.time.set(0.0);
            player.play(scenes[first].seconds);
            player.start(scenes);
        } else {
            player.current.set(first);
            player.time.set(0.0);
            player.autoplay.set(true);
        }
    };
    // The frame of a Scene has loaded: show its first moment, and go on
    // playing when it was the next Scene of *Putar semua*.
    let on_frame_load = move |_| {
        browser::seek(player.frame, player.time.get_untracked());
        if let Some(scene) = scene().filter(|_| player.autoplay.get_untracked()) {
            player.play(scene.seconds);
            player.start(scenes);
        }
    };

    let approve = ServerAction::<ApproveCodedScenes>::new();
    let refusal = RwSignal::new(None::<&'static str>);
    let navigate = use_navigate();
    Effect::new(move |_| match approve.value().get() {
        Some(Ok(CodedAnswer::Accepted)) => navigate(&production_path(id), Default::default()),
        Some(Ok(answer)) => refusal.set(answer.message()),
        Some(Err(_)) => refusal.set(Some(SERVER_ERROR)),
        None => {}
    });

    let (frame_class, frame_width) = if view.aspect_ratio == "16:9" {
        ("aspect-[16/9]", "w-full")
    } else {
        ("aspect-[9/16]", "w-full max-w-[360px]")
    };
    let crumb: String = view.idea.chars().take(40).collect();
    let rows = scenes
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let selected = move || player.current.get() == index;
            let row_class = move || {
                if selected() {
                    "flex w-full cursor-pointer items-center gap-[14px] px-[10px] py-[10px] rounded-[var(--radius-md)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] text-left"
                } else {
                    "flex w-full cursor-pointer items-center gap-[14px] px-[10px] py-[10px] rounded-[var(--radius-md)] border border-transparent text-left"
                }
            };
            let words = row.words.join("\n");
            let (tone, label) = if row.revising {
                (BadgeTone::Info, "Dikerjakan…")
            } else if row.title_card {
                (BadgeTone::Warning, "Title Card")
            } else if row.revised {
                (BadgeTone::Success, "Siap · direvisi")
            } else if row.ready {
                (BadgeTone::Success, "Siap")
            } else {
                (BadgeTone::Neutral, "Belum dibuat")
            };
            let note = row.note.clone().map(|note| {
                let class = if row.title_card {
                    "truncate text-[length:var(--text-xs)] text-[color:var(--warning)]"
                } else {
                    "truncate text-[length:var(--text-xs)] text-[color:var(--text-secondary)]"
                };
                view! { <span class=class>{note}</span> }
            });
            let calls = format!("{} panggilan", row.calls);
            view! {
                <li>
                    <button
                        type="button"
                        disabled=!row.ready
                        aria-current=move || selected().then_some("true")
                        on:click=move |_| player.pick(index)
                        class=row_class
                    >
                        <span class="flex h-[70px] w-[40px] shrink-0 items-center justify-center overflow-hidden whitespace-pre-line rounded-[var(--radius-xs)] bg-[var(--surface-3)] text-center text-[7px] font-semibold leading-[1.1] text-[color:var(--text-secondary)]">
                            {words}
                        </span>
                        <span class="flex min-w-0 flex-1 flex-col gap-[2px]">
                            <span class="flex min-w-0 items-center gap-[8px]">
                                <span class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                                    {format!("S{}", row.number)}
                                </span>
                                <span class="truncate text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                                    {row.title.clone()}
                                </span>
                                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                                    {row.duration.clone()}
                                </span>
                            </span>
                            {note}
                        </span>
                        <span class="shrink-0 text-[length:11px] text-[color:var(--text-muted)]">{calls}</span>
                        <Badge tone label />
                    </button>
                </li>
            }
        })
        .collect_view();

    let decision = if at_gate {
        view! {
            <section
                data-pencil-id="flSq6"
                aria-label="Keputusan Coded Scenes"
                class="flex w-full flex-wrap items-center gap-[24px] px-[20px] py-[16px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-decision-bar border border-[color:var(--warning)]"
            >
                <div data-pencil-id="qKgwM" class="flex min-w-[200px] flex-1 flex-col items-start gap-[4px]">
                    <Badge tone=BadgeTone::Warning label="Menunggu review Coded Scenes" />
                    <p class="text-[16px] leading-[1.35] text-[color:var(--text-primary)]">
                        "Putar tiap Scene langsung. MP4 final dirender setelah Anda setuju."
                    </p>
                </div>
                <div data-pencil-id="YVIO5" class="flex items-center gap-[28px]">
                    <Number key="Durasi" value=view.voiced.clone() />
                    <Number key="Scene" value=view.scene_summary.clone() />
                    <Number key="Panggilan Claude" value=view.calls_summary.clone() />
                    <Number key="Biaya" value="$0".to_owned() />
                </div>
                <button
                    data-pencil-id="uJN5z"
                    type="button"
                    disabled=!all_ready || scenes.is_empty()
                    aria-pressed=move || (player.playing.get() && player.all.get()).to_string()
                    on:click=play_all
                    class="inline-flex cursor-pointer items-center justify-center gap-[var(--space-2)] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-50"
                >
                    {move || {
                        let name = if player.playing.get() && player.all.get() {
                            IconName::Pause
                        } else {
                            IconName::Play
                        };
                        view! { <Icon name size=16 /> }
                    }}
                    {move || {
                        if player.playing.get() && player.all.get() { "Jeda" } else { "Putar semua" }
                    }}
                </button>
                <form
                    data-pencil-id="iNCmZ"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        player.pause();
                        approve.dispatch(ApproveCodedScenes { production: id });
                    }
                >
                    <Button
                        kind=ButtonKind::Primary
                        button_type="submit"
                        icon=IconName::Check
                        disabled=Signal::derive(move || {
                            !all_ready || revising || approve.pending().get()
                        })
                    >
                        "Setujui semua & render"
                    </Button>
                </form>
            </section>
        }
        .into_any()
    } else {
        view! {
            <Alert
                tone=AlertTone::Info
                title="Coded Scenes tidak sedang menunggu review"
                description="Coded Scenes Gate hanya bisa dijawab saat Produksi berhenti di sini. Anda tetap bisa memutar Scene-nya."
            />
        }
        .into_any()
    };

    let scrub = move |ev: leptos::ev::Event| {
        let t = event_target_value(&ev).parse::<f64>().unwrap_or(0.0);
        player.show(t.clamp(0.0, seconds()));
    };
    let clock = move |t: f64| format!("{}:{:02}", t as u64 / 60, t as u64 % 60);
    let title = move || {
        scene().map_or_else(String::new, |scene| {
            format!("Scene {} · {}", scene.number, scene.title)
        })
    };

    view! {
        <div data-pencil-id="dS7zm" class="flex min-h-0 flex-1 flex-col">
            <TopBar
                crumbs=vec!["Produksi".to_owned(), crumb, "Coded Scenes Gate".to_owned()]
                title="Coded Scenes Gate"
            />
            <main class="flex flex-1 flex-col gap-[24px] overflow-y-auto p-[32px]">
                <PipelineStrip steps=view.pipeline.clone() />
                {decision}
                {move || {
                    refusal
                        .get()
                        .map(|message| {
                            view! {
                                <Alert
                                    tone=AlertTone::Warning
                                    title="Jawaban belum diterima"
                                    description=message
                                />
                            }
                        })
                }}
                <div data-pencil-id="MaPLI" class="flex w-full flex-wrap items-start gap-[24px]">
                    <section
                        data-pencil-id="NttjI"
                        aria-label="Pratinjau Scene"
                        class="flex w-[392px] max-w-full flex-col gap-[14px] p-[16px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                    >
                        <div data-pencil-id="o3x9Cn" class="flex w-full items-center justify-between gap-[var(--space-2)]">
                            <h2 class="truncate text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                                {title}
                            </h2>
                            <span
                                data-pencil-id="OsC8R"
                                class="inline-flex shrink-0 items-center gap-[6px] rounded-[var(--radius-sm)] bg-[var(--info-soft)] px-[8px] py-[2px] text-[length:var(--text-xs)] text-[color:var(--info)]"
                            >
                                <Icon name=IconName::ShieldCheck size=12 />
                                "Pratinjau langsung · sandbox"
                            </span>
                        </div>
                        <div
                            data-pencil-id="c2Os9"
                            class=format!(
                                "relative mx-auto overflow-hidden rounded-[var(--radius-md)] bg-[var(--surface-3)] {frame_class} {frame_width}",
                            )
                        >
                            {move || {
                                scene()
                                    .and_then(|scene| scene.preview_url.clone())
                                    .map(|url| {
                                        view! {
                                            <iframe
                                                node_ref=player.frame
                                                src=url
                                                title="Pratinjau Coded Scene"
                                                sandbox="allow-scripts"
                                                on:load=on_frame_load
                                                class="absolute inset-0 size-full border-0"
                                            ></iframe>
                                        }
                                    })
                            }}
                        </div>
                        {move || {
                            let audio = scene().and_then(|scene| scene.audio_url.clone());
                            view! {
                                <audio
                                    node_ref=player.voices
                                    src=audio
                                    preload="auto"
                                    on:loadedmetadata=move |_| {
                                        if let Some(voices) = player.voices.get_untracked() {
                                            voices.set_current_time(player.time.get_untracked());
                                        }
                                    }
                                ></audio>
                            }
                        }}
                        <div data-pencil-id="OhsMb" class="flex w-full items-center gap-[10px]">
                            <button
                                type="button"
                                aria-label=move || {
                                    if player.playing.get() { "Jeda Scene" } else { "Putar Scene" }
                                }
                                disabled=move || scene().is_none_or(|scene| !scene.ready)
                                on:click=move |_| toggle()
                                class="flex size-[36px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-pill)] bg-[var(--surface-2)] text-[color:var(--text-secondary)] disabled:cursor-not-allowed disabled:opacity-50"
                            >
                                {move || {
                                    let name = if player.playing.get() {
                                        IconName::Pause
                                    } else {
                                        IconName::Play
                                    };
                                    view! { <Icon name size=16 /> }
                                }}
                            </button>
                            <input
                                type="range"
                                min="0"
                                max=move || seconds().to_string()
                                step="0.01"
                                aria-label="Geser waktu Scene"
                                prop:value=move || player.time.get().to_string()
                                on:input=scrub
                                class="h-[6px] min-w-0 flex-1 cursor-pointer accent-[var(--accent)]"
                            />
                            <span class="shrink-0 font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                                {move || format!("{} / {}", clock(player.time.get()), clock(seconds()))}
                            </span>
                        </div>
                        <div data-pencil-id="QHu4E" class="flex w-full items-start gap-[8px]">
                            <span class="w-[110px] shrink-0 text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                                "Render final"
                            </span>
                            <span class="text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                                {view.final_render.clone()}
                            </span>
                        </div>
                    </section>
                    <section data-pencil-id="KMjI7" aria-label="Scene" class="flex min-w-[320px] flex-1 flex-col gap-[16px]">
                        <ul
                            data-pencil-id="kZKz0"
                            class="flex w-full flex-col gap-[4px] p-[8px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            {rows}
                        </ul>
                        {view! {
                        <RevisionPanel
                            production=id
                            scenes
                            current=player.current
                            can_change=at_gate && !revising
                            call_limit
                            refresh
                        />
                        }
                            .into_any()}
                    </section>
                </div>
            </main>
        </div>
    }
}

#[component]
fn Number(key: &'static str, value: String) -> impl IntoView {
    view! {
        <div class="flex flex-col gap-[2px]">
            <span class="text-[11px] text-[color:var(--text-muted)]">{key}</span>
            <span class="font-[family-name:var(--font-mono)] text-[15px] text-[color:var(--text-primary)]">
                {value}
            </span>
        </div>
    }
}

/// S9-03 `nvr1N` · *Revisi Scene*: an instruction for Claude, writing the
/// Scene again from its Brief, making it a Title Card, and the Scene's
/// history of changes. Claude changes only this Scene, and the result is
/// checked again before it is shown.
#[component]
fn RevisionPanel(
    production: i64,
    scenes: &'static [CodedSceneView],
    current: RwSignal<usize>,
    /// The Production waits at the gate and no change is on its way.
    can_change: bool,
    call_limit: Option<u32>,
    refresh: Callback<()>,
) -> impl IntoView {
    let instruction = RwSignal::new(String::new());
    let refusal = RwSignal::new(None::<&'static str>);
    let revise = ServerAction::<ReviseCodedScene>::new();
    let regenerate = ServerAction::<RegenerateCodedScene>::new();
    let title_card = ServerAction::<MakeCodedTitleCard>::new();
    let taken = move |value: Option<Result<CodedAnswer, ServerFnError>>, clear: bool| match value {
        Some(Ok(CodedAnswer::Accepted)) => {
            refusal.set(None);
            if clear {
                instruction.set(String::new());
            }
            refresh.run(());
        }
        Some(Ok(answer)) => refusal.set(answer.message()),
        Some(Err(_)) => refusal.set(Some(SERVER_ERROR)),
        None => {}
    };
    Effect::new(move |_| taken(revise.value().get(), true));
    Effect::new(move |_| taken(regenerate.value().get(), false));
    Effect::new(move |_| taken(title_card.value().get(), false));
    let scene = move || scenes.get(current.get());
    let idle = Signal::derive(move || {
        !can_change
            || revise.pending().get()
            || regenerate.pending().get()
            || title_card.pending().get()
            || scene().is_none_or(|scene| !scene.ready)
    });
    let hint = match call_limit {
        Some(limit) => format!("Revisi Anda tidak dihitung ke batas {limit} panggilan otomatis"),
        None => "Revisi Anda tidak dihitung ke batas panggilan otomatis".to_owned(),
    };
    let history = move || {
        let rows = scene()
            .map(|scene| scene.history.clone())
            .unwrap_or_default();
        (!rows.is_empty()).then(|| {
            let rows = rows
                .into_iter()
                .map(|row| {
                    let tone = match row.tone {
                        ResultTone::Success => "text-[color:var(--success)]",
                        ResultTone::Warning => "text-[color:var(--warning)]",
                        ResultTone::Danger => "text-[color:var(--danger)]",
                        ResultTone::Muted => "text-[color:var(--text-muted)]",
                    };
                    view! {
                        <li class="flex w-full items-baseline gap-[10px]">
                            <span class="shrink-0 font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-muted)]">
                                {row.time}
                            </span>
                            <span class="min-w-0 flex-1 text-[12px] text-[color:var(--text-secondary)]">
                                {row.what}
                            </span>
                            <span class=format!("shrink-0 text-[11px] font-medium {tone}")>
                                {row.result}
                            </span>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <div data-pencil-id="RkHjJ" class="flex w-full flex-col gap-[6px] pt-[12px]">
                    <span class="text-[11px] font-medium text-[color:var(--text-muted)]">"Riwayat"</span>
                    <ul class="flex w-full flex-col gap-[6px]">{rows}</ul>
                </div>
            }
                .into_any()
        })
    };
    view! {
        <section
            data-pencil-id="nvr1N"
            aria-label="Revisi Scene"
            class="flex w-full flex-col gap-[14px] px-[20px] py-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div data-pencil-id="h6So1" class="flex w-full flex-col gap-[4px]">
                <h2 class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                    {move || scene().map_or_else(|| "Revisi Scene".to_owned(), |s| format!("Revisi Scene {}", s.number))}
                </h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Claude hanya mengubah Scene ini. Hasilnya diperiksa Quality Check lagi sebelum tampil."
                </p>
            </div>
            <div class="flex w-full flex-col gap-[14px]">
                <Textarea
                    label="Instruksi revisi"
                    name="instruksi-revisi"
                    value=instruction
                    placeholder="Mis. kamera lebih pelan, warna latar biru"
                />
                {view! {
                <div data-pencil-id="B0NyZe" class="flex w-full flex-wrap items-center gap-[8px]">
                    <form on:submit=move |ev| {
                        ev.prevent_default();
                        if let Some(scene) = scene() {
                            revise
                                .dispatch(ReviseCodedScene {
                                    production,
                                    scene: scene.scene_id,
                                    instruction: instruction.get_untracked(),
                                });
                        }
                    }>
                        <Button
                            kind=ButtonKind::Primary
                            size=ButtonSize::Sm
                            button_type="submit"
                            icon=IconName::Send
                            disabled=Signal::derive(move || {
                                idle.get() || instruction.with(|text| text.trim().is_empty())
                            })
                        >
                            "Kirim revisi"
                        </Button>
                    </form>
                    <form on:submit=move |ev| {
                        ev.prevent_default();
                        if let Some(scene) = scene() {
                            regenerate
                                .dispatch(RegenerateCodedScene {
                                    production,
                                    scene: scene.scene_id,
                                });
                        }
                    }>
                        <Button
                            kind=ButtonKind::Secondary
                            size=ButtonSize::Sm
                            button_type="submit"
                            icon=IconName::RefreshCw
                            disabled=idle
                        >
                            "Tulis ulang dari Brief"
                        </Button>
                    </form>
                    <form on:submit=move |ev| {
                        ev.prevent_default();
                        if let Some(scene) = scene() {
                            title_card
                                .dispatch(MakeCodedTitleCard {
                                    production,
                                    scene: scene.scene_id,
                                });
                        }
                    }>
                        <Button
                            kind=ButtonKind::Ghost
                            size=ButtonSize::Sm
                            button_type="submit"
                            icon=IconName::Type
                            disabled=idle
                        >
                            "Jadikan Title Card"
                        </Button>
                    </form>
                </div>
                }
                    .into_any()}
            </div>
            <p data-pencil-id="ufPd1" class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                {hint}
            </p>
            {move || {
                refusal
                    .get()
                    .map(|message| {
                        view! {
                            <Alert
                                tone=AlertTone::Warning
                                title="Perubahan belum diterima"
                                description=message
                            />
                        }
                    })
            }}
            {history}
        </section>
    }
}
