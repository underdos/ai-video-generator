use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, Icon, IconName, PipelineStep, PipelineStepState,
    Progress, TopBar,
};
use crate::final_video::final_video_path;
use crate::idea_gate::idea_gate_path;
use crate::live::on_production_change;
use crate::productions::{
    FailureView, PRODUCTIONS_PATH, ProductionView, RetryProduction, SceneThumbView, StepView,
    load_production, status_label, step_title, storyboard_path,
};
use crate::story_gate::story_gate_path;

/// `/produksi/:id` · S1-14 Produksi · Detail Berjalan (`O1sOtF`): the
/// pipeline steps and their status (with voicing progress, `Line 3 dari
/// 14`, and the voiced duration), the Scene thumbnails, the activity log,
/// and spending. A Dry Run shows the S1-15 banner (`OgKVQ`); a failed
/// Production shows S1-16 (`LUMK3`): the failing step, the error, and
/// *Coba lagi dari langkah ini*. The page reloads whenever this Production
/// changes (US 91).
#[component]
pub fn ProductionDetail() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Production.
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let version = RwSignal::new(0_u32);
    on_production_change(move |change| {
        if id().is_some_and(|id| change.touches(id)) {
            version.update(|v| *v += 1);
        }
    });
    let production = Resource::new(
        move || (id(), version.get()),
        |(id, _)| async move {
            match id {
                Some(id) => load_production(id).await,
                None => Ok(None),
            }
        },
    );
    view! {
        <Title text="Produksi · AI Video Studio" />
        <Transition fallback=|| view! { <TopBar crumbs=vec!["Produksi"] title="Produksi" /> }>
            {move || Suspend::new(async move {
                match production.await {
                    Ok(Some(production)) => view! { <Detail production version /> }.into_any(),
                    Ok(None) => view! { <NotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Produksi" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Produksi belum bisa dimuat"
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
            <p>"Produksi ini tidak ada."</p>
            <A
                href=PRODUCTIONS_PATH
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke daftar Produksi"
            </A>
        </main>
    }
}

fn step_state(state: &str) -> PipelineStepState {
    match state {
        "done" => PipelineStepState::Done,
        "running" => PipelineStepState::Active,
        "waiting" => PipelineStepState::Gate,
        "failed" => PipelineStepState::Failed,
        _ => PipelineStepState::Pending,
    }
}

fn step_meta(step: &StepView) -> String {
    match step.state.as_str() {
        "done" => match (&step.detail, &step.finished_at) {
            (Some(detail), Some(at)) => format!("{detail} · {at}"),
            (Some(detail), None) => detail.clone(),
            (None, Some(at)) => format!("Selesai · {at}"),
            (None, None) => "Selesai".into(),
        },
        "running" => step.detail.clone().unwrap_or_else(|| "Berjalan".into()),
        "waiting" => "Menunggu review Anda".into(),
        "failed" => {
            let detail = step.detail.clone().unwrap_or_else(|| "Gagal".into());
            match step.retries {
                0 => detail,
                n => format!("{detail} · {n}× retry"),
            }
        }
        _ => "Belum dimulai".into(),
    }
}

/// One Scene's thumbnail on the live card: its still (or a placeholder)
/// with `S<n>` and whether it is done, being made, or still to come.
fn scene_thumb(scene: &SceneThumbView) -> impl IntoView + use<> {
    let (frame, icon, icon_class) = match scene.state.as_str() {
        "done" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border border-[color:var(--border)]",
            IconName::Check,
            "text-[color:var(--success)]",
        ),
        "active" => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-gradient-image-placeholder border-2 border-[color:var(--accent)]",
            IconName::LoaderCircle,
            "text-[color:var(--accent-hover)]",
        ),
        _ => (
            "relative flex h-[170px] min-w-0 flex-1 flex-col justify-end overflow-hidden p-[var(--space-2)] rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)]",
            IconName::Hourglass,
            "text-[color:var(--text-muted)]",
        ),
    };
    let label = format!("S{}", scene.number);
    let still = scene.still.clone().map(|src| {
        view! { <img src=src alt="" loading="lazy" class="absolute inset-0 size-full object-cover" /> }
    });
    view! {
        <li class=frame aria-label=format!("Scene {}", scene.number)>
            {still}
            <span class="relative flex w-fit items-center gap-[var(--space-1)] px-[6px] py-[2px] rounded-[var(--radius-xs)] bg-[color-mix(in_srgb,var(--bg)_67%,transparent)]">
                <Icon name=icon size=10 class=icon_class />
                <span class="font-[family-name:var(--font-mono)] text-[10px] text-[color:var(--text-primary)]">
                    {label}
                </span>
            </span>
        </li>
    }
}

fn status_tone(status: &str) -> BadgeTone {
    match status {
        "running" => BadgeTone::Info,
        "waiting" => BadgeTone::Warning,
        "done" => BadgeTone::Success,
        "failed" | "rejected" => BadgeTone::Danger,
        _ => BadgeTone::Neutral,
    }
}

/// S1-16 `qDEr3`: what failed, the error, and the retry from that step.
/// Retrying reloads the page.
#[component]
fn FailureCard(id: i64, failure: FailureView, version: RwSignal<u32>) -> impl IntoView {
    let retry = ServerAction::<RetryProduction>::new();
    let refused = RwSignal::new(false);
    Effect::new(move |_| match retry.value().get() {
        Some(Ok(true)) => version.update(|v| *v += 1),
        Some(_) => refused.set(true),
        None => {}
    });
    let detail = match &failure.at {
        Some(at) => format!("langkah: {} · {at}", failure.step),
        None => format!("langkah: {}", failure.step),
    };
    view! {
        <section
            data-pencil-id="qDEr3"
            aria-labelledby="failure-title"
            class="flex w-full flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-failure-card border border-[color:color-mix(in_srgb,var(--danger)_40%,transparent)]"
        >
            <div data-pencil-id="kkEUq" class="flex w-full items-center gap-[10px]">
                <Icon name=IconName::OctagonAlert size=20 class="text-[color:var(--danger)]" />
                <h2
                    id="failure-title"
                    class="flex-1 text-[length:var(--text-h3)] font-normal text-[color:var(--text-primary)]"
                >
                    {failure.title()}
                </h2>
            </div>
            <pre
                data-pencil-id="h3N113"
                class="w-full whitespace-pre-wrap break-words p-[12px] rounded-[var(--radius-sm)] bg-[var(--bg)] border border-[color:var(--border)] font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] leading-[1.6] text-[color:var(--text-secondary)]"
            >
                {format!("{}\n{detail}", failure.error)}
            </pre>
            <p
                data-pencil-id="jHDng"
                class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]"
            >
                "Coba lagi melanjutkan dari langkah ini. Suara, still, dan visual yang sudah jadi dipakai ulang — tidak dibuat atau ditagih dua kali."
            </p>
            <div data-pencil-id="rnM5R" class="flex flex-wrap gap-[var(--space-2)]">
                <Button
                    icon=IconName::RotateCcw
                    disabled=retry.pending()
                    on:click=move |_| {
                        refused.set(false);
                        retry.dispatch(RetryProduction { id });
                    }
                >
                    {format!("Coba lagi dari {}", failure.step_label)}
                </Button>
                <a
                    href="#aktivitas"
                    data-pencil-id="JmGBh"
                    class="inline-flex items-center justify-center gap-[var(--space-2)] px-[20px] py-[10px] rounded-[var(--radius-pill)] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                >
                    "Lihat log lengkap"
                </a>
            </div>
            <Show when=move || refused.get()>
                <p role="alert" class="text-[length:var(--text-sm)] text-[color:var(--danger)]">
                    "Produksi ini tidak bisa dicoba lagi. Muat ulang halaman untuk melihat statusnya."
                </p>
            </Show>
        </section>
    }
}

#[component]
fn Detail(production: ProductionView, version: RwSignal<u32>) -> impl IntoView {
    let crumb: String = production.idea.chars().take(40).collect();
    let done = production
        .steps
        .iter()
        .filter(|step| step.state == "done")
        .count();
    let current = production
        .steps
        .iter()
        .find(|step| step.slug == production.current_step)
        .cloned();
    // While Lines are being voiced, the bar follows the Lines; otherwise
    // it follows the pipeline steps.
    let voicing_now = current
        .as_ref()
        .is_some_and(|step| step.slug == "voices" && step.state == "running");
    let percent = match &production.voicing {
        Some(voicing) if voicing_now => voicing.percent() as usize,
        _ => done * 100 / production.steps.len().max(1),
    };
    // The Story Gate is open while the Story waits there or is being revised.
    let story_gate = (production.current_step == "story")
        .then_some(current.as_ref())
        .flatten()
        .and_then(|step| {
            let revising = step.detail.as_deref().is_some_and(|d| d.starts_with("Revisi"));
            match step.state.as_str() {
                "waiting" => Some("Buka Story Gate"),
                "running" if revising => Some("Lihat revisi Story"),
                _ => None,
            }
        })
        .map(|label| {
            view! {
                <A
                    href=story_gate_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    {label}
                </A>
            }
        });
    // The Idea Gate is open while research runs or its Ideas wait.
    let idea_gate = (production.current_step == "idea")
        .then_some(current.as_ref())
        .flatten()
        .and_then(|step| {
            let researching = step.detail.as_deref().is_some_and(|d| d.starts_with("Riset"));
            match step.state.as_str() {
                "waiting" => Some("Buka Idea Gate"),
                "running" | "pending" if researching => Some("Lihat riset tren"),
                _ => None,
            }
        })
        .map(|label| {
            view! {
                <A
                    href=idea_gate_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    {label}
                </A>
            }
        });
    let now_title = match production.status.as_str() {
        "done" => "Final Video siap".to_owned(),
        "rejected" if production.current_step == "idea" => {
            "Semua Idea ditolak · Produksi dihentikan".to_owned()
        }
        "rejected" => "Story ditolak · Produksi dihentikan".to_owned(),
        _ => current.as_ref().map_or_else(
            || "Menunggu".to_owned(),
            |step| step_title(&step.slug, &step.state).to_owned(),
        ),
    };
    let now_label = current.as_ref().map(step_meta).unwrap_or_default();
    // The Storyboard Gate is answered on its own screen (US 64).
    let storyboard_link = (production.status == "waiting"
        && production.current_step == "storyboard")
        .then(|| {
            view! {
                <A
                    href=storyboard_path(production.id)
                    attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
                >
                    "Buka Storyboard Gate"
                </A>
            }
        });
    // A finished Production is delivered on its own screen (S1-17).
    let final_video_link = (production.status == "done").then(|| {
        view! {
            <A
                href=final_video_path(production.id)
                attr:class="inline-flex w-fit items-center gap-[var(--space-2)] px-[14px] py-[6px] rounded-[var(--radius-pill)] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-sm)] font-medium text-[color:var(--on-accent)]"
            >
                "Buka Final Video & Publish Kit"
            </A>
        }
    });
    let steps = production
        .steps
        .iter()
        .map(|step| {
            view! {
                <PipelineStep
                    state=step_state(&step.state)
                    title=step_title(&step.slug, &step.state)
                    meta=step_meta(step)
                />
            }
        })
        .collect_view();
    let activity = production
        .activity
        .iter()
        .map(|entry| {
            view! {
                <li class="flex w-full items-center gap-[var(--space-3)] py-[10px] border-t border-[color:var(--border)]">
                    <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                        {entry.time.clone()}
                    </span>
                    <span class="flex-1 text-[length:var(--text-sm)] text-[color:var(--text-secondary)]">
                        {entry.message.clone()}
                    </span>
                </li>
            }
        })
        .collect_view();
    let spending = production
        .spending
        .iter()
        .map(|(label, amount)| {
            view! {
                <div class="flex w-full justify-between text-[length:var(--text-xs)]">
                    <span class="text-[color:var(--text-muted)]">{label.clone()}</span>
                    <span class="font-[family-name:var(--font-mono)] text-[color:var(--text-secondary)]">
                        {amount.clone()}
                    </span>
                </div>
            }
        })
        .collect_view();
    let scenes = (!production.scenes.is_empty()).then(|| {
        let thumbs = production.scenes.iter().map(scene_thumb).collect_view();
        view! {
            <ul data-pencil-id="zxzFz" aria-label="Scene" class="flex w-full gap-[10px]">
                {thumbs}
            </ul>
        }
    });
    let live = (production.status == "running").then(|| {
        view! {
            <span data-pencil-id="Q0ze3V" class="flex shrink-0 items-center gap-[6px]">
                <span
                    class="size-[8px] rounded-full bg-[var(--accent)] shadow-[0_0_8px_var(--accent-glow)]"
                    aria-hidden="true"
                ></span>
                <span class="text-[length:var(--text-2xs)] font-semibold tracking-[1px] text-[color:var(--accent-hover)]">
                    "LIVE"
                </span>
            </span>
        }
    });
    let dry_run_banner = production.dry_run.then(|| {
        view! {
            <Alert
                tone=AlertTone::Info
                icon=IconName::FlaskConical
                title="Dry Run — semua provider memakai stand-in"
                description="Visual placeholder, suara sintetis lokal, video warna polos. Seluruh langkah dan Review Gate berjalan seperti produksi asli, tanpa biaya."
            />
        }
    });
    let row = |key: &'static str, value: String| {
        view! {
            <div class="flex w-full justify-between gap-[var(--space-3)] text-[length:var(--text-xs)]">
                <span class="text-[color:var(--text-muted)]">{key}</span>
                <span class="text-right text-[color:var(--text-secondary)]">{value}</span>
            </div>
        }
    };

    // A failed Production shows the failure card instead (S1-16).
    let now_card = (production.status != "failed").then(move || {
        view! {
            <section
                data-pencil-id="YQfxQ"
                class="flex flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] bg-gradient-live-card border border-[color:var(--accent-border)]"
            >
                <div class="flex w-full items-center justify-between gap-[var(--space-3)]">
                    <h2 class="text-[length:var(--text-h3)] font-normal text-[color:var(--text-primary)]">
                        {now_title}
                    </h2>
                    {live}
                </div>
                <Progress
                    label=now_label
                    value=format!("{percent}%")
                    percent=percent as u32
                />
                {scenes}
                {idea_gate}
                {story_gate}
                {storyboard_link}
                {final_video_link}
            </section>
        }
        .into_any()
    });

    view! {
        <div data-pencil-id="O1sOtF" class="flex min-h-0 flex-1 flex-col">
            <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title=production.idea.clone() />
            <main
                data-pencil-id="A5Tih1"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                {dry_run_banner}
                {production
                    .failure
                    .clone()
                    .map(|failure| {
                        view! { <FailureCard id=production.id failure version /> }.into_any()
                    })}
                <div data-pencil-id="L8UHHW" class="flex w-full items-start gap-[var(--space-5)]">
                    <section
                        data-pencil-id="cztle"
                        aria-labelledby="pipeline-title"
                        class="flex w-[300px] shrink-0 flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                    >
                        <h2
                            id="pipeline-title"
                            class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                        >
                            "Pipeline"
                        </h2>
                        <ol class="flex flex-col">{steps}</ol>
                    </section>
                    <div data-pencil-id="jwsBA" class="flex min-w-0 flex-1 flex-col gap-[var(--space-4)]">
                        {now_card}
                        <section
                            id="aktivitas"
                            data-pencil-id="R1ThGC"
                            aria-labelledby="activity-title"
                            class="flex flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            <h2
                                id="activity-title"
                                class="pb-[var(--space-2)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                            >
                                "Aktivitas"
                            </h2>
                            <ul class="flex flex-col">{activity}</ul>
                        </section>
                    </div>
                    <div data-pencil-id="fWKTE" class="flex w-[280px] shrink-0 flex-col gap-[var(--space-4)]">
                        <section
                            data-pencil-id="MNX6O"
                            aria-label="Produksi"
                            class="flex flex-col items-start gap-[var(--space-3)] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            {if production.paused {
                                view! { <Badge tone=BadgeTone::Danger label="Dijeda · batas" /> }
                                    .into_any()
                            } else {
                                view! {
                                    <Badge
                                        tone=status_tone(&production.status)
                                        label=status_label(&production.status, production.dry_run)
                                    />
                                }
                                    .into_any()
                            }}
                            {row("Niche", production.niche_name.clone())}
                            {row("Format", production.format_label.clone())}
                            {row("Dimulai", format!("{} · manual", production.started_at))}
                            {row("Review Gate", "Ide · Story · Storyboard".to_owned())}
                        </section>
                        <section
                            data-pencil-id="ODv0C"
                            aria-labelledby="budget-title"
                            class="flex flex-col gap-[10px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                        >
                            <div class="flex w-full items-end justify-between">
                                <h2
                                    id="budget-title"
                                    class="text-[length:var(--text-xs)] font-normal text-[color:var(--text-muted)]"
                                >
                                    "Video Budget"
                                </h2>
                                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                                    {format!("{} / {}", production.spent, production.video_budget)}
                                </span>
                            </div>
                            <div class="h-[6px] w-full rounded-[var(--radius-pill)] bg-[var(--surface-3)]">
                                <div
                                    class="h-full rounded-[var(--radius-pill)] bg-[var(--accent)]"
                                    style=format!("width: {}%", production.budget_percent)
                                ></div>
                            </div>
                            {spending}
                        </section>
                    </div>
                </div>
            </main>
        </div>
    }
}
