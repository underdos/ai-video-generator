use leptos::prelude::*;
use leptos_meta::Title;

use super::provider_accounts::{AccountFields, DeleteConfirm, Open, form_errors};
use super::settings_tabs::{SettingsTab, SettingsTabs};
use crate::api_keys::{
    AccountOutcome, ActivateProviderAccount, AddProviderAccount, DeleteProviderAccount,
    EditProviderAccount, KeyProvider,
};
use crate::claude_settings::{
    BackendChoice, ClaudeAccountView, ClaudeSettingsView, SetClaudeBackend, TokenStatusView,
    load_claude_settings,
};
use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon, IconName, Segment,
    SegmentedControl, ToastHost, TopBar,
};

/// `/pengaturan/claude` · S6-02 Pengaturan · Claude (`kydox`), with S7-02
/// (`pa3h5`): which backend every Claude job uses, the subscription tokens
/// from `claude setup-token` as accounts (tested on save, stored encrypted,
/// shown masked, one active), their status, and the usage-limit alert
/// (ADR-0007, spec #54 US 7–8).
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

/// The subscription part: how to get a token, the saved tokens, the
/// usage-limit alert, and what it costs.
#[component]
fn Subscription(
    settings: RwSignal<ClaudeSettingsView>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let limit = move || {
        settings.with(|s| match (&s.status, &s.account) {
            (TokenStatusView::LimitReached { at }, Some(account)) => Some(view! {
                <div data-pencil-id="EifVc" class="w-full">
                    <Alert
                        tone=AlertTone::Warning
                        icon=IconName::Pause
                        title=format!("Batas pemakaian akun “{account}” tercapai · reset {at}")
                        description="Pipeline dijeda dan lanjut otomatis setelah reset. Mau lebih cepat? Aktifkan akun lain — produksi yang menunggu langsung lanjut dengan akun itu."
                    />
                </div>
            }),
            _ => None,
        })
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
        <TokenAccounts settings toast />
        {limit}
        <Alert
            tone=AlertTone::Info
            title="Dihitung $0 terhadap budget"
            description=estimate
        />
    }
}

const PROVIDER: KeyProvider = KeyProvider::ClaudeSubscription;

/// `buW4q` · Token Accounts: one token per Claude account, the active one
/// used by every Claude job (spec #54, US 7–8).
#[component]
fn TokenAccounts(
    settings: RwSignal<ClaudeSettingsView>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let open = RwSignal::new(if settings.with_untracked(|s| s.accounts.is_empty()) {
        Open::Add
    } else {
        Open::Nothing
    });
    let problem = RwSignal::new(None::<String>);
    let activate = ServerAction::<ActivateProviderAccount>::new();
    let delete = ServerAction::<DeleteProviderAccount>::new();

    // A command went through: reload the tab (statuses, the alert) and say so.
    let done = Callback::new(move |message: String| {
        open.set(Open::Nothing);
        problem.set(None);
        toast.set(Some(message));
        leptos::task::spawn_local(async move {
            if let Ok(view) = load_claude_settings().await {
                settings.set(view);
            }
        });
    });
    let apply = move |result: Result<AccountOutcome, ServerFnError>, message: String| match result {
        Ok(AccountOutcome::Done(_)) => done.run(message),
        Ok(AccountOutcome::ActiveAccountInUse) => problem.set(Some(
            "Token aktif tidak bisa dihapus selama masih ada token lain. Aktifkan token lain dulu."
                .into(),
        )),
        Ok(AccountOutcome::NotFound) => {
            problem.set(Some(
                "Token ini sudah tidak ada. Muat ulang halaman.".into(),
            ));
        }
        Ok(_) | Err(_) => problem.set(Some("Terjadi kesalahan di server. Coba lagi.".into())),
    };
    Effect::new(move |_| {
        if let Some(result) = activate.value().get() {
            let label = match &result {
                Ok(AccountOutcome::Done(view)) => view
                    .active()
                    .map(|account| account.label.clone())
                    .unwrap_or_default(),
                _ => String::new(),
            };
            apply(
                result,
                format!(
                    "Akun {label} aktif. Langkah Claude berikutnya memakai token ini; produksi yang menunggu kuota langsung lanjut."
                ),
            );
        }
    });
    Effect::new(move |_| {
        if let Some(result) = delete.value().get() {
            apply(result, "Token dihapus.".into());
        }
    });

    let rows = move || {
        settings
            .with(|s| s.accounts.clone())
            .into_iter()
            .map(|account| match open.get() {
                Open::Edit(editing) if editing == account.id => {
                    view! { <EditTokenForm account open done /> }.into_any()
                }
                Open::Delete(deleting) if deleting == account.id => view! {
                    <DeleteConfirm id=account.id label=account.label delete provider=PROVIDER open />
                }
                .into_any(),
                _ => view! { <TokenRow account activate open problem /> }.into_any(),
            })
            .collect_view()
    };

    view! {
        <div data-pencil-id="buW4q" class="flex w-full flex-col gap-[10px]">
            <div data-pencil-id="rXuVk" class="flex w-full items-center gap-[12px]">
                <div class="flex min-w-0 flex-1 flex-col gap-[2px]">
                    <h3 class="text-[length:var(--text-body)] font-semibold text-[color:var(--text-primary)]">
                        "Token langganan"
                    </h3>
                    <p class="text-[length:var(--text-xs)] leading-[1.45] text-[color:var(--text-muted)]">
                        "Satu token per akun Claude. Yang aktif dipakai semua langkah Claude; sisanya disimpan untuk dipakai nanti."
                    </p>
                </div>
                <Button
                    kind=ButtonKind::Secondary
                    size=ButtonSize::Sm
                    icon=IconName::Plus
                    on:click=move |_| {
                        problem.set(None);
                        open.set(Open::Add);
                    }
                >
                    "Tambah token"
                </Button>
            </div>
            {move || {
                problem
                    .get()
                    .map(|description| {
                        view! { <Alert tone=AlertTone::Danger title="Belum bisa" description /> }
                    })
            }}
            {rows}
            {move || (open.get() == Open::Add).then(|| view! { <AddTokenForm open done /> })}
        </div>
    }
}

/// `FXgw1` (active) / `dfD9v` (inactive) · one saved token.
#[component]
fn TokenRow(
    account: ClaudeAccountView,
    activate: ServerAction<ActivateProviderAccount>,
    open: RwSignal<Open>,
    problem: RwSignal<Option<String>>,
) -> impl IntoView {
    let id = account.id;
    let pending = activate.pending();
    let activate_this = move |_| {
        problem.set(None);
        activate.dispatch(ActivateProviderAccount {
            provider: PROVIDER,
            id,
        });
    };
    let (pencil_id, row_class) = if account.active {
        (
            "FXgw1",
            "bg-[var(--accent-soft)] border-[color:var(--accent-border)]",
        )
    } else {
        (
            "dfD9v",
            "bg-[var(--bg-raised)] border-[color:var(--border)]",
        )
    };
    let status = match &account.status {
        TokenStatusView::Missing => {
            view! { <Badge tone=BadgeTone::Danger label="Tidak terbaca" /> }
        }
        TokenStatusView::Valid { .. } => view! { <Badge tone=BadgeTone::Success label="Valid" /> },
        TokenStatusView::LimitReached { at } => {
            let label = format!("Batas tercapai · reset {at} WIB");
            view! { <Badge tone=BadgeTone::Warning label /> }
        }
    };
    let label = account.label.clone();
    let radio = if account.active {
        view! {
            <span
                role="img"
                aria-label="Token aktif"
                class="size-[18px] shrink-0 rounded-[var(--radius-pill)] border-[5px] border-[color:var(--accent)] bg-[var(--on-accent)]"
            ></span>
        }
        .into_any()
    } else {
        view! {
            <button
                type="button"
                aria-label=format!("Aktifkan {label}")
                disabled=pending
                on:click=activate_this
                class="size-[18px] shrink-0 cursor-pointer rounded-[var(--radius-pill)] border border-[color:var(--border-strong)] bg-[var(--surface)]"
            ></button>
        }
        .into_any()
    };
    view! {
        <div
            data-pencil-id=pencil_id
            class=format!(
                "flex w-full items-center gap-[12px] rounded-[var(--radius-md)] border px-[12px] py-[10px] {row_class}",
            )
        >
            {radio}
            <div class="flex min-w-0 flex-1 flex-col gap-[2px]">
                <div class="flex items-center gap-[8px]">
                    <p class="text-[length:var(--text-body)] font-medium text-[color:var(--text-primary)]">
                        {account.label.clone()}
                    </p>
                    {account.active.then(|| view! { <Badge tone=BadgeTone::Accent label="Aktif" /> })}
                </div>
                <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                    {format!("Ditambahkan {} · berlaku s.d. {}", account.added, account.expires)}
                </p>
            </div>
            <span class="font-mono text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                {account.masked.clone().unwrap_or_else(|| "—".to_owned())}
            </span>
            {status}
            {(!account.active)
                .then(|| {
                    view! {
                        <Button
                            kind=ButtonKind::Secondary
                            size=ButtonSize::Sm
                            disabled=pending
                            on:click=activate_this
                        >
                            "Aktifkan"
                        </Button>
                    }
                })}
            <Button
                kind=ButtonKind::Secondary
                size=ButtonSize::Sm
                on:click=move |_| {
                    problem.set(None);
                    open.set(Open::Edit(id));
                }
            >
                "Ganti token"
            </Button>
            <button
                type="button"
                aria-label=format!("Hapus token {}", account.label)
                on:click=move |_| {
                    problem.set(None);
                    open.set(Open::Delete(id));
                }
                class="inline-flex cursor-pointer items-center justify-center rounded-[var(--radius-pill)] px-[10px] py-[6px] text-[color:var(--text-secondary)]"
            >
                <Icon name=IconName::Trash2 size=14 />
            </button>
        </div>
    }
}

/// "Tambah token": a name and a token, tested with the Claude CLI before
/// it is saved.
#[component]
fn AddTokenForm(open: RwSignal<Open>, done: Callback<String>) -> impl IntoView {
    let action = ServerAction::<AddProviderAccount>::new();
    let label = RwSignal::new(String::new());
    let key = RwSignal::new(String::new());
    let region = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(AccountOutcome::Done(_))) = action.value().get() {
            done.run(format!(
                "Token {} valid dan tersimpan (terenkripsi).",
                label.get_untracked().trim()
            ));
        }
    });
    let errors = Signal::derive(move || form_errors(PROVIDER, action.value().get()));
    view! {
        <ActionForm action attr:class="contents">
            <AccountFields
                provider=PROVIDER
                title="Token baru · akun Claude".to_owned()
                label
                key
                region
                key_placeholder="sk-ant-oat01-…"
                key_help=Signal::stored(
                    "Dites dengan Claude CLI sebelum disimpan. Tersimpan terenkripsi; hanya 4 karakter terakhir yang ditampilkan."
                        .to_owned(),
                )
                errors
                testing=action.pending()
                open
                id=None
            />
        </ActionForm>
    }
}

/// "Ganti token": rename an account and, with a new token, test and
/// replace its token.
#[component]
fn EditTokenForm(
    account: ClaudeAccountView,
    open: RwSignal<Open>,
    done: Callback<String>,
) -> impl IntoView {
    let action = ServerAction::<EditProviderAccount>::new();
    let label = RwSignal::new(account.label.clone());
    let key = RwSignal::new(String::new());
    let region = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(AccountOutcome::Done(_))) = action.value().get() {
            done.run(format!("Token {} tersimpan.", label.get_untracked().trim()));
        }
    });
    let errors = Signal::derive(move || form_errors(PROVIDER, action.value().get()));
    view! {
        <ActionForm action attr:class="contents">
            <AccountFields
                provider=PROVIDER
                title=format!("Ganti token · {}", account.label)
                label
                key
                region
                key_placeholder="Kosongkan bila hanya mengganti nama"
                key_help=Signal::stored("Token baru dites dengan Claude CLI sebelum disimpan.".to_owned())
                errors
                testing=action.pending()
                open
                id=Some(account.id)
            />
        </ActionForm>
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
