use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::components::A;

use crate::components::{Alert, AlertTone, Chip, EmptyState, Icon, IconName, TopBar};
use crate::niches::{NEW_NICHE_PATH, NicheCard, VERTICAL, duration_label, list_niches, niche_path};

/// The primary Button (`JmGBh`) look, for links.
const PRIMARY_LINK: &str = "inline-flex items-center justify-center gap-[var(--space-2)] rounded-[var(--radius-pill)] px-[20px] py-[10px] bg-gradient-primary shadow-[0_6px_24px_var(--accent-glow)] text-[length:var(--text-body)] font-medium text-[color:var(--on-accent)]";

/// `/niche` · S1-06 Niche · List (`y6aQI`), or S1-05 Niche · Empty
/// (`yvwLz`) while there are no Niches.
#[component]
pub fn NicheList() -> impl IntoView {
    let niches = Resource::new(|| (), |()| list_niches());
    view! {
        <Title text="Niche · AI Video Studio" />
        <TopBar crumbs=vec!["Niche", "Semua"] title="Niche">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
            <A href=NEW_NICHE_PATH attr:class=PRIMARY_LINK>
                <Icon name=IconName::Plus />
                "Buat Niche"
            </A>
        </TopBar>
        <main class="flex flex-1 flex-col overflow-y-auto p-[var(--space-6)]">
            <Suspense>
                {move || Suspend::new(async move {
                    match niches.await {
                        Ok(list) if list.is_empty() => view! { <NoNiches /> }.into_any(),
                        Ok(list) => {
                            view! {
                                <ul
                                    data-pencil-id="QqRw7"
                                    class="grid grid-cols-1 gap-[var(--space-4)] lg:grid-cols-2"
                                >
                                    {list
                                        .into_iter()
                                        .map(|niche| view! { <NicheCardView niche /> })
                                        .collect_view()}
                                </ul>
                            }
                                .into_any()
                        }
                        Err(_) => {
                            view! {
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Niche belum bisa dimuat"
                                    description="Terjadi kesalahan di server. Coba muat ulang halaman."
                                />
                            }
                                .into_any()
                        }
                    }
                })}
            </Suspense>
        </main>
    }
}

/// S1-05 `i8JK9N`: the Empty State, centred.
#[component]
fn NoNiches() -> impl IntoView {
    view! {
        <div data-pencil-id="yvwLz" class="flex flex-1 items-center justify-center">
            <EmptyState
                icon=IconName::Layers
                title="Belum ada Niche"
                description="Niche adalah arah konten. Buat satu untuk mulai memproduksi video."
            >
                <A href=NEW_NICHE_PATH attr:class=PRIMARY_LINK>
                    <Icon name=IconName::Plus />
                    "Buat Niche"
                </A>
            </EmptyState>
        </div>
    }
}

/// S1-06 card (`l65Dc`): name, language, content direction, and Format.
/// The whole card opens the Niche Editor.
#[component]
fn NicheCardView(niche: NicheCard) -> impl IntoView {
    let format_icon = if niche.aspect_ratio == VERTICAL {
        IconName::Smartphone
    } else {
        IconName::Monitor
    };
    let format = format!(
        "{} · {}",
        niche.aspect_ratio,
        duration_label(niche.duration_seconds)
    );
    view! {
        <li class="flex">
            <A
                href=niche_path(niche.id)
                attr:data-pencil-id="l65Dc"
                attr:class="flex w-full flex-col gap-[14px] p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)] hover:border-[color:var(--accent-border)] hover:bg-gradient-card-glow"
            >
                <div data-pencil-id="deriV" class="flex w-full items-center gap-[10px]">
                    <h2 class="flex-1 text-[length:var(--text-h3)] font-medium text-[color:var(--text-primary)]">
                        {niche.name}
                    </h2>
                    <span
                        data-pencil-id="oS51d"
                        class="px-[var(--space-2)] py-[2px] rounded-[var(--radius-xs)] bg-[var(--surface-3)] font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] uppercase text-[color:var(--text-secondary)]"
                    >
                        {niche.language}
                    </span>
                </div>
                <p
                    data-pencil-id="fEGzf"
                    class="line-clamp-2 text-[length:var(--text-sm)] leading-[1.5] text-[color:var(--text-secondary)]"
                >
                    {niche.content_direction}
                </p>
                <div data-pencil-id="AUygk" class="flex items-center gap-[6px]">
                    <Chip icon=format_icon label=format />
                </div>
            </A>
        </li>
    }
}
