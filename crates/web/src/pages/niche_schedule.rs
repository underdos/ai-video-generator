use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;

use super::niche_editor::{NicheNotFound, NicheTab, NicheTabs};
use crate::components::{
    Alert, AlertTone, Button, Icon, IconName, Input, Select, ToggleRow, TopBar,
};
use crate::review_gates::review_gates_path;
use crate::schedules::{
    DAY_NAMES, MAX_VIDEOS_PER_DAY, SaveSchedule, SaveScheduleOutcome, ScheduleEditorData,
    ScheduleFieldError, ScheduleForm, UpcomingRun, load_schedule,
};

/// `/niche/:id/jadwal` · S2-05 Niche Editor · Jadwal (`EEg8M`).
#[component]
pub fn EditNicheSchedule() -> impl IntoView {
    let params = use_params_map();
    // A path segment that is not a number names no Niche.
    let id = move || {
        params.with(|p| {
            p.get("id")
                .and_then(|id| id.parse::<i64>().ok())
                .unwrap_or(-1)
        })
    };
    let data = Resource::new(id, load_schedule);
    view! {
        <Title text="Jadwal · AI Video Studio" />
        <Suspense fallback=|| view! { <TopBar crumbs=vec!["Niche"] title="Niche" /> }>
            {move || Suspend::new(async move {
                match data.await {
                    Ok(Some(data)) => view! { <ScheduleEditor id=id() data /> }.into_any(),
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
fn ScheduleEditor(id: i64, data: ScheduleEditorData) -> impl IntoView {
    let ScheduleEditorData {
        niche_name,
        form,
        upcoming,
        gates,
    } = data;
    let enabled = RwSignal::new(form.enabled);
    let days = form.days.map(RwSignal::new);
    let start = RwSignal::new(form.start);
    let videos_per_day = RwSignal::new(form.videos_per_day);
    let form = move || ScheduleForm {
        enabled: enabled.get(),
        days: days.map(|day| day.get()),
        start: start.get(),
        videos_per_day: videos_per_day.get(),
    };

    let save = ServerAction::<SaveSchedule>::new();
    let outcome = move || save.value().get().and_then(Result::ok);
    let errors = Memo::new(move |_| match outcome() {
        Some(SaveScheduleOutcome::Invalid(errors)) => errors,
        _ => Vec::new(),
    });
    let upcoming = Memo::new(move |_| match outcome() {
        Some(SaveScheduleOutcome::Saved(runs)) => runs,
        _ => upcoming.clone(),
    });
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        save.dispatch(SaveSchedule { id, form: form() });
    };
    let status = move || {
        if save.value().with(|v| matches!(v, Some(Err(_)))) {
            return Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Jadwal belum tersimpan"
                    description="Terjadi kesalahan di server. Coba lagi sebentar lagi."
                />
            });
        }
        match outcome()? {
            SaveScheduleOutcome::Saved(_) => Some(view! {
                <Alert
                    tone=AlertTone::Success
                    title="Jadwal tersimpan"
                    description="Produksi terjadwal berikutnya mengikuti pengaturan ini."
                />
            }),
            SaveScheduleOutcome::Invalid(_) => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Jadwal belum tersimpan"
                    description="Periksa kolom yang ditandai merah."
                />
            }),
            SaveScheduleOutcome::NotFound => Some(view! {
                <Alert
                    tone=AlertTone::Danger
                    title="Niche tidak ditemukan"
                    description="Niche ini sudah tidak ada."
                />
            }),
        }
    };
    let error = move |field: ScheduleFieldError, message: &'static str| {
        Signal::derive(move || {
            errors
                .with(|e| e.contains(&field))
                .then(|| message.to_owned())
        })
    };
    let days_error = error(ScheduleFieldError::Days, "Pilih minimal satu hari.");
    let videos_error = error(
        ScheduleFieldError::VideosPerDay,
        "Pilih 1 sampai 5 video per hari.",
    );
    let video_options = (1..=MAX_VIDEOS_PER_DAY)
        .map(|n| (n.to_string(), format!("{n} video")))
        .collect::<Vec<_>>();

    let toggle = view! {
        <ToggleRow
            id="schedule-enabled"
            title="Jadwal aktif"
            description="Produksi baru dimulai otomatis tanpa Anda menekan tombol."
            checked=enabled
        />
    }
    .into_any();
    let days_group = view! {
        <div role="group" aria-labelledby="schedule-days" class="flex flex-col gap-[18px]">
            <span
                id="schedule-days"
                data-pencil-id="YdBro"
                class="text-[13px] font-medium text-[color:var(--text-secondary)]"
            >
                "Hari"
            </span>
            <div data-pencil-id="hG1uJ" class="flex flex-wrap gap-[var(--space-2)]">
                {DAY_NAMES
                    .into_iter()
                    .zip(days)
                    .map(|(name, on)| view! { <DayButton name on /> })
                    .collect_view()}
            </div>
            {move || {
                days_error
                    .get()
                    .map(|message| {
                        view! {
                            <p class="text-[length:var(--text-xs)] text-[color:var(--danger)]">
                                {message}
                            </p>
                        }
                    })
            }}
        </div>
    }
    .into_any();
    let times = view! {
        <div data-pencil-id="xEz4O" class="flex w-full gap-[var(--space-4)]">
            <div data-pencil-id="RfF3M" class="flex min-w-0 flex-1 flex-col">
                <Input
                    label="Jam mulai"
                    name="start"
                    value=start
                    input_type="time"
                    help="WIB (Asia/Jakarta)"
                    error=error(
                        ScheduleFieldError::Start,
                        "Isi jam dengan format JJ:MM.",
                    )
                />
            </div>
            <div data-pencil-id="ml1hR" class="flex min-w-0 flex-1 flex-col gap-[6px]">
                <Select
                    label="Video per hari"
                    name="videos_per_day"
                    value=videos_per_day
                    options=video_options
                />
                {move || {
                    videos_error
                        .get()
                        .map(|message| {
                            view! {
                                <p class="text-[length:var(--text-xs)] text-[color:var(--danger)]">
                                    {message}
                                </p>
                            }
                        })
                }}
            </div>
        </div>
    }
    .into_any();
    let reminder = view! {
        <Alert
            tone=AlertTone::Accent
            icon=IconName::Sparkles
            title=gates.title
            description=gates.description
        >
            <a href=review_gates_path(id) class="hover:underline">
                "Ubah"
            </a>
        </Alert>
    }
    .into_any();

    view! {
        <form
            novalidate
            on:submit=on_submit
            data-pencil-id="EEg8M"
            class="flex min-h-0 flex-1 flex-col"
        >
            <TopBar crumbs=vec!["Niche".to_owned(), niche_name.clone()] title=niche_name>
                <Button button_type="submit" icon=IconName::Check disabled=save.pending()>
                    "Simpan"
                </Button>
            </TopBar>
            <main
                data-pencil-id="CIJaD"
                class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
            >
                <NicheTabs id=Some(id) active=NicheTab::Schedule />
                {status}
                <div data-pencil-id="vGGBY" class="flex w-full flex-wrap items-start gap-[var(--space-6)]">
                    <section
                        data-pencil-id="vQH8p"
                        class="flex min-w-[420px] flex-1 flex-col gap-[18px] p-[var(--space-6)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
                    >
                        {toggle}
                        {days_group}
                        {times}
                        {reminder}
                    </section>
                    {view! { <UpcomingRuns upcoming /> }.into_any()}
                </div>
            </main>
        </form>
    }
}

/// S2-05 day button (`P1mJv` … `mYi3B`): one day of the week, picked or
/// not.
#[component]
fn DayButton(name: &'static str, on: RwSignal<bool>) -> impl IntoView {
    let class = move || {
        if on.get() {
            "flex h-[40px] w-[52px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--accent-soft)] border border-[color:var(--accent-border)] text-[13px] font-semibold text-[color:var(--text-primary)]"
        } else {
            "flex h-[40px] w-[52px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[13px] font-normal text-[color:var(--text-muted)]"
        }
    };
    view! {
        <button
            type="button"
            aria-pressed=move || on.get().to_string()
            class=class
            on:click=move |_| on.update(|on| *on = !*on)
        >
            {name}
        </button>
    }
}

/// S2-05 *Berikutnya* card (`agJGh`): the Schedule's next runs as saved.
#[component]
fn UpcomingRuns(upcoming: Memo<Vec<UpcomingRun>>) -> impl IntoView {
    view! {
        <section
            data-pencil-id="agJGh"
            class="flex w-[380px] shrink-0 flex-col p-[20px] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <h2
                data-pencil-id="A8Z8GK"
                class="pb-[var(--space-3)] text-[15px] font-medium text-[color:var(--text-primary)]"
            >
                "Berikutnya"
            </h2>
            {move || {
                let runs = upcoming.get();
                if runs.is_empty() {
                    view! {
                        <p class="border-t border-[color:var(--border)] py-[var(--space-3)] text-[13px] text-[color:var(--text-muted)]">
                            "Jadwal nonaktif. Belum ada Produksi terjadwal."
                        </p>
                    }
                        .into_any()
                } else {
                    runs.into_iter()
                        .map(|run| {
                            view! {
                                <div
                                    data-pencil-id="lG3ez"
                                    class="flex items-center gap-[var(--space-3)] border-t border-[color:var(--border)] py-[var(--space-3)]"
                                >
                                    <Icon
                                        name=IconName::CalendarClock
                                        class="text-[color:var(--text-muted)]"
                                    />
                                    <span class="flex-1 text-[13px] text-[color:var(--text-primary)]">
                                        {run.date}
                                    </span>
                                    <span class="font-[family-name:var(--font-mono)] text-[13px] text-[color:var(--text-secondary)]">
                                        {run.time}
                                    </span>
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any()
                }
            }}
            <p
                data-pencil-id="XdA9J"
                class="pt-[var(--space-2)] text-[12px] leading-[18px] text-[color:var(--text-muted)]"
            >
                "Jadwal dilewati otomatis bila Monthly Spending Limit tercapai. Bila sudah ada 2 Produksi berjalan, Produksi terjadwal masuk antrean."
            </p>
        </section>
    }
}
