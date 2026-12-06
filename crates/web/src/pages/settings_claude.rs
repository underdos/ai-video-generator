use leptos::prelude::*;
use leptos_meta::Title;

use super::settings_tabs::{SettingsTab, SettingsTabs};
use crate::claude_settings::{
    BackendChoice, ClaudeSettingsView, SaveClaudeToken, SaveTokenOutcome, SetClaudeBackend,
    TokenStatusView, load_claude_settings,
};
use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon, IconName, Input,
    Segment, SegmentedControl, ToastHost, TopBar,
};

/// `/pengaturan/claude` · S6-02 Pengaturan · Claude (`kydox`): which
/// backend every Claude job uses, the subscription token from `claude
/// setup-token` (tested on save, stored encrypted, shown masked), and its
/// status (ADR-0007).
#[component]
pub fn SettingsClaude() -> impl IntoView {
    let data = Resource::new(|| (), |()| load_claude_settings());
    let toast = RwSignal::new(None::<String>);
    view! {
        <Title text="Claude · Pengaturan · AI Video Studio" />
        <TopBar crumbs=vec!["Pengaturan", "Claude"] title="Pengaturan">
            <button
                type="button"
                aria-label="Notifikasi"
                class="flex size-[36px] items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-2)] border border-[color:var(--border)] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Bell />
            </button>
        </TopBar>
        <main
            data-pencil-id="kydox"
            class="flex flex-1 flex-col gap-[var(--space-5)] overflow-y-auto p-[var(--space-6)]"
        >
            <SettingsTabs active=SettingsTab::Claude />
            <Suspense fallback=|| {
                view! {
                    <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "Memuat pengaturan Claude…"
                    </p>
                }
            }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(view) => view! { <ClaudeCard view toast /> }.into_any(),
                        Err(_) => {
                            view! {
                                <Alert
                                    tone=AlertTone::Danger
                                    title="Pengaturan Claude tidak bisa dimuat"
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

/// The Claude Card (`iDK9r`).
#[component]
fn ClaudeCard(view: ClaudeSettingsView, toast: RwSignal<Option<String>>) -> impl IntoView {
    let settings = RwSignal::new(view);
    let choose = ServerAction::<SetClaudeBackend>::new();
    let backend = move || settings.with(|s| s.backend);
    let pick = move |choice: BackendChoice| {
        if backend() != choice {
            settings.update(|s| s.backend = choice);
            choose.dispatch(SetClaudeBackend { backend: choice });
            toast.set(Some(match choice {
                BackendChoice::Subscription => {
                    "Claude kini memakai langganan (Claude CLI).".to_owned()
                }
                BackendChoice::ApiKey => "Claude kini memakai API key Anthropic.".to_owned(),
            }));
        }
    };
    let subscription = Signal::derive(move || backend() == BackendChoice::Subscription);

    view! {
        <section
            data-pencil-id="iDK9r"
            class="flex w-[720px] max-w-full flex-col items-start gap-[20px] rounded-[var(--radius-lg)] border border-[color:var(--border)] bg-[var(--surface)] p-[var(--space-6)]"
        >
            <div data-pencil-id="XFuLD" class="flex w-full flex-col gap-[var(--space-1)]">
                <h2 class="text-[16px] font-semibold text-[color:var(--text-primary)]">
                    "Backend Claude"
                </h2>
                <p class="text-[13px] leading-[19px] text-[color:var(--text-muted)]">
                    "Claude menulis Story, mengecek Story, membuat Publish Kit, meriset tren, dan menjalankan Quality Check."
                </p>
            </div>
            <SegmentedControl label="Backend Claude">
                <Segment
                    label="Langganan (Claude CLI)"
                    active=subscription
                    on_select=Callback::new(move |()| pick(BackendChoice::Subscription))
                />
                <Segment
                    label="API key"
                    active=Signal::derive(move || !subscription.get())
                    on_select=Callback::new(move |()| pick(BackendChoice::ApiKey))
                />
            </SegmentedControl>
            {move || {
                if subscription.get() {
                    view! { <Subscription settings toast /> }.into_any()
                } else {
                    ().into_any()
                }
            }}
            <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                "Mode API key memakai baris Anthropic di tab API Keys dan dihitung sesuai tarif API."
            </p>
        </section>
    }
}

/// The subscription part: how to get a token, the token, its status, and
/// what it costs.
#[component]
fn Subscription(
    settings: RwSignal<ClaudeSettingsView>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let save = ServerAction::<SaveClaudeToken>::new();
    let token = RwSignal::new(String::new());
    let editing = RwSignal::new(settings.with_untracked(|s| s.token.is_none()));
    let testing = save.pending();

    Effect::new(move |_| {
        if let Some(Ok(SaveTokenOutcome::Saved(view))) = save.value().get() {
            settings.set(view);
            token.set(String::new());
            editing.set(false);
            toast.set(Some(
                "Token langganan valid dan tersimpan (terenkripsi).".to_owned(),
            ));
        }
    });
    let outcome = move || save.value().get();
    let failure = Signal::derive(move || match outcome() {
        Some(Ok(SaveTokenOutcome::Rejected { reason })) => Some(format!(
            "Claude menolak token ini ({reason}). Jalankan lagi claude setup-token lalu tempel tokennya."
        )),
        Some(Ok(SaveTokenOutcome::Unavailable { reason })) => Some(format!(
            "Token belum bisa dites ({reason}). Belum disimpan, coba lagi."
        )),
        Some(Ok(SaveTokenOutcome::Empty)) => Some("Tempel token terlebih dahulu.".to_owned()),
        Some(Err(_)) => Some("Terjadi kesalahan di server. Coba lagi.".to_owned()),
        Some(Ok(SaveTokenOutcome::Saved(_))) | None => None,
    });

    let status = move || {
        if testing.get() {
            return view! { <Badge tone=BadgeTone::Info label="Mengetes…" /> };
        }
        if matches!(outcome(), Some(Ok(SaveTokenOutcome::Rejected { .. }))) {
            return view! { <Badge tone=BadgeTone::Danger label="Ditolak" /> };
        }
        match settings.with(|s| s.status.clone()) {
            TokenStatusView::Missing => {
                view! { <Badge tone=BadgeTone::Neutral label="Belum diisi" /> }
            }
            TokenStatusView::Valid { checked } => {
                let label = format!("Valid · dites {checked}");
                view! { <Badge tone=BadgeTone::Success label /> }
            }
            TokenStatusView::LimitReached { at } => {
                let label = format!("Kuota habis · reset {at}");
                view! { <Badge tone=BadgeTone::Warning label /> }
            }
        }
    };
    let limit = move || match settings.with(|s| s.status.clone()) {
        TokenStatusView::LimitReached { at } => Some(view! {
            <Alert
                tone=AlertTone::Warning
                title=format!("Kuota langganan habis · reset {at}")
                description="Pipeline dijeda dan lanjut otomatis setelah reset. Tidak pindah ke API key, jadi tidak ada tagihan tak terduga."
            />
        }),
        _ => None,
    };
    let estimate = settings.with_untracked(|s| {
        format!(
            "Mode langganan tidak menambah Video Budget maupun Monthly Spending Limit. Estimasi bulan ini (dari CLI, hanya info): {}.",
            s.estimate_this_month
        )
    });

    view! {
        <div data-pencil-id="NtZJ3" class="h-px w-full bg-[var(--border)]"></div>
        <div data-pencil-id="cORqy" class="flex w-full flex-col gap-[14px]">
            <h3 class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                "Hubungkan langganan Claude"
            </h3>
            <Step number="1">
                <p class="text-[13px] leading-[19px] text-[color:var(--text-secondary)]">
                    "Di laptop Anda (yang ada browser-nya), jalankan perintah ini di terminal:"
                </p>
                <code
                    data-pencil-id="YccRG"
                    class="w-fit rounded-[var(--radius-sm)] border border-[color:var(--border)] bg-[var(--bg)] px-[12px] py-[8px] font-mono text-[13px] text-[color:var(--text-primary)]"
                >
                    "claude setup-token"
                </code>
            </Step>
            <Step number="2">
                <p class="text-[13px] leading-[19px] text-[color:var(--text-secondary)]">
                    "Login dengan akun Claude Pro/Max Anda di browser yang terbuka. Token berlaku 1 tahun."
                </p>
            </Step>
            <Step number="3">
                <p class="text-[13px] leading-[19px] text-[color:var(--text-secondary)]">
                    "Salin token yang muncul di terminal, lalu tempel di bawah."
                </p>
            </Step>
        </div>
        <div data-pencil-id="M7PvO" class="flex w-full items-start gap-[var(--space-3)]">
            {move || {
                if editing.get() || failure.with(Option::is_some) {
                    view! {
                        <ActionForm
                            action=save
                            attr:class="flex min-w-0 flex-1 items-start gap-[10px]"
                        >
                            <div class="min-w-0 flex-1">
                                <Input
                                    label="Token langganan"
                                    name="token"
                                    id="claude-token"
                                    input_type="password"
                                    autocomplete="off"
                                    placeholder="sk-ant-oat01-…"
                                    value=token
                                    help="Tersimpan terenkripsi. Hanya 4 karakter terakhir yang ditampilkan."
                                    error=failure
                                />
                            </div>
                            <div class="flex items-center gap-[var(--space-2)] pt-[26px]">
                                {move || {
                                    settings
                                        .with(|s| s.token.is_some())
                                        .then(|| {
                                            view! {
                                                <Button
                                                    kind=ButtonKind::Ghost
                                                    on:click=move |_| {
                                                        save.value().set(None);
                                                        token.set(String::new());
                                                        editing.set(false);
                                                    }
                                                >
                                                    "Batal"
                                                </Button>
                                            }
                                        })
                                }}
                                <Button
                                    kind=ButtonKind::Secondary
                                    button_type="submit"
                                    disabled=testing
                                >
                                    "Tes & Simpan"
                                </Button>
                            </div>
                        </ActionForm>
                        <div class="pt-[30px]">{status}</div>
                    }
                        .into_any()
                } else {
                    view! {
                        <div data-pencil-id="NaCvY" class="flex min-w-0 flex-1 flex-col gap-[6px]">
                            <span class="text-[length:var(--text-sm)] font-medium text-[color:var(--text-secondary)]">
                                "Token langganan"
                            </span>
                            <div class="flex h-[40px] w-full items-center rounded-[var(--radius-sm)] border border-[color:var(--border)] bg-[var(--surface)] px-[var(--space-3)] font-mono text-[length:var(--text-body)] text-[color:var(--text-secondary)]">
                                {move || settings.with(|s| s.token.clone().unwrap_or_default())}
                            </div>
                            <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                                "Tersimpan terenkripsi. Hanya 4 karakter terakhir yang ditampilkan."
                            </p>
                        </div>
                        <div
                            data-pencil-id="J81ak"
                            class="flex flex-col items-end gap-[var(--space-2)] pt-[26px]"
                        >
                            {status}
                            <Button
                                kind=ButtonKind::Secondary
                                size=ButtonSize::Sm
                                on:click=move |_| {
                                    save.value().set(None);
                                    editing.set(true);
                                }
                            >
                                "Ganti"
                            </Button>
                        </div>
                    }
                        .into_any()
                }
            }}
        </div>
        {limit}
        <Alert
            tone=AlertTone::Info
            title="Dihitung $0 terhadap budget"
            description=estimate
        />
    }
}

/// One numbered step of *Hubungkan langganan Claude*.
#[component]
fn Step(number: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="flex w-full items-start gap-[12px]">
            <span class="flex size-[24px] shrink-0 items-center justify-center rounded-full bg-[var(--surface-3)] text-[12px] font-semibold text-[color:var(--text-primary)]">
                {number}
            </span>
            <div class="flex min-w-0 flex-1 flex-col gap-[6px]">{children()}</div>
        </div>
    }
}
