use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

use super::niche_editor::{Card, NicheNotFound, NicheTab, NicheTabs};
use crate::components::{
    Alert, AlertTone, AudioPlayer, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon,
    IconName, Input, Select, ToggleRow, TopBar,
};
use crate::niche_style::{
    CheckMusicFolder, EstimateBasis, IMAGE_MENU_PENCIL_ID, IMAGE_SELECT_PENCIL_ID, ModelGroupView,
    MusicFolderCheck, NarratorVoiceForm, NicheStyleEditorData, NicheStyleFieldError,
    NicheStyleForm, OPERATOR_VOICE, SETTINGS_PATH, SaveNicheStyle, SaveNicheStyleOutcome,
    VIDEO_SELECT_PENCIL_ID, VoiceGroupState, VoiceGroupView, VoiceOption, VoiceProviderKind,
    image_option_groups, list_voice_choices, load_niche_style, made_on_demand, model_note,
    model_option_groups, voice_provider_title,
};
use crate::niches::language_name;

/// `/niche/:id/gaya-suara` · S1-08 Niche Editor · Gaya & Suara (`GnNQG`).
#[component]
pub fn EditNicheStyle() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Niche.
    let id = move || {
        params.with(|p| {
            p.get("id")
                .and_then(|id| id.parse::<i64>().ok())
                .unwrap_or(-1)
        })
    };
    let data = Resource::new(id, load_niche_style);
    view! {
        <Title text="Gaya & Suara · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Niche"] title="Niche" /> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(Some(data)) => view! { <StyleForm id=id() data /> }.into_any(),
                    Ok(None) => view! { <NicheNotFound /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Niche"] title="Niche" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Niche tidak bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            </main>
                        }
                            .into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[component]
fn StyleForm(id: i64, data: NicheStyleEditorData) -> impl IntoView {
    let NicheStyleEditorData {
        niche_name,
        language,
        style,
        visual_styles,
        image_models,
        video_models,
        caption_styles,
        music_library,
        quality_check_attempt_choices,
        estimate_basis,
    } = data;

    let visual_style = RwSignal::new(style.visual_style);
    let image_model = RwSignal::new(style.image_model);
    let video_model = RwSignal::new(style.video_model);
    let voice = RwSignal::new(style.narrator_voice);
    let captions = RwSignal::new(style.captions);
    let caption_style = RwSignal::new(style.caption_style);
    let music_folder = RwSignal::new(style.music_folder);
    let music_check = RwSignal::new(music_library);
    let quality_check = RwSignal::new(style.quality_check);
    let saved_attempts = style.quality_check_attempts;
    let quality_attempts = RwSignal::new(saved_attempts.to_string());

    let form = move || NicheStyleForm {
        visual_style: visual_style.get(),
        image_model: image_model.get(),
        narrator_voice: voice.get(),
        captions: captions.get(),
        caption_style: caption_style.get(),
        music_folder: music_folder.get(),
        video_model: video_model.get(),
        quality_check: quality_check.get(),
        quality_check_attempts: quality_attempts.get().parse().unwrap_or(saved_attempts),
    };

    let save = ServerAction::<SaveNicheStyle>::new();
    let outcome = move || save.value().get().and_then(Result::ok);
    let errors = Memo::new(move |_| match outcome() {
        Some(SaveNicheStyleOutcome::Invalid(errors)) => errors,
        _ => Vec::new(),
    });
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        save.dispatch(SaveNicheStyle { id, style: form() });
    };
    let status = move || {
        if save.value().with(|v| matches!(v, Some(Err(_)))) {
            return Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Gaya & Suara belum tersimpan"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            });
        }
        match outcome()? {
            SaveNicheStyleOutcome::Saved => Some(view! {
                <Alert
                    tone=AlertTone::Success
                    title="Gaya & Suara tersimpan"
                    description="Perubahan berlaku untuk Produksi berikutnya."
                />
            }),
            SaveNicheStyleOutcome::Invalid(_) => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Gaya & Suara belum tersimpan"
                    description="Periksa kolom yang ditandai merah."
                />
            }),
            SaveNicheStyleOutcome::NotFound => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche tidak ditemukan"
                    description="Niche ini sudah tidak ada."
                />
            }),
        }
    };
    let image_model_error = Signal::derive(move || {
        errors
            .with(|e| e.contains(&NicheStyleFieldError::ImageModel))
            .then(|| "Pilih salah satu model gambar yang tersedia.".to_owned())
    });
    let video_model_error = Signal::derive(move || {
        errors
            .with(|e| e.contains(&NicheStyleFieldError::VideoModel))
            .then(|| "Pilih salah satu model video yang tersedia.".to_owned())
    });
    let music_error = Signal::derive(move || {
        errors.with(|errors| {
            errors.iter().find_map(|error| match error {
                NicheStyleFieldError::MusicFolder(problem) => Some(problem.message().to_owned()),
                _ => None,
            })
        })
    });

    view! {
        <form
            novalidate
            on:submit=on_submit
            data-pencil-id="GnNQG"
            class="flex min-h-0 flex-1 flex-col"
        >
            <TopBar crumbs=vec!["Niche".to_owned(), niche_name.clone()] title=niche_name>
                <Button button_type="submit" icon=IconName::Check disabled=save.pending()>
                    "Simpan"
                </Button>
            </TopBar>
            <main
                data-pencil-id="Wez9q"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                <NicheTabs id=Some(id) active=NicheTab::Style />
                {status}
                <VisualStyleCard
                    visual_style
                    visual_styles
                    image_model
                    image_models
                    image_model_error
                    video_model
                    video_models
                    video_model_error
                    estimate_basis
                />
                <div data-pencil-id="jHdhM" class="flex w-full flex-wrap gap-[var(--space-5)]">
                    <NarratorCard language voice />
                    <CaptionsCard captions caption_style caption_styles />
                </div>
                <QualityCheckCard
                    enabled=quality_check
                    attempts=quality_attempts
                    choices=quality_check_attempt_choices
                />
                <MusicCard music_folder music_check save_error=music_error />
            </main>
        </form>
    }
}

/// S1-08 `HDEvw` · Gaya visual: the style presets and the models.
#[component]
fn VisualStyleCard(
    visual_style: RwSignal<String>,
    visual_styles: Vec<(String, String)>,
    image_model: RwSignal<String>,
    image_models: Vec<ModelGroupView>,
    image_model_error: Signal<Option<String>>,
    video_model: RwSignal<String>,
    video_models: Vec<ModelGroupView>,
    video_model_error: Signal<Option<String>>,
    estimate_basis: EstimateBasis,
) -> impl IntoView {
    let image_groups = image_option_groups(&image_models);
    let video_groups = model_option_groups(&video_models, &estimate_basis.clip_unit());
    let image_note = move || image_model.with(|id| model_note(&image_models, id));
    let video_note = move || video_model.with(|id| model_note(&video_models, id));
    let preset = move |(slug, name): (String, String)| {
        let this = slug.clone();
        let selected = Memo::new(move |_| visual_style.with(|v| *v == this));
        let preview_class = move || {
            if selected.get() {
                "flex h-[300px] w-full flex-col p-[10px] rounded-[var(--radius-md)] bg-gradient-image-placeholder border-2 border-[color:var(--accent)] shadow-[0_0_24px_var(--accent-glow)]"
            } else {
                "flex h-[300px] w-full flex-col p-[10px] rounded-[var(--radius-md)] bg-gradient-image-placeholder border border-[color:var(--border)] group-hover:border-[color:var(--border-strong)]"
            }
        };
        let name_class = move || {
            if selected.get() {
                "text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)]"
            } else {
                "text-[length:var(--text-sm)] text-[color:var(--text-secondary)]"
            }
        };
        view! {
            <button
                type="button"
                aria-pressed=move || selected.get().to_string()
                on:click=move |_| visual_style.set(slug.clone())
                class="group flex min-w-[160px] flex-1 cursor-pointer flex-col gap-[10px] text-left"
            >
                <span class=preview_class>
                    <span class=move || {
                        if selected.get() {
                            "flex size-[22px] items-center justify-center rounded-[var(--radius-pill)] bg-[var(--accent)] text-[color:var(--on-accent)]"
                        } else {
                            "hidden"
                        }
                    }>
                        <Icon name=IconName::Check size=12 />
                    </span>
                </span>
                <span class=name_class>{name}</span>
            </button>
        }
    };
    view! {
        <Card
            pencil_id="HDEvw"
            title="Gaya visual"
            description="Dipakai untuk Character Reference, still Storyboard, dan Motion Clip."
        >
            <div data-pencil-id="K6Y0KN" class="flex w-full flex-wrap gap-[14px]">
                {visual_styles.into_iter().map(preset).collect_view()}
            </div>
            <div data-pencil-id="oErSP" class="flex w-full flex-wrap gap-[var(--space-4)]">
                <div
                    data-pencil-id="Wzui9"
                    class="flex min-w-[240px] flex-1 flex-col gap-[var(--space-1)]"
                >
                    <Select
                        label="Model gambar"
                        name="image_model"
                        value=image_model
                        options=Vec::new()
                        groups=image_groups
                        pencil_id=IMAGE_SELECT_PENCIL_ID
                        menu_pencil_id=IMAGE_MENU_PENCIL_ID
                    />
                    <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)] empty:hidden">
                        {image_note}
                    </p>
                    <p
                        data-pencil-id="d3i15n"
                        class="text-[length:var(--text-xs)] leading-[1.4] text-[color:var(--text-muted)]"
                    >
                        {estimate_basis.image_note()}
                    </p>
                    <p class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden">
                        {move || image_model_error.get()}
                    </p>
                </div>
                <div
                    data-pencil-id="hXFIy"
                    class="flex min-w-[240px] flex-1 flex-col gap-[var(--space-1)]"
                >
                    <Select
                        label="Model video (Motion Clip)"
                        name="video_model"
                        value=video_model
                        options=vec![
                            (String::new(), "Tanpa Motion Clip · Animated Still saja".to_owned()),
                        ]
                        groups=video_groups
                        pencil_id=VIDEO_SELECT_PENCIL_ID
                    />
                    <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)] empty:hidden">
                        {video_note}
                    </p>
                    // No node of its own; the video model's (S7-03).
                    <p
                        data-pencil-id="hXFIy"
                        class="text-[length:var(--text-xs)] leading-[1.4] text-[color:var(--text-muted)]"
                    >
                        {estimate_basis.video_note()}
                    </p>
                    <p class="text-[length:var(--text-xs)] text-[color:var(--danger)] empty:hidden">
                        {move || video_model_error.get()}
                    </p>
                </div>
            </div>
        </Card>
    }
}

/// S1-08 `zrgxE` / S6-04 `qyqAT` · Suara Narator: the voices for the
/// Niche's language, grouped by provider (ElevenLabs, Azure Speech), each
/// with a preview. The provider is saved with the voice.
#[component]
fn NarratorCard(language: String, voice: RwSignal<Option<NarratorVoiceForm>>) -> impl IntoView {
    let language_label = language_name(&language);
    let voices = Resource::new(move || language.clone(), list_voice_choices);
    let list = move |outcome: Result<Vec<VoiceGroupView>, ServerFnError>| {
        let Ok(groups) = outcome else {
            return view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Daftar suara tidak bisa dimuat"
                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                />
            }
            .into_any();
        };
        // A saved voice its provider no longer offers stays visible.
        let saved = voice.get_untracked().filter(|saved| {
            !groups
                .iter()
                .any(|group| group.voices().iter().any(|option| option.id == saved.id))
        });
        view! {
            <div role="radiogroup" aria-label="Suara Narator" class="flex flex-col gap-[var(--space-4)]">
                {groups
                    .into_iter()
                    .map(|group| {
                        let missing = saved
                            .clone()
                            .filter(|saved| {
                                voice_provider_title(&saved.id) == group.provider.title()
                            })
                            .map(|saved| VoiceOption {
                                id: saved.id,
                                name: saved.name,
                                description: format!(
                                    "Tidak ada lagi di daftar {}",
                                    group.provider.title(),
                                ),
                                preview_url: None,
                            });
                        view! { <VoiceGroupList group missing language_label voice /> }
                    })
                    .collect_view()}
            </div>
        }
        .into_any()
    };
    view! {
        <section
            data-pencil-id="zrgxE"
            class="flex min-w-[360px] flex-1 flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex flex-col gap-[var(--space-1)]">
                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                    "Suara Narator"
                </h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Pilih penyedia dan suaranya. Penyedia ikut tersimpan bersama suara."
                </p>
            </div>
            <Suspense fallback=|| {
                view! {
                    <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "Memuat daftar suara…"
                    </p>
                }
            }>{move || Suspend::new(async move { list(voices.await) })}</Suspense>
        </section>
    }
}

/// S6-04 `KKXaG` / `hhSVo` · one provider's group: its heading and price
/// badge, then its voices, or why it has none.
#[component]
fn VoiceGroupList(
    group: VoiceGroupView,
    /// The saved voice, when the provider no longer lists it.
    missing: Option<VoiceOption>,
    language_label: &'static str,
    voice: RwSignal<Option<NarratorVoiceForm>>,
) -> impl IntoView {
    let provider = group.provider;
    let (pencil_id, tone) = match provider {
        VoiceProviderKind::ElevenLabs => ("KKXaG", BadgeTone::Neutral),
        VoiceProviderKind::Azure => ("hhSVo", BadgeTone::Success),
        VoiceProviderKind::Operator => ("Jnc8t", BadgeTone::Accent),
    };
    let body = match group.state {
        VoiceGroupState::Listed(options) if options.is_empty() && missing.is_none() => {
            let hint = match provider {
                VoiceProviderKind::ElevenLabs => {
                    " Tambahkan suara dari Voice Library ke akun ElevenLabs Anda."
                }
                VoiceProviderKind::Azure | VoiceProviderKind::Operator => "",
            };
            view! {
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    {format!(
                        "Belum ada suara {} untuk {language_label}.{hint}",
                        provider.title(),
                    )}
                </p>
            }
            .into_any()
        }
        VoiceGroupState::Listed(options) => missing
            .into_iter()
            .chain(options)
            .map(|option| view! { <VoiceRow option voice /> })
            .collect_view()
            .into_any(),
        VoiceGroupState::NoApiKey => view! {
            <div class="flex flex-wrap items-center justify-between gap-[var(--space-2)] p-[var(--space-3)] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-dashed border-[color:var(--border)]">
                <span class="flex items-center gap-[var(--space-2)] text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    <Icon name=IconName::KeyRound size=14 />
                    {format!("Belum tersedia · simpan key {} dulu", provider.title())}
                </span>
                <A
                    href=SETTINGS_PATH
                    attr:class="text-[length:var(--text-sm)] text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
                >
                    "Buka Pengaturan · API Keys"
                </A>
            </div>
        }
        .into_any(),
        VoiceGroupState::Failed { retryable } => {
            let description = if retryable {
                format!(
                    "{} sedang tidak bisa dihubungi. Coba muat ulang sebentar lagi.",
                    provider.title()
                )
            } else {
                format!(
                    "{} menolak permintaan. Periksa key-nya di Pengaturan.",
                    provider.title()
                )
            };
            view! {
                <Alert tone=AlertTone::Danger title="Daftar suara tidak bisa dimuat" description />
            }
            .into_any()
        }
    };
    view! {
        <div data-pencil-id=pencil_id class="flex flex-col gap-[var(--space-2)]">
            <div class="flex items-center gap-[var(--space-2)]">
                <span class="text-[length:var(--text-xs)] font-semibold uppercase tracking-[0.06em] text-[color:var(--text-secondary)]">
                    {provider.title()}
                </span>
                <Badge tone label=provider.price() />
            </div>
            {body}
        </div>
    }
}

/// One voice: a radio choice, its description, and its preview (S1-08
/// `SLq0y` selected, `zXGRJ` not).
#[component]
fn VoiceRow(option: VoiceOption, voice: RwSignal<Option<NarratorVoiceForm>>) -> impl IntoView {
    let VoiceOption {
        id,
        name,
        description,
        preview_url,
    } = option;
    let this = id.clone();
    let operator = id == OPERATOR_VOICE;
    let selected = Memo::new(move |_| voice.with(|v| v.as_ref().is_some_and(|v| v.id == this)));
    let choose = {
        let (id, name) = (id.clone(), name.clone());
        move |_| {
            voice.set(Some(NarratorVoiceForm {
                id: id.clone(),
                name: name.clone(),
            }))
        }
    };
    let row_class = move || {
        if selected.get() {
            "flex w-full cursor-pointer flex-wrap items-center gap-[var(--space-3)] p-[var(--space-3)] rounded-[var(--radius-md)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)]"
        } else {
            "flex w-full cursor-pointer flex-wrap items-center gap-[var(--space-3)] p-[var(--space-3)] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)] hover:border-[color:var(--border-strong)]"
        }
    };
    let radio_class = move || {
        if selected.get() {
            "size-[18px] shrink-0 rounded-[var(--radius-pill)] bg-[var(--on-accent)] border-[5px] border-[color:var(--accent)]"
        } else {
            "size-[18px] shrink-0 rounded-[var(--radius-pill)] bg-[var(--surface)] border border-[color:var(--border-strong)]"
        }
    };
    let preview_label = format!("Putar contoh suara {name}");
    view! {
        <label class=row_class>
            <input
                type="radio"
                name="narrator_voice"
                value=id
                class="sr-only"
                prop:checked=move || selected.get()
                on:change=choose
            />
            <span aria-hidden="true" class=radio_class></span>
            <span class="flex min-w-[120px] flex-1 flex-col gap-[2px]">
                <span class="text-[14px] font-medium text-[color:var(--text-primary)]">
                    {name}
                </span>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {description}
                </span>
            </span>
            {if operator {
                // Recorded by the Operator: nothing to preview (S6-04 `X72kOy`).
                view! {
                    <span class="shrink-0 text-[color:var(--text-muted)]" aria-hidden="true">
                        <Icon name=IconName::Mic size=16 />
                    </span>
                }
                    .into_any()
            } else {
                view! {
                    <AudioPlayer
                        on_demand=preview_url.as_deref().is_some_and(made_on_demand)
                        src=preview_url
                        label=preview_label
                        class="w-[180px]"
                    />
                }
                    .into_any()
            }}
        </label>
    }
}

/// S1-08 `KubqP` · Captions: on/off and the caption style.
#[component]
fn CaptionsCard(
    captions: RwSignal<bool>,
    caption_style: RwSignal<String>,
    caption_styles: Vec<(String, String)>,
) -> impl IntoView {
    let tile = move |(slug, name): (String, String)| {
        let this = slug.clone();
        let selected = Memo::new(move |_| caption_style.with(|v| *v == this));
        let sample = match slug.as_str() {
            "bold-pop" => view! {
                <span class="text-[16px] font-extrabold text-[color:var(--on-accent)]">
                    "TERLALU SEPI"
                </span>
            }
            .into_any(),
            "karaoke" => view! {
                <span class="text-[16px] font-extrabold text-[color:var(--accent-hover)]">
                    "terlalu SEPI"
                </span>
            }
            .into_any(),
            _ => view! {
                <span class="text-[14px] text-[color:var(--on-accent)]">"terlalu sepi"</span>
            }
            .into_any(),
        };
        view! {
            <button
                type="button"
                aria-pressed=move || selected.get().to_string()
                on:click=move |_| caption_style.set(slug.clone())
                class=move || {
                    if selected.get() {
                        "flex min-w-[110px] flex-1 cursor-pointer flex-col items-center gap-[var(--space-2)] p-[var(--space-3)] rounded-[var(--radius-md)] bg-[var(--bg)] border border-[color:var(--accent)]"
                    } else {
                        "flex min-w-[110px] flex-1 cursor-pointer flex-col items-center gap-[var(--space-2)] p-[var(--space-3)] rounded-[var(--radius-md)] bg-[var(--bg)] border border-[color:var(--border)] hover:border-[color:var(--border-strong)]"
                    }
                }
            >
                {sample}
                <span class="text-[11px] text-[color:var(--text-muted)]">{name}</span>
            </button>
        }
    };
    view! {
        <section
            data-pencil-id="KubqP"
            class="flex min-w-[360px] flex-1 flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex flex-col gap-[var(--space-1)]">
                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">"Captions"</h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Teks per kata dibakar ke video, mengikuti timestamp suara."
                </p>
            </div>
            <ToggleRow
                id="captions"
                title="Aktifkan Captions"
                description="Disarankan untuk 9:16 — banyak penonton tanpa suara."
                checked=captions
            />
            <div
                data-pencil-id="Z6GOg"
                role="group"
                aria-label="Gaya Captions"
                class=move || {
                    if captions.get() {
                        "flex w-full flex-wrap gap-[10px]"
                    } else {
                        "flex w-full flex-wrap gap-[10px] opacity-50"
                    }
                }
            >
                {caption_styles.into_iter().map(tile).collect_view()}
            </div>
        </section>
    }
}

/// S1-08 `Vbjaz` · Quality Check of each Scene visual (US 19, 73–75): on/off
/// and how many Motion Clip attempts a Scene gets before its Downgrade.
#[component]
fn QualityCheckCard(
    enabled: RwSignal<bool>,
    attempts: RwSignal<String>,
    /// The attempt counts to choose from.
    choices: Vec<u8>,
) -> impl IntoView {
    let options: Vec<(String, String)> = choices
        .into_iter()
        .map(|n| (n.to_string(), format!("{n} percobaan")))
        .collect();
    view! {
        <section
            data-pencil-id="Vbjaz"
            class="flex w-full flex-col gap-[var(--space-4)] p-[var(--space-5)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div class="flex flex-col gap-[var(--space-1)]">
                <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                    "Quality Check"
                </h2>
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Claude vision memeriksa setiap visual Scene terhadap deskripsinya dan cacat yang terlihat."
                </p>
            </div>
            <ToggleRow
                id="quality-check"
                title="Aktifkan Quality Check"
                description="Motion Clip yang gagal dibuat ulang, lalu di-Downgrade ke Animated Still. Jika Animated Still juga gagal, Produksi dijeda untuk Anda."
                checked=enabled
            />
            <div class="w-full max-w-[280px]">
                <Select
                    label="Maks percobaan Motion Clip"
                    name="quality_check_attempts"
                    value=attempts
                    options=options
                    disabled=Signal::derive(move || !enabled.get())
                />
            </div>
        </section>
    }
    .into_any()
}

/// S1-08 `cSJNW` · Background Music: the local music library folder, its
/// track count, and its mood tags.
#[component]
fn MusicCard(
    music_folder: RwSignal<String>,
    music_check: RwSignal<Option<MusicFolderCheck>>,
    save_error: Signal<Option<String>>,
) -> impl IntoView {
    let editing = RwSignal::new(false);
    let draft = RwSignal::new(music_folder.get_untracked());
    let check = ServerAction::<CheckMusicFolder>::new();
    let check_error = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        let Some(Ok(result)) = check.value().get() else {
            return;
        };
        match result {
            MusicFolderCheck::Usable { .. } => {
                music_folder.set(draft.get_untracked().trim().to_owned());
                music_check.set(Some(result));
                check_error.set(None);
                editing.set(false);
            }
            MusicFolderCheck::Unusable(problem) => {
                check_error.set(Some(problem.message().to_owned()));
            }
        }
    });
    let run_check = move || {
        let folder = draft.get_untracked().trim().to_owned();
        if folder.is_empty() {
            // No folder: Background Music cannot come from the library.
            music_folder.set(String::new());
            music_check.set(None);
            check_error.set(None);
            editing.set(false);
        } else {
            check.dispatch(CheckMusicFolder { folder });
        }
    };
    let field_error = Signal::derive(move || check_error.get().or_else(|| save_error.get()));
    let path = move || {
        let folder = music_folder.get();
        if folder.is_empty() {
            "Belum ada folder musik".to_owned()
        } else {
            folder
        }
    };
    let summary_class = move || {
        if matches!(music_check.get(), Some(MusicFolderCheck::Unusable(_))) {
            "text-[length:var(--text-xs)] text-[color:var(--danger)]"
        } else {
            "text-[length:var(--text-xs)] text-[color:var(--text-muted)]"
        }
    };
    let summary = move || match music_check.get() {
        Some(check) => check.summary(),
        None => "Pilih folder di server yang berisi sub-folder per mood, mis. tegang/, sedih/."
            .to_owned(),
    };
    view! {
        <Card
            pencil_id="cSJNW"
            title="Background Music"
            description="Slice 1: dipilih dari folder musik lokal berdasarkan mood. Musik AI tersedia di Slice 5."
        >
            <div
                data-pencil-id="CKM2s"
                class="flex w-full flex-wrap items-center gap-[var(--space-3)] p-[14px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
            >
                <Icon name=IconName::FolderOpen size=18 class="text-[color:var(--text-secondary)]" />
                <div class="flex min-w-[200px] flex-1 flex-col gap-[2px]">
                    <span class="break-all font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                        {path}
                    </span>
                    <span class=summary_class>{summary}</span>
                </div>
                <Show when=move || !editing.get()>
                    <Button
                        kind=ButtonKind::Secondary
                        size=ButtonSize::Sm
                        on:click=move |_| {
                            draft.set(music_folder.get_untracked());
                            check_error.set(None);
                            editing.set(true);
                        }
                    >
                        {move || {
                            if music_folder.with(String::is_empty) { "Pilih folder" } else { "Ganti folder" }
                        }}
                    </Button>
                </Show>
            </div>
            <Show when=move || editing.get()>
                <div class="flex w-full flex-wrap items-start gap-[var(--space-3)]">
                    <div class="min-w-[280px] flex-1">
                        <Input
                            label="Folder musik di server"
                            name="music_folder"
                            value=draft
                            placeholder="/data/music/horror"
                            help="Path lengkap di server. Setiap sub-folder adalah satu mood."
                            error=field_error
                        />
                    </div>
                    <div class="flex gap-[var(--space-2)] pt-[26px]">
                        <Button
                            kind=ButtonKind::Secondary
                            size=ButtonSize::Sm
                            disabled=check.pending()
                            on:click=move |_| run_check()
                        >
                            "Periksa"
                        </Button>
                        <Button
                            kind=ButtonKind::Ghost
                            size=ButtonSize::Sm
                            on:click=move |_| editing.set(false)
                        >
                            "Batal"
                        </Button>
                    </div>
                </div>
            </Show>
            <Show when=move || !editing.get() && save_error.with(Option::is_some)>
                <p class="text-[length:var(--text-xs)] text-[color:var(--danger)]">
                    {move || save_error.get()}
                </p>
            </Show>
        </Card>
    }
}
