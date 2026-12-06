use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::{use_navigate, use_params_map};

use crate::components::{
    Alert, AlertTone, AudioPlayer, Button, Checkbox, Icon, IconName, Input, Select, Textarea,
    TopBar, VideoPlayer,
};
use crate::final_video::final_video_path;
use crate::productions::production_path;
use crate::reopen::{
    ReopenEstimateView, ReopenForm, ReopenOutcome, ReopenProduction, ReopenView, cost_delta,
    estimate_reopen, load_reopen, new_production_from_idea, voice_micros,
};

/// `/produksi/:id/buka-ulang` · S5-02 Produksi · Buka Ulang (`u9D2y`):
/// choose what changes (Background Music, one Scene's visual with
/// feedback, one Line, the Captions style), see what it costs and how many
/// Working Files are reused, and assemble again (US 94, 95). Once the
/// Working Files are gone, explains why it cannot be reopened (US 97).
#[component]
pub fn Reopen() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let options = Resource::new(id, |id| async move {
        match id {
            Some(id) => load_reopen(id).await,
            None => Ok(None),
        }
    });
    view! {
        <Title text="Buka ulang Produksi · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Produksi"] title="Buka ulang Produksi" /> }>
            {move || Suspend::new(async move {
                match options.await {
                    Ok(Some(view)) if view.expired => view! { <Expired view /> }.into_any(),
                    Ok(Some(view)) => view! { <Changes view /> }.into_any(),
                    Ok(None) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Buka ulang Produksi" />
                            <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
                                <p>"Hanya Produksi yang sudah selesai yang bisa dibuka ulang."</p>
                                {id()
                                    .map(|id| {
                                        view! {
                                            <A
                                                href=production_path(id)
                                                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
                                            >
                                                "Lihat Produksi"
                                            </A>
                                        }
                                    })}
                            </main>
                        }
                            .into_any()
                    }
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Buka ulang Produksi" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Halaman belum bisa dimuat"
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

/// The Working Files are gone: nothing can be reopened.
#[component]
fn Expired(view: ReopenView) -> impl IntoView {
    let crumb: String = view.idea.chars().take(40).collect();
    view! {
        <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title="Buka ulang Produksi" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[32px]">
            <Alert
                tone=AlertTone::Warning
                icon=IconName::ArchiveX
                title="Produksi ini tidak bisa dibuka ulang lagi"
                description="Working Files (suara per Line, still, Motion Clip) sudah dihapus. Untuk mengubah video, mulai Produksi baru dari Idea yang sama."
            >
                <A href=new_production_from_idea(view.niche, &view.idea)>
                    "Produksi baru dari Idea ini"
                </A>
            </Alert>
            <A
                href=final_video_path(view.id)
                attr:class="text-[color:var(--accent-hover)] hover:text-[color:var(--text-primary)]"
            >
                "Kembali ke Final Video"
            </A>
        </main>
    }
}

/// A change's card: checked, it is highlighted and shows its fields.
#[component]
fn ChangeCard(
    pencil_id: &'static str,
    name: &'static str,
    icon: IconName,
    #[prop(into)] title: Signal<String>,
    /// `+$0.10`, `gratis`
    #[prop(into)]
    cost: Signal<String>,
    checked: RwSignal<bool>,
    #[prop(optional, into)] disabled: Signal<bool>,
    children: ChildrenFn,
) -> impl IntoView {
    let children = StoredValue::new(children);
    view! {
        <section
            data-pencil-id=pencil_id
            class=move || {
                if checked.get() {
                    "flex w-full flex-col gap-[var(--space-3)] p-[18px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--accent-border)]"
                } else {
                    "flex w-full flex-col gap-[var(--space-3)] p-[18px] rounded-[var(--radius-lg)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
                }
            }
        >
            <div class="flex w-full items-center gap-[var(--space-3)]">
                <Checkbox name label=title.get_untracked() checked hide_label=true disabled />
                <span class=move || {
                    if checked.get() {
                        "flex text-[color:var(--accent-hover)]"
                    } else {
                        "flex text-[color:var(--text-secondary)]"
                    }
                }>
                    <Icon name=icon />
                </span>
                <h3 class="min-w-0 flex-1 text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                    {move || title.get()}
                </h3>
                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {move || cost.get()}
                </span>
            </div>
            <Show when=move || checked.get()>{children.with_value(|children| children())}</Show>
        </section>
    }
}

#[component]
fn Changes(view: ReopenView) -> impl IntoView {
    let id = view.id;
    let crumb: String = view.idea.chars().take(40).collect();
    let view = StoredValue::new(view);
    let get = move |f: fn(&ReopenView) -> String| view.with_value(f);

    let music = RwSignal::new(false);
    let scene_on = RwSignal::new(false);
    let scene = RwSignal::new(view.with_value(|v| {
        v.scenes
            .first()
            .map(|s| s.id.to_string())
            .unwrap_or_default()
    }));
    let feedback = RwSignal::new(String::new());
    let line_on = RwSignal::new(false);
    let line = RwSignal::new(view.with_value(|v| {
        v.lines
            .first()
            .map(|l| l.id.to_string())
            .unwrap_or_default()
    }));
    let text = RwSignal::new(
        view.with_value(|v| v.lines.first().map(|l| l.text.clone()).unwrap_or_default()),
    );
    let captions_on = RwSignal::new(false);
    let caption_style = RwSignal::new(view.with_value(|v| v.captions.clone().unwrap_or_default()));
    let has_captions = view.with_value(|v| v.captions.is_some());

    // Choosing another Line starts from its current text.
    Effect::new(move |previous: Option<String>| {
        let chosen = line.get();
        if previous.is_some_and(|previous| previous != chosen) {
            let current = view.with_value(|v| {
                v.lines
                    .iter()
                    .find(|l| l.id.to_string() == chosen)
                    .map(|l| l.text.clone())
            });
            text.set(current.unwrap_or_default());
        }
        chosen
    });

    let form = Memo::new(move |_| ReopenForm {
        music: music.get(),
        scene: scene_on.get().then(|| scene.get().parse().ok()).flatten(),
        feedback: feedback.get(),
        line: line_on.get().then(|| line.get().parse().ok()).flatten(),
        text: text.get(),
        caption_style: captions_on.get().then(|| caption_style.get()),
    });
    let estimate = Resource::new(move || form.get(), move |form| estimate_reopen(id, form));
    let estimated = move || match estimate.get() {
        Some(Ok(estimate)) => Some(estimate),
        _ => None,
    };

    let reopen = ServerAction::<ReopenProduction>::new();
    let navigate = use_navigate();
    Effect::new(move |_| {
        if let Some(Ok(ReopenOutcome::Reopened)) = reopen.value().get() {
            navigate(&production_path(id), Default::default());
        }
    });
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        reopen.dispatch(ReopenProduction {
            id,
            form: form.get_untracked(),
        });
    };
    let refused = move || match reopen.value().get() {
        Some(Ok(ReopenOutcome::Refused(why))) => Some(why),
        Some(Err(_)) => Some("Terjadi kesalahan di server. Coba lagi sebentar lagi.".to_owned()),
        _ => None,
    };

    let submit_label = move || match estimated() {
        Some(ReopenEstimateView::Estimate { cost, .. }) => format!("Gabungkan ulang · {cost}"),
        _ => "Gabungkan ulang".to_owned(),
    };
    let can_submit = move || {
        matches!(estimated(), Some(ReopenEstimateView::Estimate { .. })) && !reopen.pending().get()
    };
    let info = move || {
        let until = get(|v| v.until.clone());
        let reuse = match estimated() {
            Some(ReopenEstimateView::Estimate {
                reused,
                working_files,
                ..
            }) => format!("{reused} dari {working_files} aset akan dipakai ulang tanpa biaya."),
            _ => {
                let all = view.with_value(|v| v.working_files);
                format!("{all} aset siap dipakai ulang tanpa biaya.")
            }
        };
        format!("Working Files tersedia sampai {until}. {reuse}")
    };

    let scene_options: Vec<(String, String)> = view.with_value(|v| {
        v.scenes
            .iter()
            .map(|s| (s.id.to_string(), s.label.clone()))
            .collect()
    });
    let line_options: Vec<(String, String)> = view.with_value(|v| {
        v.lines
            .iter()
            .map(|l| {
                let preview: String = l.text.chars().take(48).collect();
                (l.id.to_string(), format!("{} · {preview}", l.label))
            })
            .collect()
    });
    let caption_options = view.with_value(|v| v.caption_styles.clone());
    let scene_title = move || {
        let chosen = scene.get();
        view.with_value(|v| {
            v.scenes
                .iter()
                .find(|s| s.id.to_string() == chosen)
                .map_or("Ulangi visual Scene".to_owned(), |s| {
                    format!("Ulangi visual Scene {}", s.number)
                })
        })
    };
    let scene_cost = move || {
        let chosen = scene.get();
        let micros = view.with_value(|v| {
            v.scenes
                .iter()
                .find(|s| s.id.to_string() == chosen)
                .map_or(0, |s| s.micros)
        });
        cost_delta(micros)
    };
    let line_cost = move || {
        let chosen = line.get();
        let price = view.with_value(|v| {
            v.lines
                .iter()
                .find(|l| l.id.to_string() == chosen)
                .map_or(0, |l| l.voice_price_per_1000_micros)
        });
        let delta = cost_delta(voice_micros(price, &text.get()));
        if delta == "gratis" {
            delta
        } else {
            format!("{delta} suara")
        }
    };
    let line_help = move || {
        let chosen = line.get();
        view.with_value(|v| {
            v.lines
                .iter()
                .find(|l| l.id.to_string() == chosen)
                .map(|l| {
                    format!(
                        "{} · durasi sekarang {}. Scene menyesuaikan durasi suara baru.",
                        l.label, l.duration
                    )
                })
                .unwrap_or_default()
        })
    };

    let video = view.with_value(|v| {
        let vertical = v.vertical;
        view! {
            <VideoPlayer
                src=v.video_url.clone()
                poster=v.poster.clone()
                label="Putar Final Video sekarang"
                aspect=if vertical { "aspect-[9/16]" } else { "aspect-[16/9]" }
                class=if vertical { "w-[300px] shrink-0" } else { "w-[420px] shrink-0" }
            />
        }
        .into_any()
    });
    let music_card = view! {
        <ChangeCard
            pencil_id="bY5bd"
            name="music"
            icon=IconName::Music
            title="Ganti Background Music".to_owned()
            cost=get(|v| v.music.cost.clone())
            checked=music
        >
            <div class="flex w-full items-end gap-[var(--space-3)]">
                <Select
                    label="Musik baru"
                    name="music-source"
                    value=RwSignal::new("new".to_owned())
                    options=vec![("new".to_owned(), get(|v| v.music.label.clone()))]
                />
                <AudioPlayer
                    src=view.with_value(|v| v.music.url.clone())
                    label="Putar musik sekarang"
                    class="w-[220px] shrink-0"
                />
            </div>
        </ChangeCard>
    }
    .into_any();
    let scene_card = view! {
        <ChangeCard
            pencil_id="t2RfJ"
            name="scene"
            icon=IconName::Image
            title=Signal::derive(scene_title)
            cost=Signal::derive(scene_cost)
            checked=scene_on
        >
            <Select label="Scene" name="scene-id" value=scene options=scene_options.clone() />
            <Textarea
                label="Arahan"
                name="scene-feedback"
                value=feedback
                placeholder="Mis. jendela atas lebih terang, siluet samar di balik tirai."
            />
        </ChangeCard>
    }
    .into_any();
    let line_card = view! {
        <ChangeCard
            pencil_id="u8CZj2"
            name="line"
            icon=IconName::TextCursorInput
            title="Edit satu Line".to_owned()
            cost=Signal::derive(line_cost)
            checked=line_on
        >
            <Select label="Line" name="line-id" value=line options=line_options.clone() />
            <div class="flex w-full flex-col gap-[6px]">
                <Input label="Teks baru" name="line-text" value=text />
                <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {line_help}
                </p>
            </div>
        </ChangeCard>
    }
    .into_any();
    let captions_card = view! {
        <ChangeCard
            pencil_id="PKS3Y"
            name="captions"
            icon=IconName::Captions
            title=if has_captions {
                "Ubah gaya Captions".to_owned()
            } else {
                "Ubah gaya Captions · Niche ini tanpa Captions".to_owned()
            }
            cost="gratis".to_owned()
            checked=captions_on
            disabled=!has_captions
        >
            <Select
                label="Gaya Captions"
                name="caption-style"
                value=caption_style
                options=caption_options.clone()
            />
        </ChangeCard>
    }
    .into_any();

    // The live estimate waits in a Suspense of its own: read under the
    // page's Suspense it would re-render `Changes` (and make a new
    // estimate) every time it resolves, without end on the server.
    let page = view! {
        <form data-pencil-id="u9D2y" on:submit=on_submit class="flex min-h-0 flex-1 flex-col">
            <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title="Buka ulang Produksi">
                <Button button_type="submit" icon=IconName::RefreshCw disabled=Signal::derive(move || !can_submit())>
                    {submit_label}
                </Button>
            </TopBar>
            <main
                data-pencil-id="W54Ca"
                class="flex flex-1 flex-col gap-[var(--space-6)] overflow-y-auto p-[32px]"
            >
                {move || {
                    view! {
                        <Alert
                            tone=AlertTone::Info
                            icon=IconName::Recycle
                            title="Hanya bagian yang berubah yang dibuat & ditagih ulang"
                            description=info()
                        />
                    }
                }}
                {move || {
                    refused()
                        .map(|why| {
                            view! {
                                <Alert tone=AlertTone::Danger title="Belum bisa dibuka ulang" description=why />
                            }
                        })
                }}
                <div data-pencil-id="yBCIH" class="flex w-full items-start gap-[32px]">
                    {video}
                    <div data-pencil-id="VNLUD" class="flex min-w-0 flex-1 flex-col gap-[14px]">
                        <h2 class="text-[length:var(--text-h3)] font-light text-[color:var(--text-primary)]">
                            "Apa yang ingin diubah?"
                        </h2>
                        {music_card}
                        {scene_card}
                        {line_card}
                        {captions_card}
                    </div>
                </div>
            </main>
        </form>
    }
    .into_any();
    view! { <Transition>{page}</Transition> }
}
