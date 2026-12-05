use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

use crate::components::{
    Alert, AlertTone, Button, ButtonKind, ButtonSize, Chip, Icon, IconName, ToastHost, TopBar,
    VideoPlayer,
};
use crate::final_video::{
    ChooseThumbnail, DownloadView, FinalVideoView, ThumbnailView, hashtag_line, load_final_video,
};
use crate::productions::production_path;
use crate::reopen::reopen_path;

/// The secondary Button (`JmGBh`) look, for *Buka ulang*.
const SECONDARY_LINK: &str = "inline-flex w-full items-center justify-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-[var(--surface-2)] border border-[color:var(--border-strong)] text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)] hover:border-[color:var(--accent-border)]";

/// The primary Button (`JmGBh`) look, for a download link.
const PRIMARY_LINK: &str = "inline-flex items-center justify-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]";

/// A Publish Kit field's box.
const FIELD: &str = "flex w-full flex-col gap-[var(--space-2)] p-[var(--space-4)] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]";

/// A field's label (`JUDUL`, `DESKRIPSI`, ...).
const LABEL: &str = "text-[length:var(--text-xs)] tracking-[0.5px] text-[color:var(--text-muted)]";

/// `/produksi/:id/final` · S1-17 Final Video & Publish Kit (`Pd2Ph`): play
/// the Final Video, copy the Publish Kit, choose its thumbnail, see the
/// AI-label reminder, download the files, and see what each step cost and
/// how long the Working Files are kept (US 81, 83–85, 96). Links to
/// reopening it while its Working Files are kept; once they are gone,
/// S5-03 (`LQ34C`) explains that it cannot be reopened (US 97).
#[component]
pub fn FinalVideo() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Production.
    let id = move || params.with(|p| p.get("id").and_then(|id| id.parse::<i64>().ok()));
    let delivered = Resource::new(id, |id| async move {
        match id {
            Some(id) => load_final_video(id).await,
            None => Ok(None),
        }
    });
    view! {
        <Title text="Final Video · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Produksi"] title="Final Video" /> }>
            {move || Suspend::new(async move {
                match delivered.await {
                    Ok(Some(delivered)) => view! { <Delivered delivered /> }.into_any(),
                    Ok(None) => view! { <NotReady id=id() /> }.into_any(),
                    Err(_) => {
                        view! {
                            <TopBar crumbs=vec!["Produksi"] title="Final Video" />
                            <main class="flex-1 p-[var(--space-6)]">
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Final Video belum bisa dimuat"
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
fn NotReady(id: Option<i64>) -> impl IntoView {
    view! {
        <TopBar crumbs=vec!["Produksi", "Final Video"] title="Final Video belum siap" />
        <main class="flex flex-1 flex-col items-start gap-[var(--space-4)] p-[var(--space-6)] text-[color:var(--text-secondary)]">
            <p>"Produksi ini belum punya Final Video, atau tidak ada."</p>
            {id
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
}

/// Puts `text` on the clipboard.
fn copy(text: &str, copied: RwSignal<Option<String>>, what: &str) {
    let _ = window().navigator().clipboard().write_text(text);
    copied.set(Some(format!("{what} disalin")));
}

#[component]
fn Delivered(delivered: FinalVideoView) -> impl IntoView {
    let id = delivered.id;
    let vertical = delivered.aspect_ratio != "16:9";
    let crumb: String = delivered.idea.chars().take(40).collect();
    let copied = RwSignal::new(None::<String>);
    let choose = ServerAction::<ChooseThumbnail>::new();
    let chosen = RwSignal::new(delivered.thumbnail().map(|option| option.key.clone()));
    let refused = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(result) = choose.value().get() {
            refused.set(!matches!(result, Ok(true)));
        }
    });
    Effect::new(move |_| {
        // The choice shows at once; a refusal is reported below the options.
        if let Some(input) = choose.input().get() {
            chosen.set(Some(input.key));
        }
    });

    let thumbnails = delivered.thumbnails.clone();
    let chosen_download = move || {
        let key = chosen.get();
        thumbnails
            .iter()
            .find(|option| Some(&option.key) == key.as_ref())
            .map(|option| option.download.clone())
    };
    let poster = delivered
        .thumbnail()
        .map(|option| option.download.url.clone());
    let all = delivered.copy_all();
    let title = delivered.title.clone();
    let description = delivered.description.clone();
    let video_url = delivered.video.url.clone();
    let video_name = delivered.video.name.clone();

    // Split into type-erased parts: as one nested view it overflows the
    // compiler's query depth limit.
    let player = view! {
        <VideoPlayer
            src=delivered.video.url.clone()
            poster=poster
            label="Putar Final Video"
            aspect=if vertical { "aspect-[9/16]" } else { "aspect-[16/9]" }
            class=if vertical { "w-[340px]" } else { "w-[480px]" }
        />
    }
    .into_any();
    let kit = view! {
        <section
            data-pencil-id="sxCiJ"
            aria-labelledby="publish-kit-title"
            class="flex min-w-0 flex-1 flex-col gap-[18px]"
        >
            <div class="flex w-full items-center justify-between">
                <h2
                    id="publish-kit-title"
                    class="text-[length:var(--text-h3)] font-light text-[color:var(--text-primary)]"
                >
                    "Publish Kit"
                </h2>
                <Button
                    kind=ButtonKind::Secondary
                    size=ButtonSize::Sm
                    icon=IconName::Copy
                    on:click=move |_| copy(&all, copied, "Publish Kit")
                >
                    "Salin semua"
                </Button>
            </div>
            <CopyField pencil_id="SXYMI" label="JUDUL" what="Judul" text=title copied />
            <CopyField
                pencil_id="jTOpK"
                label="DESKRIPSI"
                what="Deskripsi"
                text=description
                copied
            />
            <div data-pencil-id="gnaes" class=FIELD>
                <div class="flex w-full items-center justify-between">
                    <span class=LABEL>"HASHTAG"</span>
                    <CopyButton
                        label="Salin hashtag"
                        text=hashtag_line(&delivered.hashtags)
                        what="Hashtag"
                        copied
                    />
                </div>
                <ul class="flex flex-wrap gap-[var(--space-2)]">
                    {delivered
                        .hashtags
                        .iter()
                        .map(|tag| view! { <li><Chip label=format!("#{tag}") /></li> })
                        .collect_view()}
                </ul>
            </div>
            <div data-pencil-id="frCwI" class=FIELD>
                <span id="thumbnail-label" class=LABEL>"THUMBNAIL"</span>
                <div
                    role="group"
                    aria-labelledby="thumbnail-label"
                    class="flex flex-wrap gap-[var(--space-3)]"
                >
                    {delivered
                        .thumbnails
                        .iter()
                        .enumerate()
                        .map(|(index, option)| {
                            view! {
                                <ThumbnailOption
                                    id
                                    number=index + 1
                                    option=option.clone()
                                    vertical
                                    chosen
                                    choose
                                />
                            }
                        })
                        .collect_view()}
                </div>
                <Show when=move || refused.get()>
                    <p role="alert" class="text-[length:var(--text-xs)] text-[color:var(--danger)]">
                        "Thumbnail belum bisa dipilih. Muat ulang halaman lalu coba lagi."
                    </p>
                </Show>
            </div>
            <Alert
                tone=AlertTone::Warning
                icon=IconName::BadgeAlert
                title="Jangan lupa label konten AI"
                description=delivered.ai_label_reminder.clone()
            />
        </section>
    }
    .into_any();
    let reopenable = delivered.reopenable;
    let reopen = if reopenable {
        view! {
            <A href=reopen_path(id) attr:class=SECONDARY_LINK>
                <Icon name=IconName::RefreshCw />
                "Buka ulang"
            </A>
        }
        .into_any()
    } else {
        view! {
            <div data-pencil-id="gMtKH" class="w-full opacity-40">
                <Button kind=ButtonKind::Secondary icon=IconName::Lock disabled=true class="w-full">
                    "Buka ulang"
                </Button>
            </div>
        }
        .into_any()
    };
    let retention_class = if reopenable {
        "text-[length:var(--text-xs)] leading-[1.5] text-[color:var(--text-muted)]"
    } else {
        "text-[length:var(--text-xs)] leading-[1.5] text-[color:var(--warning)]"
    };
    let summary = view! {
        <aside data-pencil-id="uidjw" class="flex w-[260px] shrink-0 flex-col gap-[var(--space-3)]">
            {reopen}
            <section
                data-pencil-id="HYu9n"
                aria-labelledby="downloads-title"
                class="flex flex-col gap-[var(--space-2)] p-[var(--space-4)] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
            >
                <h2
                    id="downloads-title"
                    class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                >
                    "Unduhan"
                </h2>
                <DownloadRow icon=IconName::Film file=delivered.video.clone() />
                {move || {
                    chosen_download()
                        .map(|file| view! { <DownloadRow icon=IconName::Image file /> })
                }}
                <DownloadRow icon=IconName::FileText file=delivered.publish_kit.clone() />
            </section>
            <section
                data-pencil-id="V5Zc7B"
                aria-labelledby="cost-title"
                class="flex flex-col gap-[var(--space-2)] p-[var(--space-4)] rounded-[var(--radius-md)] bg-[var(--surface)] border border-[color:var(--border)]"
            >
                <div class="flex w-full justify-between">
                    <h2
                        id="cost-title"
                        class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]"
                    >
                        "Total biaya"
                    </h2>
                    <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-body)] text-[color:var(--text-primary)]">
                        {delivered.total_cost.clone()}
                    </span>
                </div>
                {delivered
                    .cost_per_step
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
                    .collect_view()}
            </section>
            <p data-pencil-id="ywdOT" class=retention_class>
                {delivered.retention.clone()}
            </p>
        </aside>
    }
    .into_any();

    view! {
        <div data-pencil-id="Pd2Ph" class="flex min-h-0 flex-1 flex-col">
            <TopBar crumbs=vec!["Produksi".to_owned(), crumb] title=delivered.idea.clone()>
                <a href=video_url download=video_name class=PRIMARY_LINK>
                    <Icon name=IconName::Download />
                    "Unduh MP4"
                </a>
            </TopBar>
            <main
                data-pencil-id="DWpOp"
                class="flex flex-1 flex-col gap-[var(--space-6)] overflow-y-auto p-[32px]"
            >
                {if reopenable {
                    view! {
                        <Alert
                            tone=AlertTone::Success
                            title="Final Video siap"
                            description=delivered.summary.clone()
                        />
                    }
                        .into_any()
                } else {
                    view! {
                        <Alert
                            tone=AlertTone::Warning
                            icon=IconName::ArchiveX
                            title="Produksi ini tidak bisa dibuka ulang lagi"
                            description="Working Files (suara per Line, still, Motion Clip) sudah dihapus. Untuk mengubah video, mulai Produksi baru dari Idea yang sama."
                        >
                            <A href=delivered.new_production.clone()>"Produksi baru dari Idea ini"</A>
                        </Alert>
                    }
                        .into_any()
                }}
                <div data-pencil-id="p7YMIG" class="flex w-full items-start gap-[32px]">
                    {player}
                    {kit}
                    {summary}
                </div>
            </main>
            <ToastHost message=copied />
        </div>
    }
}

/// A Publish Kit text field with its copy button.
#[component]
fn CopyField(
    pencil_id: &'static str,
    label: &'static str,
    /// What the toast says was copied, e.g. `Judul`.
    what: &'static str,
    text: String,
    copied: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <div data-pencil-id=pencil_id class=FIELD>
            <div class="flex w-full items-center justify-between">
                <span class=LABEL>{label}</span>
                <CopyButton label=format!("Salin {}", what.to_lowercase()) text=text.clone() what copied />
            </div>
            <p class="w-full whitespace-pre-line text-[length:var(--text-sm)] leading-[1.55] text-[color:var(--text-primary)]">
                {text}
            </p>
        </div>
    }
}

#[component]
fn CopyButton(
    #[prop(into)] label: String,
    #[prop(into)] text: String,
    what: &'static str,
    copied: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            aria-label=label
            on:click=move |_| copy(&text, copied, what)
            class="flex cursor-pointer text-[color:var(--text-muted)] hover:text-[color:var(--text-primary)]"
        >
            <Icon name=IconName::Copy size=14 />
        </button>
    }
}

/// One thumbnail option; the chosen one has an accent border.
#[component]
fn ThumbnailOption(
    id: i64,
    number: usize,
    option: ThumbnailView,
    vertical: bool,
    chosen: RwSignal<Option<String>>,
    choose: ServerAction<ChooseThumbnail>,
) -> impl IntoView {
    let key = option.key.clone();
    let is_chosen = {
        let key = key.clone();
        move || chosen.get().as_deref() == Some(key.as_str())
    };
    let is_chosen_class = is_chosen.clone();
    view! {
        <button
            type="button"
            aria-label=format!("Thumbnail {number}")
            aria-pressed=move || is_chosen().to_string()
            on:click=move |_| {
                choose
                    .dispatch(ChooseThumbnail {
                        id,
                        key: key.clone(),
                    });
            }
            class=move || {
                let size = if vertical { "w-[96px] h-[170px]" } else { "w-[170px] h-[96px]" };
                let border = if is_chosen_class() {
                    "border-2 border-[color:var(--accent)]"
                } else {
                    "border border-[color:var(--border)]"
                };
                format!(
                    "shrink-0 cursor-pointer overflow-hidden rounded-[var(--radius-sm)] bg-gradient-image-placeholder {size} {border}",
                )
            }
        >
            <img src=option.download.url.clone() alt="" class="size-full object-cover" />
        </button>
    }
}

/// A file in *Unduhan*: its icon, name, size, and a download link.
#[component]
fn DownloadRow(icon: IconName, file: DownloadView) -> impl IntoView {
    let name = file.name.clone();
    view! {
        <a
            href=file.url
            download=name
            class="flex w-full items-center gap-[10px] py-[var(--space-2)] text-[color:var(--text-primary)] hover:text-[color:var(--accent-hover)]"
        >
            <Icon name=icon size=14 class="text-[color:var(--text-secondary)]" />
            <span class="min-w-0 flex-1 text-[13px]">{file.name}</span>
            <span class="font-[family-name:var(--font-mono)] text-[11px] text-[color:var(--text-muted)]">
                {file.size}
            </span>
            <Icon name=IconName::Download size=14 class="text-[color:var(--accent-hover)]" />
        </a>
    }
}
