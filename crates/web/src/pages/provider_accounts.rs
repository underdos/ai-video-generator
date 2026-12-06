use leptos::prelude::*;

use crate::api_keys::{
    AccountOutcome, AccountView, ActivateProviderAccount, AddProviderAccount,
    DeleteProviderAccount, EditProviderAccount, KeyProvider, ProviderAccountsView, SavedKey,
    list_provider_accounts, provider_accounts,
};
use crate::components::{
    Alert, AlertTone, ApiKeyRow, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon, IconName,
    Input, ToastHost,
};

/// S7-01 (`cYlQv`) key list `XgXkO`: every provider on the API Keys tab with
/// its Provider Accounts. A provider with one account (or none) keeps the
/// API Key Row (`n2HTS`) with "Kelola akun"; with several, or once the
/// Operator opens "Kelola akun", it shows the account group (`Hae3K`).
#[component]
pub fn ProviderAccountList() -> impl IntoView {
    let lists = Resource::new(|| (), |()| list_provider_accounts());
    let toast = RwSignal::new(None::<String>);
    view! {
        <Suspense fallback=|| {
            view! {
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Memuat akun provider…"
                </p>
            }
        }>
            {move || Suspend::new(async move {
                match lists.await {
                    Ok(lists) => {
                        lists
                            .into_iter()
                            .map(|list| view! { <ProviderAccounts list toast /> })
                            .collect_view()
                            .into_any()
                    }
                    Err(_) => {
                        view! {
                            <Alert
                                tone=AlertTone::Danger
                                title="Akun provider tidak bisa dimuat"
                                description="Terjadi kesalahan di server. Muat ulang halaman sebentar lagi."
                            />
                        }
                            .into_any()
                    }
                }
            })}
        </Suspense>
        <ToastHost message=toast />
    }
}

/// Which form, if any, is open in a provider's account group (one at a
/// time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Open {
    Nothing,
    Add,
    Edit(i64),
    Delete(i64),
}

/// One provider: the single-account row or the account group.
#[component]
fn ProviderAccounts(list: ProviderAccountsView, toast: RwSignal<Option<String>>) -> impl IntoView {
    let provider = list.provider;
    let saved = RwSignal::new(list.active().and_then(AccountView::saved_key));
    let accounts = RwSignal::new(list.accounts);
    let managing = RwSignal::new(false);

    // A key entered in the single-account row ("Isi" or "Ganti") becomes
    // the active account's key: reload the accounts behind the row.
    Effect::new(move |ran: Option<()>| {
        saved.track();
        if ran.is_some() {
            leptos::task::spawn_local(async move {
                if let Ok(view) = provider_accounts(provider).await {
                    accounts.set(view.accounts);
                }
            });
        }
    });

    let summary = Signal::derive(move || {
        accounts.with(|accounts| {
            let label = accounts
                .iter()
                .find(|account| account.active)
                .map_or(String::new(), |account| format!(" · {}", account.label));
            let region = accounts
                .iter()
                .find(|account| account.active)
                .and_then(|account| account.region.clone())
                .map_or(String::new(), |region| format!(" · {region}"));
            format!(
                "{} akun{label}{region} · {}",
                accounts.len(),
                provider.usage_inline()
            )
        })
    });
    let grouped = move || managing.get() || accounts.with(|accounts| accounts.len() > 1);

    move || {
        if grouped() {
            view! { <AccountGroup provider accounts saved toast /> }.into_any()
        } else {
            view! {
                <ApiKeyRow
                    provider
                    saved
                    toast
                    summary
                    manage=Callback::new(move |()| managing.set(true))
                />
            }
            .into_any()
        }
    }
}

/// `Hae3K` · a provider's account group: head, accounts, add-account form.
#[component]
fn AccountGroup(
    provider: KeyProvider,
    accounts: RwSignal<Vec<AccountView>>,
    /// The active account's key, kept in step for the single-account row.
    saved: RwSignal<Option<SavedKey>>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let open = RwSignal::new(Open::Nothing);
    let problem = RwSignal::new(None::<String>);
    let activate = ServerAction::<ActivateProviderAccount>::new();
    let delete = ServerAction::<DeleteProviderAccount>::new();

    // Applies a finished command: the new account list, or what went wrong.
    let apply = move |result: Result<AccountOutcome, ServerFnError>, done: String| match result {
        Ok(AccountOutcome::Done(view)) => {
            saved.set(view.active().and_then(AccountView::saved_key));
            accounts.set(view.accounts);
            open.set(Open::Nothing);
            problem.set(None);
            toast.set(Some(done));
        }
        Ok(AccountOutcome::ActiveAccountInUse) => problem.set(Some(
            "Akun aktif tidak bisa dihapus selama masih ada akun lain. Aktifkan akun lain dulu."
                .into(),
        )),
        Ok(AccountOutcome::NotFound) => {
            problem.set(Some("Akun ini sudah tidak ada. Muat ulang halaman.".into()));
        }
        Ok(_) | Err(_) => problem.set(Some("Terjadi kesalahan di server. Coba lagi.".into())),
    };
    Effect::new(move |_| {
        if let Some(result) = activate.value().get() {
            let label = accounts.with_untracked(|accounts| {
                accounts
                    .iter()
                    .find(|account| account.active)
                    .map(|account| account.label.clone())
            });
            let done_label = match &result {
                Ok(AccountOutcome::Done(view)) => view.active().map(|a| a.label.clone()),
                _ => label,
            };
            apply(
                result,
                format!(
                    "Akun {} aktif. Panggilan {} berikutnya memakai akun ini.",
                    done_label.unwrap_or_default(),
                    provider.name()
                ),
            );
        }
    });
    Effect::new(move |_| {
        if let Some(result) = delete.value().get() {
            apply(result, "Akun dihapus.".into());
        }
    });

    let count = move || format!("{} akun", accounts.with(Vec::len));
    let rows = move || {
        accounts
            .get()
            .into_iter()
            .map(|account| {
                let id = account.id;
                match open.get() {
                    Open::Edit(editing) if editing == id => view! {
                        <EditAccountForm provider account accounts saved open toast />
                    }
                    .into_any(),
                    Open::Delete(deleting) if deleting == id => view! {
                        <DeleteConfirm id label=account.label delete provider open />
                    }
                    .into_any(),
                    _ => view! { <AccountRow account activate provider open problem /> }.into_any(),
                }
            })
            .collect_view()
    };

    view! {
        <section
            data-pencil-id="Hae3K"
            aria-label=provider.title()
            class="flex w-full flex-col gap-[12px] rounded-[var(--radius-md)] border border-[color:var(--border)] bg-[var(--surface)] p-[16px]"
        >
            <div class="flex w-full items-center gap-[12px]">
                <div class="flex size-[36px] shrink-0 items-center justify-center rounded-[var(--radius-md)] bg-[var(--surface-3)] text-[color:var(--text-secondary)]">
                    <Icon name=provider.icon() size=18 />
                </div>
                <div class="flex min-w-0 flex-1 flex-col gap-[2px]">
                    <p class="text-[length:var(--text-body)] font-semibold text-[color:var(--text-primary)]">
                        {provider.title()}
                    </p>
                    <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                        {provider.usage()}
                    </p>
                </div>
                <span class="text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                    {count}
                </span>
                <Button
                    kind=ButtonKind::Secondary
                    size=ButtonSize::Sm
                    icon=IconName::Plus
                    on:click=move |_| {
                        problem.set(None);
                        open.set(Open::Add);
                    }
                >
                    "Tambah akun"
                </Button>
            </div>
            {move || {
                problem
                    .get()
                    .map(|description| {
                        view! {
                            <Alert tone=AlertTone::Danger title="Belum bisa" description />
                        }
                    })
            }}
            <div class="flex w-full flex-col gap-[8px]">{rows}</div>
            {move || {
                (open.get() == Open::Add)
                    .then(|| view! { <AddAccountForm provider accounts saved open toast /> })
            }}
        </section>
    }
}

/// `D791Zg` (active) / `LKKtI` (inactive) · one account in its group.
#[component]
fn AccountRow(
    account: AccountView,
    activate: ServerAction<ActivateProviderAccount>,
    provider: KeyProvider,
    open: RwSignal<Open>,
    problem: RwSignal<Option<String>>,
) -> impl IntoView {
    let id = account.id;
    let pending = activate.pending();
    let activate_this = move |_| {
        problem.set(None);
        activate.dispatch(ActivateProviderAccount { provider, id });
    };
    let (pencil_id, row_class) = if account.active {
        (
            "D791Zg",
            "bg-[var(--accent-soft)] border-[color:var(--accent-border)]",
        )
    } else {
        (
            "LKKtI",
            "bg-[var(--bg-raised)] border-[color:var(--border)]",
        )
    };
    let status = match (&account.masked, account.quota_warning) {
        (None, _) => view! { <Badge tone=BadgeTone::Danger label="Tidak terbaca" /> },
        (Some(_), true) => {
            let label = format!("Kuota {}%", account.quota_used_percent.unwrap_or(100));
            view! { <Badge tone=BadgeTone::Warning label /> }
        }
        (Some(_), false) => view! { <Badge tone=BadgeTone::Success label="Valid" /> },
    };
    let detail = match &account.region {
        Some(region) => format!("Ditambahkan {} · {region}", account.added),
        None => format!("Ditambahkan {}", account.added),
    };
    let label = account.label.clone();
    let radio = if account.active {
        view! {
            <span
                role="img"
                aria-label="Akun aktif"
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
                <p class="text-[length:var(--text-xs)] text-[color:var(--text-muted)]">{detail}</p>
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
                "Ganti key"
            </Button>
            <button
                type="button"
                data-pencil-id="JmGBh"
                aria-label=format!("Hapus akun {}", account.label)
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

/// Asks before an account is deleted.
#[component]
pub(crate) fn DeleteConfirm(
    id: i64,
    label: String,
    delete: ServerAction<DeleteProviderAccount>,
    provider: KeyProvider,
    open: RwSignal<Open>,
) -> impl IntoView {
    let pending = delete.pending();
    view! {
        <div class="flex w-full items-center gap-[12px] rounded-[var(--radius-md)] border border-[color:color-mix(in_srgb,var(--danger)_33%,transparent)] bg-[var(--danger-soft)] px-[12px] py-[10px]">
            <p class="min-w-0 flex-1 text-[length:var(--text-sm)] text-[color:var(--text-primary)]">
                {format!(
                    "Hapus akun {}? {}-nya dihapus dari studio.",
                    label,
                    capitalized(provider.secret_noun()),
                )}
            </p>
            <Button
                kind=ButtonKind::Danger
                size=ButtonSize::Sm
                disabled=pending
                on:click=move |_| {
                    delete.dispatch(DeleteProviderAccount { provider, id });
                }
            >
                "Hapus"
            </Button>
            <Button kind=ButtonKind::Ghost size=ButtonSize::Sm on:click=move |_| open.set(Open::Nothing)>
                "Batal"
            </Button>
        </div>
    }
}

/// The field errors of an account form, from the command's outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FormErrors {
    label: Option<String>,
    key: Option<String>,
    region: Option<String>,
}

pub(crate) fn form_errors(
    provider: KeyProvider,
    outcome: Option<Result<AccountOutcome, ServerFnError>>,
) -> FormErrors {
    let mut errors = FormErrors::default();
    match outcome {
        Some(Ok(AccountOutcome::LabelMissing)) => {
            errors.label = Some("Beri nama akun, mis. Pribadi atau Kantor.".into());
        }
        Some(Ok(AccountOutcome::LabelTooLong)) => {
            errors.label = Some("Nama akun paling banyak 40 karakter.".into());
        }
        Some(Ok(AccountOutcome::LabelTaken)) => {
            errors.label = Some(format!(
                "Nama ini sudah dipakai akun {} lain.",
                provider.name()
            ));
        }
        Some(Ok(AccountOutcome::Empty)) => {
            errors.key = Some(format!(
                "Tempel {} terlebih dahulu.",
                provider.secret_noun()
            ));
        }
        Some(Ok(AccountOutcome::Region)) => {
            errors.region = Some("Isi region, mis. southeastasia.".into());
        }
        Some(Ok(AccountOutcome::Rejected { reason })) => {
            errors.key = Some(format!(
                "{} menolak {} ini ({reason}). Tidak ada yang disimpan.",
                provider.name(),
                provider.secret_noun()
            ));
        }
        Some(Ok(AccountOutcome::Unavailable { reason })) => {
            errors.key = Some(format!(
                "{} tidak bisa dihubungi ({reason}). {} belum disimpan, coba lagi.",
                provider.name(),
                capitalized(provider.secret_noun())
            ));
        }
        Some(Ok(AccountOutcome::SingleAccount)) => {
            errors.label = Some(format!("{} hanya menyimpan satu akun.", provider.name()));
        }
        Some(Ok(AccountOutcome::NotFound)) => {
            errors.label = Some("Akun ini sudah tidak ada. Muat ulang halaman.".into());
        }
        Some(Ok(AccountOutcome::ActiveAccountInUse)) | Some(Err(_)) => {
            errors.key = Some("Terjadi kesalahan di server. Coba lagi.".into());
        }
        Some(Ok(AccountOutcome::Done(_))) | None => {}
    }
    errors
}

/// `XOxke` · Form · Tambah akun: name, key (and region), tested on save.
#[component]
fn AddAccountForm(
    provider: KeyProvider,
    accounts: RwSignal<Vec<AccountView>>,
    saved: RwSignal<Option<SavedKey>>,
    open: RwSignal<Open>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let action = ServerAction::<AddProviderAccount>::new();
    let label = RwSignal::new(String::new());
    let key = RwSignal::new(String::new());
    let region = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(AccountOutcome::Done(view))) = action.value().get() {
            saved.set(view.active().and_then(AccountView::saved_key));
            accounts.set(view.accounts);
            open.set(Open::Nothing);
            toast.set(Some(format!(
                "Akun {} valid dan tersimpan (terenkripsi).",
                label.get_untracked().trim()
            )));
        }
    });
    let errors = Signal::derive(move || form_errors(provider, action.value().get()));
    view! {
        <ActionForm action attr:class="contents">
            <AccountFields
                provider
                title=format!("Akun baru · {}", provider.name())
                label
                key
                region
                key_placeholder=provider.key_placeholder()
                key_help=Signal::stored(
                    format!("Dites ke {} sebelum disimpan. Tersimpan terenkripsi.", provider.name()),
                )
                errors
                testing=action.pending()
                open
                id=None
            />
        </ActionForm>
    }
}

/// "Ganti key" · the same form for an existing account: rename it and,
/// with a new key, test and replace its key.
#[component]
fn EditAccountForm(
    provider: KeyProvider,
    account: AccountView,
    accounts: RwSignal<Vec<AccountView>>,
    saved: RwSignal<Option<SavedKey>>,
    open: RwSignal<Open>,
    toast: RwSignal<Option<String>>,
) -> impl IntoView {
    let action = ServerAction::<EditProviderAccount>::new();
    let label = RwSignal::new(account.label.clone());
    let key = RwSignal::new(String::new());
    let region = RwSignal::new(account.region.clone().unwrap_or_default());
    Effect::new(move |_| {
        if let Some(Ok(AccountOutcome::Done(view))) = action.value().get() {
            saved.set(view.active().and_then(AccountView::saved_key));
            accounts.set(view.accounts);
            open.set(Open::Nothing);
            toast.set(Some(format!(
                "Akun {} tersimpan.",
                label.get_untracked().trim()
            )));
        }
    });
    let errors = Signal::derive(move || form_errors(provider, action.value().get()));
    view! {
        <ActionForm action attr:class="contents">
            <AccountFields
                provider
                title=format!("Ganti key · {}", account.label)
                label
                key
                region
                key_placeholder="Kosongkan bila hanya mengganti nama"
                key_help=Signal::stored(
                    format!("Key baru dites ke {} sebelum disimpan.", provider.name()),
                )
                errors
                testing=action.pending()
                open
                id=Some(account.id)
            />
        </ActionForm>
    }
}

/// The inside of an account form (`XOxke`): title, fields, actions.
#[component]
pub(crate) fn AccountFields(
    provider: KeyProvider,
    title: String,
    label: RwSignal<String>,
    key: RwSignal<String>,
    region: RwSignal<String>,
    key_placeholder: &'static str,
    key_help: Signal<String>,
    errors: Signal<FormErrors>,
    #[prop(into)] testing: Signal<bool>,
    open: RwSignal<Open>,
    /// The account being edited; `None` for a new one.
    id: Option<i64>,
) -> impl IntoView {
    let (label_id, key_id, region_id) = provider.account_field_ids();
    let label_error = Signal::derive(move || errors.get().label);
    let key_error = Signal::derive(move || errors.get().key);
    let region_error = Signal::derive(move || errors.get().region);
    view! {
        <div
            data-pencil-id="XOxke"
            class="flex w-full flex-col gap-[12px] rounded-[var(--radius-md)] border border-dashed border-[color:var(--accent-border)] bg-[var(--bg)] p-[14px]"
        >
            <p class="text-[length:var(--text-sm)] font-semibold text-[color:var(--text-primary)]">
                {title}
            </p>
            <input type="hidden" name="provider" value=provider.slug() />
            {id.map(|id| view! { <input type="hidden" name="id" value=id.to_string() /> })}
            <div class="flex w-full flex-wrap items-start gap-[12px]">
                <div class="w-[240px] max-w-full">
                    <Input
                        label="Nama akun"
                        name="label"
                        id=label_id
                        autocomplete="off"
                        placeholder="Pribadi"
                        help="Hanya untuk Anda, mis. Pribadi atau Kantor."
                        value=label
                        error=label_error
                    />
                </div>
                {provider
                    .needs_region()
                    .then(|| {
                        view! {
                            <div class="w-[180px] max-w-full">
                                <Input
                                    label="Region"
                                    name="region"
                                    id=region_id
                                    autocomplete="off"
                                    placeholder="southeastasia"
                                    value=region
                                    error=region_error
                                />
                            </div>
                        }
                    })}
                <div class="min-w-[200px] flex-1">
                    <Input
                        label=provider.account_secret_label()
                        name="key"
                        id=key_id
                        input_type="password"
                        autocomplete="off"
                        placeholder=key_placeholder
                        value=key
                        error=key_error
                    />
                    {move || {
                        key_error
                            .with(Option::is_none)
                            .then(|| {
                                view! {
                                    <p class="mt-[6px] text-[length:var(--text-xs)] text-[color:var(--text-muted)]">
                                        {key_help.get()}
                                    </p>
                                }
                            })
                    }}
                </div>
            </div>
            <div class="flex items-center gap-[8px]">
                <Button
                    kind=ButtonKind::Primary
                    size=ButtonSize::Sm
                    icon=IconName::Check
                    button_type="submit"
                    disabled=testing
                >
                    {move || if testing.get() { "Mengetes…" } else { "Tes & simpan" }}
                </Button>
                <Button kind=ButtonKind::Ghost size=ButtonSize::Sm on:click=move |_| open.set(Open::Nothing)>
                    "Batal"
                </Button>
            </div>
        </div>
    }
}

/// `token` → `Token`.
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}
