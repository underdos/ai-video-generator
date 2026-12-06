use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_query_map};

use super::Productions;
use crate::components::{
    Alert, AlertTone, Button, Chip, IconName, Input, Modal, ModalBody, ModalFooter, OptionGroup,
    Segment, SegmentedControl, Select, Textarea, ToggleRow,
};
use crate::idea_gate::idea_gate_path;
use crate::niche_style::{list_voice_choices, voice_option_groups};
use crate::niches::{
    DURATION_STEP_SECONDS, HORIZONTAL, MAX_DURATION_SECONDS, MIN_DURATION_SECONDS, NEW_NICHE_PATH,
    VERTICAL, duration_label,
};
use crate::productions::{
    NewProductionForm, NicheChoice, PRODUCTIONS_PATH, ProductionFieldError, StartProduction,
    StartProductionOutcome, new_production_choices, production_path,
};

/// `/produksi/baru` · S1-10 Produksi Baru · Modal (`lkV41`) over the
/// Production list.
#[component]
pub fn NewProduction() -> impl IntoView {
    let choices = Resource::new(|| (), |()| new_production_choices());
    view! {
        <Title text="Produksi Baru · AI Video Studio" />
        <Productions />
        <Modal
            title="Produksi Baru"
            description="Mulai dari ide Anda sendiri, atau biarkan riset tren mengusulkan Idea."
            close_href=PRODUCTIONS_PATH
            width=560
        >
            <Suspense fallback=|| {
                view! {
                    <ModalBody>
                        <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                            "Memuat Niche…"
                        </p>
                    </ModalBody>
                }
            }>
                {move || Suspend::new(async move {
                    match choices.await {
                        Ok(choices) if choices.is_empty() => view! { <NoNiche /> }.into_any(),
                        Ok(choices) => view! { <StartForm choices /> }.into_any(),
                        Err(_) => {
                            view! {
                                <ModalBody>
                                    <Alert
                                        tone=AlertTone::Danger
                                        title="Niche belum bisa dimuat"
                                        description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                    />
                                </ModalBody>
                            }
                                .into_any()
                        }
                    }
                })}
            </Suspense>
        </Modal>
    }
}

#[component]
fn NoNiche() -> impl IntoView {
    view! {
        <ModalBody>
            <Alert
                tone=AlertTone::Info
                title="Belum ada Niche"
                description="Setiap Produksi dibuat dalam satu Niche. Buat Niche dulu."
            />
        </ModalBody>
        <ModalFooter>
            <CancelLink />
            <a
                href=NEW_NICHE_PATH
                class="inline-flex items-center justify-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]"
            >
                "Buat Niche"
            </a>
        </ModalFooter>
    }
}

#[component]
fn CancelLink() -> impl IntoView {
    view! {
        <a
            data-pencil-id="rSF1B"
            href=PRODUCTIONS_PATH
            class="inline-flex items-center justify-center rounded-[var(--radius-pill)] px-[20px] py-[10px] text-[length:var(--text-body)] font-medium text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)]"
        >
            "Batal"
        </a>
    }
}

#[component]
fn StartForm(choices: Vec<NicheChoice>) -> impl IntoView {
    // `?riset=1&niche=<id>` (from *Riset Sekarang*) preselects trend research
    // and a Niche; `?niche=<id>&ide=<text>` a Niche and an Idea.
    let query = use_query_map();
    let asked = query.with_untracked(|query| query.get("niche"));
    let first = choices
        .iter()
        .find(|niche| asked.as_deref() == Some(niche.id.to_string().as_str()))
        .unwrap_or(&choices[0])
        .clone();
    let options: Vec<(String, String)> = choices
        .iter()
        .map(|niche| (niche.id.to_string(), niche.name.clone()))
        .collect();
    let choices = StoredValue::new(choices);

    let niche_id = RwSignal::new(first.id.to_string());
    // Where the Idea comes from: the Operator, or trend research.
    let research = RwSignal::new(query.with_untracked(|query| query.get("riset").is_some()));
    // `?ide=<text>` (from an expired Final Video) fills in the Idea.
    let idea = RwSignal::new(query.with_untracked(|query| query.get("ide").unwrap_or_default()));
    let editing = RwSignal::new(false);
    let aspect_ratio = RwSignal::new(first.aspect_ratio);
    let duration = RwSignal::new(first.duration_seconds);
    let budget = RwSignal::new(first.video_budget);
    let language = RwSignal::new(first.language);
    let niche_voice = RwSignal::new(first.narrator_voice);
    // "" keeps the Niche's Narrator voice.
    let voice_id = RwSignal::new(String::new());
    let dry_run = RwSignal::new(false);

    // Choosing another Niche brings back that Niche's defaults.
    Effect::new(move |previous: Option<String>| {
        let id = niche_id.get();
        if previous.is_some_and(|previous| previous != id) {
            let chosen = choices.with_value(|choices| {
                choices
                    .iter()
                    .find(|niche| niche.id.to_string() == id)
                    .cloned()
            });
            if let Some(niche) = chosen {
                aspect_ratio.set(niche.aspect_ratio);
                duration.set(niche.duration_seconds);
                budget.set(niche.video_budget);
                language.set(niche.language);
                niche_voice.set(niche.narrator_voice);
                voice_id.set(String::new());
                editing.set(false);
            }
        }
        id
    });

    // The voices to choose from, grouped by provider, listed once the
    // overrides are opened.
    let voices = Resource::new(
        move || editing.get().then(|| language.get()),
        |language| async move {
            match language {
                Some(language) => list_voice_choices(language).await.unwrap_or_default(),
                None => Vec::new(),
            }
        },
    );
    let voice_options = Signal::derive(move || {
        let default = match niche_voice.get() {
            Some(name) => format!("Default Niche · {name}"),
            None => "Default Niche".to_owned(),
        };
        vec![(String::new(), default)]
    });
    let voice_groups = Signal::derive(move || {
        voices.with(|groups| {
            voice_option_groups(groups.as_deref().unwrap_or_default(), |voice| {
                voice.name.clone()
            })
        })
    });
    let voice_name = move || {
        let id = voice_id.get();
        if id.is_empty() {
            return niche_voice.get();
        }
        voice_groups
            .get()
            .into_iter()
            .flat_map(|group| group.options)
            .find(|(option, _)| *option == id)
            .map(|(_, name)| name)
    };

    let start = ServerAction::<StartProduction>::new();
    let outcome = move || start.value().get().and_then(Result::ok);
    let errors = Memo::new(move |_| match outcome() {
        Some(StartProductionOutcome::Invalid(errors)) => errors,
        _ => Vec::new(),
    });
    let error = move |field: ProductionFieldError, message: &'static str| {
        Signal::derive(move || {
            errors
                .with(|errors| errors.contains(&field))
                .then(|| message.to_owned())
        })
    };
    let navigate = use_navigate();
    Effect::new(move |_| {
        if let Some(StartProductionOutcome::Started { id }) = outcome() {
            let path = if research.get_untracked() {
                idea_gate_path(id)
            } else {
                production_path(id)
            };
            navigate(&path, Default::default());
        }
    });
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        start.dispatch(StartProduction {
            form: NewProductionForm {
                niche_id: niche_id.get().parse().unwrap_or_default(),
                research: research.get(),
                idea: idea.get(),
                override_format: editing.get(),
                aspect_ratio: aspect_ratio.get(),
                duration_seconds: duration.get(),
                video_budget: budget.get(),
                narrator_voice_id: voice_id.get(),
                narrator_voice_name: voice_name().unwrap_or_default(),
                dry_run: dry_run.get(),
            },
        });
    };
    let failure = move || {
        let server_error = start.value().with(|v| matches!(v, Some(Err(_))));
        let niche_gone = errors.with(|errors| errors.contains(&ProductionFieldError::Niche));
        (server_error || niche_gone).then(|| {
            let description = if niche_gone {
                "Niche ini sudah tidak ada. Pilih Niche lain."
            } else {
                "Terjadi kesalahan di server. Coba lagi sebentar lagi."
            };
            view! {
                <Alert tone=AlertTone::Danger title="Produksi belum dimulai" description=description />
            }
        })
    };
    let aspect_icon = move || {
        if aspect_ratio.get() == HORIZONTAL {
            IconName::Monitor
        } else {
            IconName::Smartphone
        }
    };

    view! {
        <form novalidate on:submit=on_submit class="flex min-h-0 flex-col">
            <ModalBody>
                <div data-pencil-id="G5lb5g">
                    <SegmentedControl label="Sumber Idea">
                        <Segment
                            label="Ide sendiri"
                            icon=IconName::Pencil
                            active=Signal::derive(move || !research.get())
                            on_select=Callback::new(move |()| research.set(false))
                        />
                        <Segment
                            label="Riset tren"
                            icon=IconName::TrendingUp
                            active=Signal::derive(move || research.get())
                            on_select=Callback::new(move |()| research.set(true))
                        />
                    </SegmentedControl>
                </div>
                {failure}
                <Select label="Niche" name="niche_id" value=niche_id options=options />
                <Show
                    when=move || !research.get()
                    fallback=|| {
                        view! {
                            <p class="text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]">
                                "Claude membaca berita & diskusi terkini dan YouTube, lalu mengusulkan 5 Idea dengan Trend Evidence. Anda memilih di Idea Gate."
                            </p>
                        }
                    }
                >
                    <Textarea
                        label="Idea"
                        name="idea"
                        value=idea
                        placeholder="Mis. Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam dari penumpang yang sama."
                        error=error(ProductionFieldError::Idea, "Tulis Idea untuk Produksi ini.")
                    />
                </Show>
                <section
                    data-pencil-id="PoFcy"
                    aria-labelledby="format-override-title"
                    class="flex flex-col gap-[10px] p-[14px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
                >
                    <div class="flex w-full items-center justify-between">
                        <h3
                            id="format-override-title"
                            class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
                        >
                            {move || {
                                if editing.get() {
                                    "Format untuk Produksi ini"
                                } else {
                                    "Format (default dari Niche)"
                                }
                            }}
                        </h3>
                        <button
                            type="button"
                            aria-expanded=move || editing.get().to_string()
                            class="cursor-pointer text-[length:var(--text-sm)] font-medium text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
                            on:click=move |_| editing.update(|on| *on = !*on)
                        >
                            {move || if editing.get() { "Selesai" } else { "Ubah" }}
                        </button>
                    </div>
                    <div class="flex flex-wrap gap-[var(--space-2)]">
                        {move || {
                            view! {
                                <Chip label=aspect_ratio.get() icon=aspect_icon() />
                                <Chip label=duration_label(duration.get()) icon=IconName::Timer />
                                <Chip label=format!("Budget ${}", budget.get()) icon=IconName::Wallet />
                                {voice_name()
                                    .map(|name| view! { <Chip label=name icon=IconName::Mic /> })}
                            }
                        }}
                    </div>
                    <Show when=move || editing.get()>
                        <FormatEditor
                            aspect_ratio
                            duration
                            budget
                            voice_id
                            voice_options
                            voice_groups
                            duration_error=error(
                                ProductionFieldError::Duration,
                                "Durasi harus 15 detik sampai 3 menit.",
                            )
                            budget_error=error(
                                ProductionFieldError::VideoBudget,
                                "Isi budget dalam dolar, lebih dari $0.",
                            )
                        />
                    </Show>
                </section>
                <div data-pencil-id="fKfKJ">
                    <ToggleRow
                        id="dry_run"
                        title="Dry Run"
                        description="Pakai provider stand-in, tanpa biaya. Untuk mencoba konfigurasi Niche."
                        checked=dry_run
                    />
                </div>
            </ModalBody>
            <ModalFooter>
                <CancelLink />
                <Button button_type="submit" icon=IconName::Play disabled=start.pending()>
                    {move || if research.get() { "Mulai Riset" } else { "Mulai Produksi" }}
                </Button>
            </ModalFooter>
        </form>
    }
}

/// The per-Production Format, Video Budget, and Narrator voice overrides.
#[component]
fn FormatEditor(
    aspect_ratio: RwSignal<String>,
    duration: RwSignal<u32>,
    budget: RwSignal<String>,
    voice_id: RwSignal<String>,
    voice_options: Signal<Vec<(String, String)>>,
    voice_groups: Signal<Vec<OptionGroup>>,
    duration_error: Signal<Option<String>>,
    budget_error: Signal<Option<String>>,
) -> impl IntoView {
    view! {
        <div class="flex flex-col gap-[var(--space-3)] pt-[var(--space-1)]">
            <SegmentedControl label="Aspect ratio">
                <Segment
                    label="9:16 Vertikal"
                    icon=IconName::Smartphone
                    active=Signal::derive(move || aspect_ratio.get() == VERTICAL)
                    on_select=Callback::new(move |()| aspect_ratio.set(VERTICAL.to_owned()))
                />
                <Segment
                    label="16:9 Horizontal"
                    icon=IconName::Monitor
                    active=Signal::derive(move || aspect_ratio.get() == HORIZONTAL)
                    on_select=Callback::new(move |()| aspect_ratio.set(HORIZONTAL.to_owned()))
                />
            </SegmentedControl>
            <div class="flex flex-col gap-[6px]">
                <div class="flex w-full justify-between">
                    <label
                        for="override_duration"
                        class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]"
                    >
                        "Durasi target"
                    </label>
                    <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                        {move || duration_label(duration.get())}
                    </span>
                </div>
                <input
                    id="override_duration"
                    type="range"
                    min=MIN_DURATION_SECONDS
                    max=MAX_DURATION_SECONDS
                    step=DURATION_STEP_SECONDS
                    value=duration.get_untracked()
                    prop:value=move || duration.get().to_string()
                    on:input=move |ev| {
                        if let Ok(seconds) = event_target_value(&ev).parse() {
                            duration.set(seconds);
                        }
                    }
                    aria-valuetext=move || duration_label(duration.get())
                    class="h-[20px] w-full cursor-pointer accent-[var(--accent)]"
                />
                <p class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden">
                    {move || duration_error.get()}
                </p>
            </div>
            <Input
                label="Video Budget (USD)"
                name="override_budget"
                value=budget
                error=budget_error
            />
            <Select
                label="Suara Narator"
                name="override_narrator_voice"
                value=voice_id
                options=voice_options
                groups=voice_groups
            />
        </div>
    }
}
