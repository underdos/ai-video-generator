use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

use super::recording_gate::GateNotFound;
use crate::components::{
    Alert, AlertTone, AudioPlayer, Badge, BadgeTone, Icon, IconName, PipelineStrip, TopBar,
};
use crate::recording_gate::{
    MAX_TAKE_MB, RecordingGateView, RecordingLineView, TIMING_ESTIMATED_HINT, TakeOutcome,
    load_recording_gate, recording_gate_path, seconds, teleprompter_path,
};

/// What the recorder is doing.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))] // Only the browser records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// Asking for the microphone.
    Starting,
    Recording,
    /// Uploading the take.
    Saving,
}

/// A message under the recorder: how the last take went, or why the
/// microphone could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Notice {
    error: bool,
    text: String,
}

/// The recording in progress (browser only).
#[cfg(feature = "hydrate")]
type Held = send_wrapper::SendWrapper<crate::recorder::Recording>;
#[cfg(not(feature = "hydrate"))]
type Held = ();

/// The recorder's state; it outlives the Line shown, so moving to another
/// Line can stop a recording.
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))] // Only the browser records.
#[derive(Clone, Copy)]
struct Recorder {
    phase: RwSignal<Phase>,
    elapsed_ms: RwSignal<f64>,
    notice: RwSignal<Option<Notice>>,
    held: StoredValue<Option<Held>>,
    timer: StoredValue<Option<IntervalHandle>>,
}

/// `/produksi/:id/rekaman/:line` · S6-06 Recording Gate · Teleprompter
/// (`rKhAN`): one Recorded Line per screen, in large text between the
/// Lines before and after it (dimmed), with the speaker, the Scene's
/// visual description, the delivery note, the target duration and a
/// running timer; record and stop (or Space), listen back, record again
/// (the last take wins), upload a file instead, previous and next, and
/// "Line N dari M" (spec #41, US 18, 20, 21).
#[component]
pub fn Teleprompter() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let number = move || params.with(|p| p.get("line").and_then(|n| n.parse::<u32>().ok()));
    let version = RwSignal::new(0_u32);
    let gate = Resource::new(
        move || (id(), version.get()),
        |(id, _)| async move {
            match id {
                Some(id) => load_recording_gate(id).await,
                None => Ok(None),
            }
        },
    );
    let recorder = Recorder {
        phase: RwSignal::new(Phase::Idle),
        elapsed_ms: RwSignal::new(0.0),
        notice: RwSignal::new(None),
        held: StoredValue::new(None),
        timer: StoredValue::new(None),
    };
    // Another Line: stop any recording and start clean.
    Effect::new(move |previous: Option<Option<u32>>| {
        let current = number();
        if previous.is_some_and(|previous| previous != current) {
            recorder.cancel();
            recorder.notice.set(None);
            recorder.elapsed_ms.set(0.0);
        }
        current
    });
    on_cleanup(move || recorder.cancel());
    let refresh = Callback::new(move |()| version.update(|v| *v += 1));
    keyboard_shortcut(recorder, gate, number, id, refresh);
    view! {
        <Title text="Recording Gate · Rekam · AI Video Studio" />
        <Transition fallback=|| {
            view! { <TopBar crumbs=vec!["Produksi", "Recording Gate"] title="Recording Gate · Rekam" /> }
        }>
            {move || Suspend::new(async move {
                let number = number();
                match gate.await {
                    Ok(Some(view)) => {
                        match number.and_then(|number| view.line(number).cloned()) {
                            Some(line) => {
                                view! { <Prompter view line recorder refresh /> }.into_any()
                            }
                            None => view! { <GateNotFound /> }.into_any(),
                        }
                    }
                    Ok(None) => view! { <GateNotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi", "Recording Gate"] title="Recording Gate · Rekam" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Teleprompter belum bisa dimuat"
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

/// Space starts and stops recording, unless the Operator is typing or on
/// a button (which Space presses anyway).
fn keyboard_shortcut(
    recorder: Recorder,
    gate: Resource<Result<Option<RecordingGateView>, ServerFnError>>,
    number: impl Fn() -> Option<u32> + Send + Sync + 'static,
    id: impl Fn() -> Option<i64> + Send + Sync + 'static,
    refresh: Callback<()>,
) {
    #[cfg(feature = "hydrate")]
    {
        use wasm_bindgen::JsCast;

        let handle = window_event_listener(leptos::ev::keydown, move |event| {
            if event.code() != "Space" || event.repeat() {
                return;
            }
            let typing = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|element| {
                    matches!(
                        element.tag_name().as_str(),
                        "INPUT" | "TEXTAREA" | "BUTTON" | "SELECT" | "A"
                    )
                });
            if typing {
                return;
            }
            let line = gate.with_untracked(|loaded| {
                let view = loaded.as_ref()?.as_ref().ok()?.as_ref()?;
                let line = view.line(number()?)?;
                (view.at_gate && line.recorded).then_some(line.id)
            });
            if let (Some(line), Some(id)) = (line, id()) {
                event.prevent_default();
                recorder.toggle(id, line, refresh);
            }
        });
        on_cleanup(move || handle.remove());
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (recorder, gate, number, id, refresh);
}

#[component]
fn Prompter(
    view: RecordingGateView,
    line: RecordingLineView,
    recorder: Recorder,
    refresh: Callback<()>,
) -> impl IntoView {
    let id = view.id;
    let recorded: Vec<u32> = view.recorded_lines().map(|line| line.number).collect();
    let position = recorded.iter().position(|n| *n == line.number);
    let (previous, next) = view.neighbours(line.number);
    let index = view
        .lines
        .iter()
        .position(|each| each.number == line.number);
    let before = index
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| view.lines.get(index))
        .map(|line| line.text.clone());
    let after = index
        .and_then(|index| view.lines.get(index + 1))
        .map(|line| line.text.clone());
    let progress = match position {
        Some(position) => format!("Line {} dari {} · Suara saya", position + 1, recorded.len()),
        None => format!("Line {} · {}", line.number, line.voice_label),
    };
    let percent = position.map_or(0, |position| (position + 1) * 100 / recorded.len().max(1));
    let nav_class = "inline-flex items-center gap-[8px] px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[13px] font-medium text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]";
    let previous_link = match previous {
        Some(number) => view! {
            <A href=teleprompter_path(id, number) attr:class=nav_class>
                <Icon name=IconName::ChevronLeft size=14 />
                {format!("Line {number}")}
            </A>
        }
        .into_any(),
        None => view! {
            <A href=recording_gate_path(id) attr:class=nav_class>
                <Icon name=IconName::ChevronLeft size=14 />
                "Daftar Line"
            </A>
        }
        .into_any(),
    };
    let next_link = match next {
        Some(number) => view! {
            <A href=teleprompter_path(id, number) attr:class=nav_class>
                {format!("Line {number}")}
                <Icon name=IconName::ChevronRight size=14 />
            </A>
        }
        .into_any(),
        None => view! {
            <A href=recording_gate_path(id) attr:class=nav_class>
                "Daftar Line"
                <Icon name=IconName::ChevronRight size=14 />
            </A>
        }
        .into_any(),
    };
    let delivery = line.delivery.clone().map(|note| {
        view! {
            <div data-pencil-id="JNnT5" class="w-full">
                <Alert
                    tone=AlertTone::Info
                    icon=IconName::MessageSquareQuote
                    title="Catatan pembawaan"
                    description=note
                />
            </div>
        }
    });
    let speaker_icon = if line.character.is_some() {
        IconName::User
    } else {
        IconName::Mic
    };
    let side = if !line.recorded {
        view! {
            <Alert
                tone=AlertTone::Info
                title="Line ini disuarakan TTS"
                description=format!(
                    "{} menyuarakan Line ini setelah Lanjut. Tidak perlu direkam.",
                    line.voice_label,
                )
            />
        }
        .into_any()
    } else {
        view! { <Side production=id at_gate=view.at_gate line=line.clone() next recorder refresh /> }
            .into_any()
    };
    let crumbs = vec!["Produksi".to_owned(), view.idea.clone()];
    view! {
        <TopBar crumbs title="Recording Gate · Rekam" />
        <main data-pencil-id="rKhAN" class="flex flex-1 flex-col gap-[var(--space-6)] overflow-y-auto p-[var(--space-4)] md:p-[var(--space-8)]">
            <PipelineStrip steps=view.pipeline.clone() />
            {(!view.at_gate)
                .then(|| {
                    view! {
                        <Alert
                            tone=AlertTone::Warning
                            title="Recording Gate sudah dilewati"
                            description="Produksi ini tidak lagi menunggu rekaman, jadi take tidak bisa diganti di sini."
                        />
                    }
                })}
            <div data-pencil-id="Kik7d" class="flex w-full flex-col items-start gap-[var(--space-6)] lg:flex-row">
                <section
                    data-pencil-id="B11nc"
                    aria-label="Teleprompter"
                    class="flex w-full min-w-0 flex-1 flex-col gap-[22px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)] md:p-[28px]"
                >
                    <div class="flex w-full items-center justify-between gap-[var(--space-2)]">
                        {previous_link}
                        <div class="flex flex-col items-center gap-[6px]">
                            <span class="text-center text-[13px] font-medium text-[color:var(--text-primary)]">
                                {progress}
                            </span>
                            <div
                                role="progressbar"
                                aria-label="Line direkam"
                                aria-valuemin="0"
                                aria-valuemax="100"
                                aria-valuenow=percent
                                class="h-[4px] w-[120px] rounded-[var(--radius-pill)] bg-[var(--surface-3)] sm:w-[240px]"
                            >
                                <div
                                    class="h-full rounded-[var(--radius-pill)] bg-gradient-progress shadow-[0_0_8px_var(--accent-glow)]"
                                    style=format!("width: {percent}%")
                                ></div>
                            </div>
                        </div>
                        {next_link}
                    </div>
                    <div class="flex w-full items-center gap-[10px] px-[14px] py-[10px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)]">
                        <span class="shrink-0 text-[color:var(--text-muted)]">
                            <Icon name=IconName::Image size=16 />
                        </span>
                        <p class="flex-1 text-[13px] text-[color:var(--text-muted)]">
                            {format!(
                                "Scene {} · {} — {}",
                                line.scene,
                                line.scene_title,
                                line.visual_description,
                            )}
                        </p>
                    </div>
                    {before
                        .map(|text| {
                            view! {
                                <p class="w-full text-[16px] text-[color:var(--text-muted)] opacity-60">
                                    {text}
                                </p>
                            }
                        })}
                    <div class="flex w-full flex-col items-start gap-[12px]">
                        <span class="flex items-center gap-[6px] px-[8px] py-[4px] rounded-[var(--radius-xs)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[12px] text-[color:var(--text-secondary)]">
                            <Icon name=speaker_icon size=12 />
                            {line.speaker()}
                        </span>
                        <p class="w-full text-[26px] font-medium leading-[36px] text-[color:var(--text-primary)] md:text-[34px] md:leading-[46px]">
                            {line.text.clone()}
                        </p>
                    </div>
                    {delivery}
                    {after
                        .map(|text| {
                            view! {
                                <p class="w-full text-[16px] text-[color:var(--text-muted)] opacity-60">
                                    {text}
                                </p>
                            }
                        })}
                </section>
                <aside data-pencil-id="XEakQ" class="flex w-full flex-col gap-[var(--space-4)] lg:w-[360px] lg:shrink-0">
                    {side}
                </aside>
            </div>
        </main>
    }
}

/// The recorder (`h7ir8`), the current take (`IApCc`), and moving on
/// (`F0BJlB`).
#[component]
fn Side(
    production: i64,
    at_gate: bool,
    line: RecordingLineView,
    next: Option<u32>,
    recorder: Recorder,
    refresh: Callback<()>,
) -> impl IntoView {
    let line_id = line.id;
    let target_ms = line.target_ms as f64;
    let phase = recorder.phase;
    let elapsed = recorder.elapsed_ms;
    let badge = move || match phase.get() {
        Phase::Recording => {
            view! { <Badge tone=BadgeTone::Danger label="REC · merekam" /> }.into_any()
        }
        Phase::Starting => {
            view! { <Badge tone=BadgeTone::Info label="Meminta izin mikrofon…" /> }.into_any()
        }
        Phase::Saving => {
            view! { <Badge tone=BadgeTone::Info label="Menyimpan take…" /> }.into_any()
        }
        Phase::Idle => view! { <Badge label="Siap merekam" /> }.into_any(),
    };
    let timer = move || {
        let tenths = (elapsed.get() / 100.0).floor() as u64;
        format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
    };
    let fill = move || (elapsed.get() / target_ms.max(1.0) * 100.0).clamp(0.0, 100.0);
    let button_class = move || match phase.get() {
        Phase::Recording => {
            "flex size-[88px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--accent)] shadow-[0_8px_32px_var(--accent-glow)] cursor-pointer"
        }
        Phase::Idle => {
            "flex size-[88px] items-center justify-center rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_8px_32px_var(--accent-glow)] cursor-pointer disabled:cursor-not-allowed disabled:opacity-45"
        }
        _ => {
            "flex size-[88px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--surface-3)] cursor-wait opacity-60"
        }
    };
    let toggle = move |_| recorder.toggle(production, line_id, refresh);
    let hint = move || match phase.get() {
        Phase::Recording => "Klik untuk berhenti · Spasi",
        Phase::Idle => "Klik untuk merekam · Spasi",
        Phase::Starting => "Izinkan mikrofon di browser",
        Phase::Saving => "Menyimpan…",
    };
    let take_badge = match &line.take {
        Some(take) => {
            let estimated = take.timing_estimated.then(|| {
                view! {
                    <span title=TIMING_ESTIMATED_HINT>
                        <Badge tone=BadgeTone::Warning label="Timing perkiraan" />
                    </span>
                }
            });
            view! {
                <span class="flex flex-wrap items-center gap-[var(--space-2)]">
                    <Badge label=format!("Take {} · {}", take.takes, seconds(take.duration_ms)) />
                    {estimated}
                </span>
            }
            .into_any()
        }
        None => view! { <Badge tone=BadgeTone::Warning label="Belum ada take" /> }.into_any(),
    };
    let has_take = line.take.is_some();
    let player = line.take.as_ref().map(|take| {
        view! {
            <AudioPlayer
                src=Some(take.url.clone())
                label=format!("Dengarkan take Line {}", line.number)
                class="w-full"
            />
        }
    });
    let idle = Signal::derive(move || at_gate && phase.get() == Phase::Idle);
    let input_id = format!("take-file-{line_id}");
    let on_file = move |ev: leptos::ev::Event| {
        #[cfg(feature = "hydrate")]
        {
            use wasm_bindgen::JsCast;

            let file = ev
                .target()
                .and_then(|target| target.dyn_into::<web_sys::HtmlInputElement>().ok())
                .and_then(|input| {
                    let file = input.files().and_then(|files| files.get(0));
                    input.set_value("");
                    file
                });
            if let Some(file) = file {
                recorder.upload_file(production, line_id, file, refresh);
            }
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = ev;
    };
    let (next_href, next_label) = match next {
        Some(number) => (
            teleprompter_path(production, number),
            "Pakai take ini · Line berikutnya",
        ),
        None => (
            recording_gate_path(production),
            "Pakai take ini · kembali ke daftar",
        ),
    };
    let next_class = if has_take {
        "inline-flex w-full items-center justify-center gap-[8px] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[14px] font-medium text-[color:var(--on-accent)]"
    } else {
        "pointer-events-none inline-flex w-full items-center justify-center gap-[8px] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[14px] font-medium text-[color:var(--text-primary)] opacity-45"
    };
    view! {
        <section
            data-pencil-id="h7ir8"
            aria-label="Perekam"
            class="flex w-full flex-col items-center gap-[16px] p-[24px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--accent-border)]"
        >
            {badge}
            <span
                role="timer"
                class="font-[family-name:var(--font-mono)] text-[40px] font-medium text-[color:var(--text-primary)]"
            >
                {timer}
            </span>
            <span class="text-[13px] text-[color:var(--text-muted)]">
                {format!("Target ± {}", seconds(line.target_ms))}
            </span>
            <div class="flex w-full flex-col gap-[6px]">
                <div class="flex w-full justify-between text-[12px] text-[color:var(--text-secondary)]">
                    <span>"Durasi"</span>
                    <span class="font-[family-name:var(--font-mono)]">
                        {move || {
                            format!(
                                "{:.1} / {:.1} dtk",
                                elapsed.get() / 1000.0,
                                target_ms / 1000.0,
                            )
                        }}
                    </span>
                </div>
                <div class="h-[4px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]">
                    <div
                        class="h-full rounded-[var(--radius-pill)] bg-gradient-progress shadow-[0_0_8px_var(--accent-glow)]"
                        style=move || format!("width: {:.1}%", fill())
                    ></div>
                </div>
            </div>
            <button
                type="button"
                class=button_class
                aria-label=move || {
                    if phase.get() == Phase::Recording { "Berhenti merekam" } else { "Mulai merekam" }
                }
                disabled=move || {
                    !at_gate || matches!(phase.get(), Phase::Starting | Phase::Saving)
                }
                on:click=toggle
            >
                {move || {
                    if phase.get() == Phase::Recording {
                        view! {
                            <span class="size-[26px] rounded-[var(--radius-xs)] bg-[var(--on-accent)]"></span>
                        }
                            .into_any()
                    } else {
                        view! {
                            <span class="text-[color:var(--on-accent)]">
                                <Icon name=IconName::Mic size=30 />
                            </span>
                        }
                            .into_any()
                    }
                }}
            </button>
            <span class="text-[12px] text-[color:var(--text-muted)]">{hint}</span>
            {move || {
                recorder
                    .notice
                    .get()
                    .map(|notice| {
                        let class = if notice.error {
                            "w-full text-center text-[13px] text-[color:var(--danger)]"
                        } else {
                            "w-full text-center text-[13px] text-[color:var(--success)]"
                        };
                        view! {
                            <p role="status" class=class>
                                {notice.text}
                            </p>
                        }
                    })
            }}
        </section>
        <section
            data-pencil-id="IApCc"
            aria-label="Take"
            class="flex w-full flex-col gap-[12px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex w-full items-center justify-between gap-[var(--space-2)]">
                <h2 class="text-[14px] font-medium text-[color:var(--text-primary)]">
                    "Take sebelumnya"
                </h2>
                {take_badge}
            </div>
            {player}
            <div class="flex w-full flex-wrap gap-[8px]">
                <button
                    type="button"
                    class="inline-flex cursor-pointer items-center gap-[8px] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[13px] font-medium text-[color:var(--text-primary)] disabled:cursor-not-allowed disabled:opacity-45"
                    disabled=move || !idle.get()
                    on:click=toggle
                >
                    <Icon name=IconName::RotateCcw size=14 />
                    {if has_take { "Rekam ulang" } else { "Rekam" }}
                </button>
                <label
                    for=input_id.clone()
                    class=move || {
                        if idle.get() {
                            "inline-flex cursor-pointer items-center gap-[8px] px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[13px] font-medium text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
                        } else {
                            "pointer-events-none inline-flex items-center gap-[8px] px-[14px] py-[6px] rounded-[var(--radius-pill)] text-[13px] font-medium text-[color:var(--text-secondary)] opacity-45"
                        }
                    }
                >
                    <Icon name=IconName::Upload size=14 />
                    "Upload file"
                </label>
                <input
                    id=input_id
                    type="file"
                    accept="audio/*,.mp3,.wav,.m4a,.webm,.ogg,.flac"
                    class="sr-only"
                    disabled=move || !idle.get()
                    on:change=on_file
                />
            </div>
            <p class="text-[12px] leading-[17px] text-[color:var(--text-muted)]">
                {format!(
                    "MP3, WAV, M4A, WebM · maks {MAX_TAKE_MB} MB. Take terakhir yang dipakai.",
                )}
            </p>
        </section>
        <A href=next_href attr:class=next_class attr:aria-disabled=(!has_take).to_string()>
            <Icon name=IconName::Check size=16 />
            {next_label}
        </A>
    }
}

impl Recorder {
    /// Starts recording, or stops and saves the take.
    fn toggle(self, production: i64, line: i64, refresh: Callback<()>) {
        match self.phase.get_untracked() {
            Phase::Idle => self.start(),
            Phase::Recording => self.stop(production, line, refresh),
            Phase::Starting | Phase::Saving => {}
        }
    }

    fn start(self) {
        #[cfg(feature = "hydrate")]
        {
            use crate::recorder::Recording;

            self.phase.set(Phase::Starting);
            self.notice.set(None);
            leptos::task::spawn_local(async move {
                match Recording::start().await {
                    Ok(recording) => {
                        self.held
                            .set_value(Some(send_wrapper::SendWrapper::new(recording)));
                        self.elapsed_ms.set(0.0);
                        let started = js_sys::Date::now();
                        let elapsed = self.elapsed_ms;
                        let handle = set_interval_with_handle(
                            move || elapsed.set(js_sys::Date::now() - started),
                            std::time::Duration::from_millis(100),
                        )
                        .ok();
                        self.timer.set_value(handle);
                        self.phase.set(Phase::Recording);
                    }
                    Err(error) => {
                        self.notice.set(Some(Notice {
                            error: true,
                            text: error.message(),
                        }));
                        self.phase.set(Phase::Idle);
                    }
                }
            });
        }
    }

    fn stop(self, production: i64, line: i64, refresh: Callback<()>) {
        self.stop_timer();
        #[cfg(feature = "hydrate")]
        {
            let Some(recording) = self.held.try_update_value(Option::take).flatten() else {
                self.phase.set(Phase::Idle);
                return;
            };
            self.phase.set(Phase::Saving);
            leptos::task::spawn_local(async move {
                match recording.take().stop().await {
                    Ok(take) => {
                        let name = if take.type_().contains("mp4") {
                            "take.m4a"
                        } else if take.type_().contains("ogg") {
                            "take.ogg"
                        } else {
                            "take.webm"
                        };
                        let url = crate::recording_gate::take_upload_path(production, line);
                        let outcome = crate::recorder::upload(&url, &take, name).await;
                        self.finish(outcome, refresh);
                    }
                    Err(error) => {
                        self.notice.set(Some(Notice {
                            error: true,
                            text: error.message(),
                        }));
                        self.phase.set(Phase::Idle);
                    }
                }
            });
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = (production, line, refresh);
    }

    #[cfg(feature = "hydrate")]
    fn upload_file(self, production: i64, line: i64, file: web_sys::File, refresh: Callback<()>) {
        if file.size() > (MAX_TAKE_MB * 1024 * 1024) as f64 {
            self.finish(TakeOutcome::TooLarge, refresh);
            return;
        }
        self.phase.set(Phase::Saving);
        self.notice.set(None);
        leptos::task::spawn_local(async move {
            let url = crate::recording_gate::take_upload_path(production, line);
            let outcome = crate::recorder::upload(&url, &file, &file.name()).await;
            self.finish(outcome, refresh);
        });
    }

    /// Shows how the upload went and loads the new take.
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))] // Only the browser records.
    fn finish(self, outcome: TakeOutcome, refresh: Callback<()>) {
        if let TakeOutcome::Recorded { duration_ms, .. } = outcome {
            self.elapsed_ms.set(duration_ms as f64);
        }
        self.notice.set(Some(Notice {
            error: !matches!(outcome, TakeOutcome::Recorded { .. }),
            text: outcome.message(),
        }));
        self.phase.set(Phase::Idle);
        refresh.run(());
    }

    /// Stops a recording without keeping it.
    fn cancel(self) {
        self.stop_timer();
        #[cfg(feature = "hydrate")]
        if let Some(recording) = self.held.try_update_value(Option::take).flatten() {
            recording.take().cancel();
        }
        if self.phase.try_get_untracked() == Some(Phase::Recording) {
            self.phase.set(Phase::Idle);
        }
    }

    fn stop_timer(self) {
        if let Some(handle) = self.timer.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    }
}
