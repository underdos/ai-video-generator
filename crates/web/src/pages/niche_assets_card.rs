//! S9-01 `WYQWo` · Aset Niche: the Operator's own logo, images and `.glb`
//! models that Claude may use in Coded Scenes (spec #75, #83). The list
//! (`XI67O`), the upload button (`McSsK`) and the dropzone (`Cbeh0`).
//!
//! The card sits inside the *Gaya & Suara* form, so it never submits: a file
//! is picked (or dropped), described, and sent by a script to the upload
//! route, and the unsaved edits of the form stay where they are.

use leptos::html;
use leptos::prelude::*;

use crate::components::{
    Alert, AlertTone, Badge, BadgeTone, Button, ButtonKind, ButtonSize, Icon, IconName,
};
use crate::niche_assets::{
    AssetView, DeleteAssetOutcome, DeleteNicheAsset, MAX_ASSET_BYTES, TOO_LARGE_MESSAGE,
    load_niche_assets,
};

/// What the file chooser offers.
const ACCEPT: &str =
    ".png,.jpg,.jpeg,.svg,.glb,image/png,image/jpeg,image/svg+xml,model/gltf-binary";

#[component]
pub fn NicheAssetsCard(niche: i64) -> impl IntoView {
    let refresh = RwSignal::new(0_u32);
    let assets = Resource::new(move || refresh.get(), move |_| load_niche_assets(niche));
    let file_input = NodeRef::<html::Input>::new();
    let picked = RwSignal::new(None::<String>);
    let description = RwSignal::new(String::new());
    // `(is_error, text)` of the last upload.
    let notice = RwSignal::new(None::<(bool, String)>);
    let busy = RwSignal::new(false);
    let dragging = RwSignal::new(false);
    // The asset a delete is waiting to be confirmed for, and how many
    // unfinished Productions use it.
    let confirming = RwSignal::new(None::<(i64, u32)>);
    let asked = RwSignal::new(0_i64);
    let delete = ServerAction::<DeleteNicheAsset>::new();

    Effect::new(move |_| match delete.value().get() {
        Some(Ok(DeleteAssetOutcome::Confirm { productions })) => {
            confirming.set(Some((asked.get_untracked(), productions)));
        }
        Some(Ok(DeleteAssetOutcome::Deleted | DeleteAssetOutcome::NotFound)) => {
            confirming.set(None);
            refresh.update(|n| *n += 1);
        }
        _ => {}
    });

    let pick = move || {
        let file = file_input
            .get_untracked()
            .and_then(|input| input.files())
            .and_then(|files| files.get(0));
        notice.set(None);
        match file {
            Some(file) if file.size() > MAX_ASSET_BYTES as f64 => {
                notice.set(Some((true, TOO_LARGE_MESSAGE.to_owned())));
                picked.set(None);
                if let Some(input) = file_input.get_untracked() {
                    input.set_value("");
                }
            }
            Some(file) => picked.set(Some(file.name())),
            None => picked.set(None),
        }
    };
    let cancel = move || {
        picked.set(None);
        description.set(String::new());
        if let Some(input) = file_input.get_untracked() {
            input.set_value("");
        }
    };
    let upload = move || {
        #[cfg(feature = "hydrate")]
        {
            let Some(file) = file_input
                .get_untracked()
                .and_then(|input| input.files())
                .and_then(|files| files.get(0))
            else {
                return;
            };
            if busy.get_untracked() {
                return;
            }
            let text = description.get_untracked();
            busy.set(true);
            notice.set(None);
            leptos::task::spawn_local(async move {
                let reply = crate::niche_assets::upload(niche, &file, &text).await;
                busy.set(false);
                if reply.ok {
                    picked.set(None);
                    description.set(String::new());
                    if let Some(input) = file_input.get_untracked() {
                        input.set_value("");
                    }
                    refresh.update(|n| *n += 1);
                    notice.set(Some((false, "Aset diunggah.".to_owned())));
                } else {
                    notice.set(Some((true, reply.message)));
                }
            });
        }
    };

    let list = move || {
        Suspend::new(async move {
            match assets.await {
                Ok(list) if list.is_empty() => view! {
                    <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "Belum ada aset. Unggah logo, gambar, atau model 3D pertama Anda."
                    </p>
                }
                .into_any(),
                Ok(list) => list
                    .into_iter()
                    .map(|asset| view! { <AssetRow asset confirming asked delete /> })
                    .collect_view()
                    .into_any(),
                Err(_) => view! {
                    <Alert
                        tone=AlertTone::Danger
                        title="Aset tidak bisa dimuat"
                        description="Terjadi kesalahan di server. Coba muat ulang halaman."
                    />
                }
                .into_any(),
            }
        })
    };
    let notice_view = move || {
        notice.get().map(|(error, text)| {
            let tone = if error {
                AlertTone::Danger
            } else {
                AlertTone::Success
            };
            let title = if error {
                "Aset belum diunggah"
            } else {
                "Aset tersimpan"
            };
            view! { <Alert tone title description=text /> }
        })
    };
    let dropzone_class = move || {
        if dragging.get() {
            "flex w-full flex-col items-center gap-[6px] p-[20px] rounded-[var(--radius-lg)] border border-dashed border-[color:var(--accent)] text-[color:var(--text-primary)]"
        } else {
            "flex w-full flex-col items-center gap-[6px] p-[20px] rounded-[var(--radius-lg)] border border-dashed border-[color:var(--border-strong)] text-[color:var(--text-muted)]"
        }
    };

    view! {
        <section
            data-pencil-id="WYQWo"
            aria-label="Aset Niche"
            class="flex w-full flex-col gap-[var(--space-4)] p-[var(--space-6)] rounded-[var(--radius-lg)] bg-[var(--surface)] border border-[color:var(--border)]"
        >
            <div data-pencil-id="l6gDm" class="flex w-full items-center gap-[var(--space-4)]">
                <div class="flex flex-1 flex-col gap-[var(--space-1)]">
                    <h2 class="text-[16px] font-medium text-[color:var(--text-primary)]">
                        "Aset Niche"
                    </h2>
                    <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                        "Logo, gambar, atau model 3D milik Anda yang boleh dipakai Claude di Coded Scene. Claude hanya melihat nama dan deskripsinya."
                    </p>
                </div>
                <label
                    data-pencil-id="McSsK"
                    class="flex shrink-0 cursor-pointer items-center justify-center gap-[8px] rounded-[var(--radius-pill)] border border-[color:var(--border-strong)] bg-[var(--surface-2)] px-[14px] py-[6px] text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)] hover:border-[color:var(--accent-border)] focus-within:shadow-focus-ring"
                >
                    "Unggah aset"
                    <input
                        node_ref=file_input
                        type="file"
                        accept=ACCEPT
                        class="sr-only"
                        on:change=move |_| pick()
                    />
                </label>
            </div>
            {move || {
                picked
                    .get()
                    .map(|name| {
                        let marker = name.clone();
                        view! {
                            <div
                                data-asset-upload=marker
                                class="flex w-full flex-wrap items-center gap-[var(--space-3)] rounded-[var(--radius-md)] border border-[color:var(--accent-border)] bg-[var(--bg-raised)] p-[12px]"
                            >
                                <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)]">
                                    {name}
                                </span>
                                <input
                                    type="text"
                                    name="asset_description"
                                    aria-label="Deskripsi aset"
                                    placeholder="Deskripsi singkat, mis. Logo kanal, putih, pojok kanan atas"
                                    maxlength="200"
                                    prop:value=move || description.get()
                                    on:input=move |ev| description.set(event_target_value(&ev))
                                    on:keydown=move |ev| {
                                        if ev.key() == "Enter" {
                                            ev.prevent_default();
                                            upload();
                                        }
                                    }
                                    class="min-w-[240px] flex-1 rounded-[var(--radius-sm)] border border-[color:var(--border-strong)] bg-[var(--surface-2)] px-[12px] py-[8px] text-[length:var(--text-sm)] text-[color:var(--text-primary)] placeholder:text-[color:var(--text-muted)] focus:shadow-focus-ring focus:outline-none"
                                />
                                <Button
                                    size=ButtonSize::Sm
                                    icon=IconName::Upload
                                    disabled=busy
                                    on:click=move |_| upload()
                                >
                                    "Unggah"
                                </Button>
                                <Button
                                    kind=ButtonKind::Ghost
                                    size=ButtonSize::Sm
                                    disabled=busy
                                    on:click=move |_| cancel()
                                >
                                    "Batal"
                                </Button>
                            </div>
                        }
                    })
            }}
            {notice_view}
            <div data-pencil-id="XI67O" class="flex w-full flex-col gap-[8px]">
                <Transition fallback=|| {
                    view! {
                        <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                            "Memuat aset…"
                        </p>
                    }
                }>{list}</Transition>
            </div>
            <div
                data-pencil-id="Cbeh0"
                class=dropzone_class
                on:dragover=move |ev| {
                    ev.prevent_default();
                    dragging.set(true);
                }
                on:dragleave=move |_| dragging.set(false)
                on:drop=move |ev| {
                    ev.prevent_default();
                    dragging.set(false);
                    if let (Some(input), Some(files)) = (
                        file_input.get_untracked(),
                        ev.data_transfer().and_then(|transfer| transfer.files()),
                    ) {
                        input.set_files(Some(&files));
                        pick();
                    }
                }
            >
                <Icon name=IconName::CloudUpload size=22 />
                <p class="text-[length:var(--text-xs)]">
                    "Seret file ke sini · PNG, JPG, SVG, atau GLB · maks. 20 MB per file"
                </p>
            </div>
        </section>
    }
}

/// One asset (`B4U47g`): its kind icon, name, description, size, whether an
/// unfinished Production uses it, and *Hapus*. A delete that needs
/// confirmation shows a warning under the row.
#[component]
fn AssetRow(
    asset: AssetView,
    confirming: RwSignal<Option<(i64, u32)>>,
    asked: RwSignal<i64>,
    delete: ServerAction<DeleteNicheAsset>,
) -> impl IntoView {
    let id = asset.id;
    let icon = if asset.kind == "model" {
        IconName::Box
    } else {
        IconName::Image
    };
    let delete_label = format!("Hapus {}", asset.name);
    let warning = move || {
        confirming.get().filter(|(asked, _)| *asked == id).map(|(_, productions)| {
            view! {
                <Alert
                    tone=AlertTone::Warning
                    title="Aset ini sedang dipakai"
                    description=format!(
                        "{productions} Produksi yang belum selesai memakai aset ini. Jika dihapus, Scene-nya tidak bisa memuatnya lagi. Hapus tetap?",
                    )
                >
                    <Button
                        kind=ButtonKind::Danger
                        size=ButtonSize::Sm
                        icon=IconName::Trash2
                        on:click=move |_| {
                            asked.set(id);
                            delete.dispatch(DeleteNicheAsset { id, confirmed: true });
                        }
                    >
                        "Tetap hapus"
                    </Button>
                    <Button
                        kind=ButtonKind::Ghost
                        size=ButtonSize::Sm
                        on:click=move |_| confirming.set(None)
                    >
                        "Batal"
                    </Button>
                </Alert>
            }
        })
    };
    view! {
        <div class="flex w-full flex-col gap-[8px]" data-asset=asset.name.clone()>
            <div
                data-pencil-id="B4U47g"
                class="flex w-full items-center gap-[14px] p-[12px] rounded-[var(--radius-md)] bg-[var(--bg-raised)] border border-[color:var(--border)]"
            >
                <span
                    data-pencil-id="wbgPk"
                    class="flex size-[44px] shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--surface-3)] text-[color:var(--text-secondary)]"
                >
                    <Icon name=icon size=20 />
                </span>
                <div class="flex min-w-0 flex-1 flex-col gap-[3px]">
                    <div class="flex items-center gap-[8px]">
                        <span class="font-[family-name:var(--font-mono)] text-[length:var(--text-sm)] font-medium text-[color:var(--text-primary)]">
                            {asset.name.clone()}
                        </span>
                        {asset
                            .in_use
                            .then(|| {
                                view! {
                                    <Badge tone=BadgeTone::Warning label="Dipakai Produksi berjalan" />
                                }
                            })}
                    </div>
                    <span class="text-[length:var(--text-xs)] text-[color:var(--text-secondary)]">
                        {asset.description.clone()}
                    </span>
                </div>
                <span class="shrink-0 font-[family-name:var(--font-mono)] text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                    {asset.meta.clone()}
                </span>
                <button
                    type="button"
                    aria-label=delete_label
                    on:click=move |_| {
                        asked.set(id);
                        delete.dispatch(DeleteNicheAsset { id, confirmed: false });
                    }
                    class="flex size-[36px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] border border-[color:var(--border)] bg-[var(--surface-2)] text-[color:var(--text-secondary)] hover:text-[color:var(--text-primary)] focus-visible:shadow-focus-ring"
                >
                    <Icon name=IconName::Trash2 />
                </button>
            </div>
            {warning}
        </div>
    }
}
