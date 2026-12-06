use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::components::{
    Alert, AlertTone, AudioPlayer, Badge, BadgeTone, Button, ButtonKind, Chip, EyebrowTag, Icon,
    IconName, PipelineStrip, Progress, TopBar,
};
use crate::live::on_production_change;
use crate::productions::{PRODUCTIONS_PATH, production_path};
use crate::recording_gate::{
    FinishRecording, RecordingGateView, RecordingLineView, TIMING_ESTIMATED_HINT,
    load_recording_gate, teleprompter_path,
};
use crate::story_gate::clock;

/// `/produksi/:id/rekaman` · S6-05 Recording Gate · Daftar Line (`eYbyw`):
/// every Line with its Character or Narrator, recorded or TTS, and each take with
/// playback; the total spoken duration against the target with the ±10%
/// band (shown, not enforced); *Lanjut ke Suara* once every Recorded Line
/// has a take (spec #41, US 16, 17, 24, 25).
#[component]
pub fn RecordingGate() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    // Takes may come from another device (a phone): follow live updates.
    let version = RwSignal::new(0_u32);
    on_production_change(move |change| {
        if id().is_some_and(|id| change.touches(id)) {
            version.update(|v| *v += 1);
        }
    });
    let gate = Resource::new(
        move || (id(), version.get()),
        |(id, _)| async move {
            match id {
                Some(id) => load_recording_gate(id).await,
                None => Ok(None),
            }
        },
    );
    let finish = ServerAction::<FinishRecording>::new();
    let refusal = RwSignal::new(None::<String>);
    let navigate = use_navigate();
    Effect::new(move |_| match finish.value().get() {
        Some(Ok(answer)) => match answer.message() {
            None => {
                if let Some(id) = id() {
                    navigate(&production_path(id), Default::default());
                }
            }
            Some(message) => {
                refusal.set(Some(message));
                gate.refetch();
            }
        },
        Some(Err(_)) => refusal.set(Some("Terjadi kesalahan di server. Coba lagi.".into())),
        None => {}
    });
    view! {
        <Title text="Recording Gate · AI Video Studio" />
        <Transition fallback=|| {
            view! { <TopBar crumbs=vec!["Produksi", "Recording Gate"] title="Recording Gate" /> }
        }>
            {move || Suspend::new(async move {
                match gate.await {
                    Ok(Some(view)) => view! { <Gate view finish refusal /> }.into_any(),
                    Ok(None) => view! { <GateNotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi", "Recording Gate"] title="Recording Gate" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Recording Gate belum bisa dimuat"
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

/// No such Production, or it has no Story yet.
#[component]
pub(crate) fn GateNotFound() -> impl IntoView {
    view! {
        <TopBar crumbs=vec!["Produksi", "404"] title="Recording Gate tidak ditemukan" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Produksi ini tidak ada, atau belum punya Story."</p>
            <A
                href=PRODUCTIONS_PATH
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke daftar Produksi"
            </A>
        </main>
    }
}

#[component]
fn Gate(
    view: RecordingGateView,
    finish: ServerAction<FinishRecording>,
    refusal: RwSignal<Option<String>>,
) -> impl IntoView {
    let id = view.id;
    let recorded = view.recorded_lines().count();
    let with_take = view.with_take();
    let next = view.next_to_record().map(|line| line.number);
    let rows = view
        .lines
        .iter()
        .map(|line| {
            let next_up = Some(line.number) == next;
            view! { <LineItem production=id line=line.clone() next_up /> }
        })
        .collect_view();
    let total = format!(
        "{} dtk / target {} dtk",
        (view.total_ms + 500) / 1000,
        (view.target_ms + 500) / 1000
    );
    let band = if view.within_tolerance {
        view! { <Badge tone=BadgeTone::Success label="Dalam ±10%" /> }.into_any()
    } else {
        view! { <Badge tone=BadgeTone::Warning label="Di luar ±10%" /> }.into_any()
    };
    let crumbs = vec!["Produksi".to_owned(), view.idea.clone()];
    view! {
        <TopBar crumbs title="Recording Gate" />
        <main data-pencil-id="eYbyw" class="flex flex-1 flex-col gap-[var(--space-6)] overflow-y-auto p-[var(--space-4)] md:p-[var(--space-8)]">
            <PipelineStrip steps=view.pipeline.clone() />
            <div data-pencil-id="fxUI6" class="flex w-full flex-col items-start gap-[var(--space-6)] lg:flex-row">
                <div data-pencil-id="tsRGJ" class="flex w-full min-w-0 flex-1 flex-col gap-[var(--space-4)]">
                    <StoryHead view=view.clone() />
                    <section
                        data-pencil-id="NG9kS"
                        aria-label="Line untuk direkam"
                        class="flex w-full flex-col gap-[10px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                    >
                        <div class="flex w-full flex-wrap items-center justify-between gap-[var(--space-3)]">
                            <div class="flex min-w-0 flex-col gap-[2px]">
                                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                                    "Line untuk direkam"
                                </h2>
                                <p class="text-[13px] text-[color:var(--text-muted)]">
                                    "Story sudah final. Line \"Suara saya\" direkam Anda; Line lain disuarakan TTS setelah Lanjut."
                                </p>
                            </div>
                            <div class="flex flex-col items-end gap-[4px]">
                                <span class="font-[family-name:var(--font-mono)] text-[13px] text-[color:var(--text-primary)]">
                                    {total}
                                </span>
                                {band}
                            </div>
                        </div>
                        <ol class="flex w-full flex-col gap-[10px]">{rows}</ol>
                    </section>
                </div>
                <aside data-pencil-id="WqFOF" class="flex w-full flex-col gap-[var(--space-4)] lg:w-[360px] lg:shrink-0">
                    <Decision
                        id
                        at_gate=view.at_gate
                        recorded
                        with_take
                        next
                        finish
                        refusal
                    />
                    <div data-pencil-id="PY0zr">
                        <Alert
                            tone=AlertTone::Info
                            title="Durasi tidak disesuaikan otomatis"
                            description="Kalau total meleset dari ±10%, rekam ulang lebih cepat atau lambat — atau lanjut saja."
                        />
                    </div>
                </aside>
            </div>
        </main>
    }
}

/// `pKf9J` · the Story's title and facts.
#[component]
fn StoryHead(view: RecordingGateView) -> impl IntoView {
    let target = clock(u32::try_from(view.target_ms).unwrap_or(u32::MAX));
    view! {
        <section
            data-pencil-id="pKf9J"
            class="flex w-full flex-col gap-[var(--space-3)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-story-head border border-[color:var(--border)]"
        >
            <EyebrowTag icon=IconName::CircleCheck label=format!("Story disetujui · Narator: {}", view.narrator) />
            <h2 class="text-[22px] font-medium text-[color:var(--text-primary)]">
                {view.title.clone()}
            </h2>
            <div class="flex flex-wrap gap-[var(--space-2)]">
                <Chip label=view.aspect_ratio.clone() icon=IconName::Smartphone />
                <Chip
                    label=format!("≈ {} dari {target}", clock(u32::try_from(view.total_ms).unwrap_or(u32::MAX)))
                    icon=IconName::Timer
                />
                <Chip label=format!("{} Scene", view.scenes) icon=IconName::Film />
                <Chip label=format!("Narator: {}", view.narrator) icon=IconName::Mic />
            </div>
        </section>
    }
}

/// One Line (`V5LlFQ`): number, Character, text, recorded or TTS, and its
/// take or what it waits for.
#[component]
fn LineItem(production: i64, line: RecordingLineView, next_up: bool) -> impl IntoView {
    let row_class = if next_up {
        "flex w-full flex-wrap items-center gap-[12px] px-[12px] py-[10px] rounded-[var(--radius-md)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] sm:flex-nowrap"
    } else {
        "flex w-full flex-wrap items-center gap-[12px] px-[12px] py-[10px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)] sm:flex-nowrap"
    };
    let character_icon = if line.character.is_some() {
        IconName::User
    } else {
        IconName::Mic
    };
    let voice = if line.recorded {
        view! { <Badge tone=BadgeTone::Accent label="Suara saya" /> }.into_any()
    } else {
        view! { <Badge label=line.voice_label.clone() /> }.into_any()
    };
    let status = match (&line.take, line.recorded) {
        (Some(take), _) => {
            let estimated = take.timing_estimated.then(|| {
                view! {
                    <span data-pencil-id="Dq7iZ" title=TIMING_ESTIMATED_HINT>
                        <Badge tone=BadgeTone::Warning label="Timing perkiraan" />
                    </span>
                }
            });
            view! {
                <span data-pencil-id="cTeio" class="flex flex-col items-end gap-[var(--space-1)]">
                    <AudioPlayer
                        src=Some(take.url.clone())
                        label=format!("Putar take Line {}", line.number)
                        class="w-[170px]"
                    />
                    {estimated}
                </span>
            }
            .into_any()
        }
        (None, true) if next_up => {
            view! { <Badge tone=BadgeTone::Accent label="Berikutnya" /> }.into_any()
        }
        (None, true) => view! { <Badge tone=BadgeTone::Warning label="Belum" /> }.into_any(),
        (None, false) => view! {
            <span class="text-[12px] text-[color:var(--text-muted)]">"TTS setelah Lanjut"</span>
        }
        .into_any(),
    };
    let character = line.character_name();
    let text = if line.recorded {
        view! {
            <A
                href=teleprompter_path(production, line.number)
                attr:class="min-w-[160px] flex-1 text-[14px] leading-[20px] text-[color:var(--text-primary)] hover:text-[color:var(--accent-hover)]"
            >
                {line.text.clone()}
            </A>
        }
        .into_any()
    } else {
        view! {
            <span class="min-w-[160px] flex-1 text-[14px] leading-[20px] text-[color:var(--text-primary)]">
                {line.text.clone()}
            </span>
        }
        .into_any()
    };
    view! {
        <li data-pencil-id="V5LlFQ" class=row_class>
            <span class="font-[family-name:var(--font-mono)] text-[12px] text-[color:var(--text-muted)]">
                {format!("{:02}", line.number)}
            </span>
            <span class="flex shrink-0 items-center gap-[6px] px-[8px] py-[4px] rounded-[var(--radius-xs)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[12px] text-[color:var(--text-secondary)]">
                <Icon name=character_icon size=12 />
                {character}
            </span>
            {text}
            {voice}
            <span class="flex w-[170px] shrink-0 justify-end">{status}</span>
        </li>
    }
}

/// `efp9M` · the gate's decision card.
#[component]
fn Decision(
    id: i64,
    at_gate: bool,
    recorded: usize,
    with_take: usize,
    next: Option<u32>,
    finish: ServerAction<FinishRecording>,
    refusal: RwSignal<Option<String>>,
) -> impl IntoView {
    let all = with_take == recorded;
    let (border, badge) = match (at_gate, all) {
        (false, _) => (
            "border-[color:var(--border)]",
            view! { <Badge tone=BadgeTone::Success label="Rekaman selesai" /> }.into_any(),
        ),
        (true, true) => (
            "border-[color:var(--success)]",
            view! { <Badge tone=BadgeTone::Success label="Semua Line terekam" /> }.into_any(),
        ),
        (true, false) => (
            "border-[color:var(--warning)]",
            view! { <Badge tone=BadgeTone::Warning label="Menunggu rekaman Anda" /> }.into_any(),
        ),
    };
    let record_link = match next {
        Some(number) if at_gate => {
            let label = if with_take == 0 {
                format!("Mulai merekam · Line {number}")
            } else {
                format!("Lanjut merekam · Line {number}")
            };
            Some((teleprompter_path(id, number), label, true))
        }
        _ => None,
    };
    let record_link = record_link.map(|(href, label, primary)| {
        let class = if primary {
            "inline-flex w-full items-center justify-center gap-[8px] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[14px] font-medium text-[color:var(--on-accent)]"
        } else {
            "inline-flex w-full items-center justify-center gap-[8px] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[14px] font-medium text-[color:var(--text-primary)]"
        };
        view! {
            <A href=href attr:class=class>
                <Icon name=IconName::Mic size=16 />
                {label}
            </A>
        }
    });
    let percent = (with_take * 100).checked_div(recorded).unwrap_or(0);
    let can_finish = at_gate && all;
    let description = if at_gate {
        "Pipeline berhenti di sini sampai semua Line \"Suara saya\" terekam. Autopilot tidak bisa melewati gate ini."
    } else {
        "Recording Gate sudah dilewati. Line lain disuarakan TTS."
    };
    view! {
        <section
            data-pencil-id="efp9M"
            class=format!(
                "flex w-full flex-col items-start gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border {border}",
            )
        >
            {badge}
            <h2 class="text-[18px] font-semibold text-[color:var(--text-primary)]">
                "Rekam suara Anda"
            </h2>
            <p class="text-[13px] leading-[19px] text-[color:var(--text-secondary)]">{description}</p>
            <Progress
                label="Terekam"
                value=format!("{with_take} / {recorded} Line")
                percent=u32::try_from(percent).unwrap_or(0)
                name="Line terekam"
            />
            {record_link}
            <form
                class="w-full"
                on:submit=move |ev| {
                    ev.prevent_default();
                    refusal.set(None);
                    finish.dispatch(FinishRecording { id });
                }
            >
                <Button
                    kind=ButtonKind::Secondary
                    button_type="submit"
                    icon=IconName::ArrowRight
                    class="w-full"
                    disabled=Signal::derive(move || !can_finish || finish.pending().get())
                >
                    "Lanjut ke Suara"
                </Button>
            </form>
            <p class="text-[12px] text-[color:var(--text-muted)]">
                "Aktif setelah semua Line \"Suara saya\" terekam."
            </p>
            {move || {
                refusal
                    .get()
                    .map(|message| {
                        view! {
                            <p role="alert" class="text-[13px] text-[color:var(--danger)]">
                                {message}
                            </p>
                        }
                    })
            }}
        </section>
    }
}
