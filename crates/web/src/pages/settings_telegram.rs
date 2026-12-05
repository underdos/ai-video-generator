use std::time::Duration;

use leptos::prelude::*;
use leptos_meta::Title;

use crate::api_keys::KeyProvider;
use crate::components::{
    Alert, AlertTone, ApiKeyRow, Button, ButtonKind, ButtonSize, Icon, IconName, Tab, Tabs,
    ToastHost, ToggleRow, TopBar,
};
use crate::telegram::{
    NotificationForm, SaveTelegramNotifications, SendTelegramTest, TelegramView,
    TestMessageOutcome, UnlinkTelegramChat, load_telegram,
};

/// How often the tab checks for `/start <code>` while it waits for it.
const POLL: Duration = Duration::from_secs(3);

/// `/pengaturan/telegram` · S2-06 Pengaturan · Telegram (`F9ZTFP`): the
/// bot token, linking the Operator's chat with `/start <code>` (a one-time
/// code shown here), and which events send a message.
#[component]
pub fn SettingsTelegram() -> impl IntoView {
    let data = Resource::new(|| (), |()| load_telegram());
    let toast = RwSignal::new(None::<String>);
    view! {
        <Title text="Telegram · Pengaturan · AI Video Studio" />
        <TopBar crumbs=vec!["Pengaturan", "Telegram"] title="Pengaturan">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
        </TopBar>
        <main
            data-pencil-id="F9ZTFP"
            class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
        >
            <Tabs label="Pengaturan">
                <Tab label="API Keys" href="/pengaturan".to_owned() />
                <Tab label="Telegram" active=true />
                <Tab label="Password" />
            </Tabs>
            <Suspense fallback=|| {
                view! {
                    <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "Memuat pengaturan Telegram…"
                    </p>
                }
            }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(view) => view! { <Columns view toast /> }.into_any(),
                        Err(_) => {
                            view! {
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Pengaturan Telegram tidak bisa dimuat"
                                    description="Terjadi kesalahan di server. Muat ulang halaman sebentar lagi."
                                />
                            }
                                .into_any()
                        }
                    }
                })}
            </Suspense>
        </main>
        <ToastHost message=toast />
    }
}

#[component]
fn Columns(view: TelegramView, toast: RwSignal<Option<String>>) -> impl IntoView {
    let TelegramView {
        token,
        bot,
        chat,
        link_code,
        notifications,
    } = view;
    let saved = RwSignal::new(token);
    let bot = RwSignal::new(bot);
    let chat = RwSignal::new(chat);
    let code = RwSignal::new(link_code);

    // Waiting for /start (or a new bot's name): check again shortly.
    let status = Resource::new(|| (), |()| load_telegram());
    Effect::new(move |_| {
        if let Some(Ok(view)) = status.get() {
            bot.set(view.bot);
            chat.set(view.chat);
            code.set(view.link_code);
        }
    });
    Effect::new(move |_| {
        let waiting = saved.with(Option::is_some) && chat.with(Option::is_none);
        if waiting {
            set_timeout(move || status.refetch(), POLL);
        }
    });
    // A newly saved token may be another bot: ask again at once.
    Effect::new(move |previous: Option<bool>| {
        let has_token = saved.with(Option::is_some);
        if previous.is_some() {
            status.refetch();
        }
        has_token
    });

    let title = Signal::derive(move || match bot.get() {
        Some(bot) => format!("{} · {bot}", KeyProvider::Telegram.title()),
        None => KeyProvider::Telegram.title().to_owned(),
    });

    view! {
        <div data-pencil-id="txSY8" class="flex w-full flex-wrap items-start gap-[var(--space-5)]">
            <section
                data-pencil-id="m2BfT"
                class="flex min-w-[420px] flex-1 flex-col gap-[var(--space-4)] rounded-[var(--radius-lg)] border border-[color:var(--border)] bg-[var(--surface)] p-[var(--space-5)]"
            >
                <h2 class="text-[17px] font-normal text-[color:var(--text-primary)]">
                    "Hubungkan bot Telegram"
                </h2>
                <Step number=1 done=Signal::derive(move || saved.with(Option::is_some))>
                    <StepTitle text="Buat bot lewat @BotFather" />
                    <StepText text="Kirim /newbot, beri nama, lalu salin token bot." />
                </Step>
                <Step number=2 done=Signal::derive(move || saved.with(Option::is_some))>
                    <StepTitle text="Tempel token bot" />
                    <ApiKeyRow provider=KeyProvider::Telegram saved toast open_when_empty=true title />
                </Step>
                <Step number=3 done=Signal::derive(move || chat.with(Option::is_some))>
                    <StepTitle text="Kirim /start ke bot dari akun Anda" />
                    <StepText text="Kirim beserta kode di bawah (berlaku 15 menit). Bot hanya akan merespons chat yang terhubung di sini." />
                    <LinkState
                        saved=Signal::derive(move || saved.with(Option::is_some))
                        chat
                        code
                        bot
                        status
                        toast
                    />
                </Step>
            </section>
            <Events notifications linked=Signal::derive(move || chat.with(Option::is_some)) toast />
        </div>
    }
}

/// One numbered step: a done marker (check) or its number.
#[component]
fn Step(number: u8, done: Signal<bool>, children: Children) -> impl IntoView {
    let marker = move || {
        if done.get() {
            view! {
                <span class="flex size-[26px] shrink-0 items-center justify-center rounded-[var(--radius-pill)] border border-[color:var(--success)] bg-[var(--success-soft)] text-[color:var(--success)]">
                    <Icon name=IconName::Check size=12 />
                </span>
            }
            .into_any()
        } else {
            view! {
                <span class="flex size-[26px] shrink-0 items-center justify-center rounded-[var(--radius-pill)] border border-[color:var(--accent-hover)] bg-[var(--accent)] text-[12px] font-semibold text-[color:var(--on-accent)]">
                    {number}
                </span>
            }
            .into_any()
        }
    };
    view! {
        <div class="flex w-full items-start gap-[14px]">
            {marker}
            <div class="flex min-w-0 flex-1 flex-col gap-[10px]">{children()}</div>
        </div>
    }
}

#[component]
fn StepTitle(text: &'static str) -> impl IntoView {
    view! { <p class="text-[14px] font-medium text-[color:var(--text-primary)]">{text}</p> }
}

#[component]
fn StepText(text: &'static str) -> impl IntoView {
    view! {
        <p class="text-[13px] leading-[1.5] text-[color:var(--text-secondary)]">{text}</p>
    }
}

/// Step 3's state: waiting for `/start <code>` (the code, and a t.me
/// link that sends it), or the linked chat.
#[component]
fn LinkState(
    saved: Signal<bool>,
    chat: RwSignal<Option<String>>,
    code: RwSignal<Option<String>>,
    bot: RwSignal<Option<String>>,
    status: Resource<Result<TelegramView, ServerFnError>>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let unlink = ServerAction::<UnlinkTelegramChat>::new();
    Effect::new(move |_| {
        if let Some(Ok(())) = unlink.value().get() {
            chat.set(None);
            // A fresh code for the next link.
            status.refetch();
            toast.set(Some(
                "Chat diputus. Kirim /start dengan kode baru dari akun Anda.".to_owned(),
            ));
        }
    });
    let command = move || {
        code.get()
            .map(|code| format!("/start {code}"))
            .unwrap_or_else(|| "/start".to_owned())
    };
    let deep_link = move || {
        let bot = bot.get()?;
        let code = code.get()?;
        Some(format!(
            "https://t.me/{}?start={code}",
            bot.trim_start_matches('@')
        ))
    };
    move || {
        match chat.get() {
        Some(name) => {
            let label = if name.is_empty() {
                "Terhubung".to_owned()
            } else {
                format!("Terhubung dengan {name}")
            };
            view! {
                <div class="flex flex-wrap items-center gap-[var(--space-3)]">
                    <span class="flex items-center gap-[10px] rounded-[var(--radius-sm)] border border-[color:color-mix(in_srgb,var(--success)_27%,transparent)] bg-[var(--success-soft)] px-[14px] py-[10px] text-[13px] text-[color:var(--success)]">
                        <Icon name=IconName::CircleCheck size=14 />
                        {label}
                    </span>
                    <Button
                        kind=ButtonKind::Ghost
                        size=ButtonSize::Sm
                        on:click=move |_| {
                            unlink.dispatch(UnlinkTelegramChat {});
                        }
                    >
                        "Putuskan"
                    </Button>
                </div>
            }
            .into_any()
        }
        None if saved.get() => view! {
            <div class="flex flex-col gap-[10px]">
                <code
                    data-pencil-id="n8zQM7"
                    class="w-fit rounded-[var(--radius-sm)] border border-[color:var(--border)] bg-[var(--surface-2)] px-[14px] py-[10px] font-mono text-[14px] text-[color:var(--text-primary)] select-all"
                >
                    {command}
                </code>
                {move || {
                    deep_link()
                        .map(|href| {
                            view! {
                                <a
                                    data-pencil-id="j4NYY"
                                    href=href
                                    target="_blank"
                                    rel="noopener"
                                    class="w-fit text-[13px] text-[color:var(--accent-hover)] underline"
                                >
                                    "Buka bot di Telegram dengan kode ini"
                                </a>
                            }
                        })
                }}
                <span
                    data-pencil-id="A0eSlO"
                    class="flex w-fit items-center gap-[10px] rounded-[var(--radius-sm)] border border-[color:color-mix(in_srgb,var(--info)_27%,transparent)] bg-[var(--info-soft)] px-[14px] py-[10px] text-[13px] text-[color:var(--info)]"
                >
                    <span class="animate-spin">
                        <Icon name=IconName::LoaderCircle size=14 />
                    </span>
                    "Menunggu /start dari Telegram…"
                </span>
            </div>
        }
        .into_any(),
        None => view! {
            <p class="text-[13px] text-[color:var(--text-muted)]">
                "Simpan token bot dulu, lalu kirim /start."
            </p>
        }
        .into_any(),
    }
    }
}

/// The *Kirim notifikasi untuk* card: one toggle per event (saved as soon
/// as it changes) and the test message.
#[component]
fn Events(
    notifications: NotificationForm,
    linked: Signal<bool>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let gate_waiting = RwSignal::new(notifications.gate_waiting);
    let final_video = RwSignal::new(notifications.final_video);
    let failed = RwSignal::new(notifications.failed);
    let spending = RwSignal::new(notifications.spending);
    let autopilot = RwSignal::new(notifications.autopilot_summary);

    let save = ServerAction::<SaveTelegramNotifications>::new();
    Effect::new(move |first: Option<()>| {
        let form = NotificationForm {
            gate_waiting: gate_waiting.get(),
            final_video: final_video.get(),
            failed: failed.get(),
            spending: spending.get(),
            autopilot_summary: autopilot.get(),
        };
        if first.is_some() {
            save.dispatch(SaveTelegramNotifications { form });
        }
    });
    Effect::new(move |_| match save.value().get() {
        Some(Ok(())) => toast.set(Some("Notifikasi tersimpan.".to_owned())),
        Some(Err(_)) => toast.set(Some("Notifikasi belum tersimpan. Coba lagi.".to_owned())),
        None => {}
    });

    let test = ServerAction::<SendTelegramTest>::new();
    Effect::new(move |_| {
        let message = match test.value().get() {
            Some(Ok(TestMessageOutcome::Sent)) => {
                "Pesan tes terkirim. Cek Telegram Anda.".to_owned()
            }
            Some(Ok(TestMessageOutcome::NotLinked)) => {
                "Belum ada chat yang terhubung. Kirim /start dengan kodenya dulu.".to_owned()
            }
            Some(Ok(TestMessageOutcome::Refused(reason))) => {
                format!("Telegram menolak pesan tes ({reason}).")
            }
            Some(Err(_)) => "Terjadi kesalahan di server. Coba lagi.".to_owned(),
            None => return,
        };
        toast.set(Some(message));
    });
    let test_disabled = Signal::derive(move || !linked.get() || test.pending().get());

    view! {
        <section
            data-pencil-id="NFzfR"
            class="flex w-[400px] max-w-full flex-col gap-[4px] rounded-[var(--radius-lg)] border border-[color:var(--border)] bg-[var(--surface)] p-[20px]"
        >
            <h2 class="text-[15px] font-medium text-[color:var(--text-primary)]">
                "Kirim notifikasi untuk"
            </h2>
            <ToggleRow
                id="notify-gate"
                title="Review Gate menunggu"
                description="Idea & Story bisa dijawab langsung dari chat"
                checked=gate_waiting
            />
            <ToggleRow
                id="notify-final"
                title="Final Video siap"
                description="Dengan link unduhan"
                checked=final_video
            />
            <ToggleRow
                id="notify-failed"
                title="Produksi gagal"
                description="Dengan langkah yang gagal"
                checked=failed
            />
            <ToggleRow
                id="notify-spending"
                title="Batas pengeluaran"
                description="Saat 80% dan 100% Monthly Spending Limit"
                checked=spending
            />
            <ToggleRow
                id="notify-autopilot"
                title="Autopilot menyetujui"
                description="Ringkasan harian"
                checked=autopilot
            />
            <Button
                kind=ButtonKind::Secondary
                icon=IconName::Send
                class="w-full disabled:opacity-45"
                disabled=test_disabled
                on:click=move |_| {
                    test.dispatch(SendTelegramTest {});
                }
            >
                "Kirim pesan tes"
            </Button>
        </section>
    }
}
