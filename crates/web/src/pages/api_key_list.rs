use leptos::prelude::*;

use crate::api_keys::{ApiKeyView, KeyProvider, SavedKey, list_api_keys};
use crate::components::{Alert, AlertTone, ApiKeyRow, ToastHost};

/// The provider key rows shared by S1-03 (setup wizard) and S1-04
/// (Pengaturan): loads every provider's status from Studio, then renders
/// one [`ApiKeyRow`] each and `footer` below them, given the rows' live
/// state. Also hosts the success toast.
#[component]
pub fn ApiKeyList<F, V>(
    /// Open the entry form of providers without a key (setup wizard).
    #[prop(optional)]
    open_when_empty: bool,
    footer: F,
) -> impl IntoView
where
    F: Fn(Vec<(KeyProvider, RwSignal<Option<SavedKey>>)>) -> V + Clone + Send + Sync + 'static,
    V: IntoView + 'static,
{
    let keys = Resource::new(|| (), |()| list_api_keys());
    let toast = RwSignal::new(None::<String>);
    view! {
        <Suspense fallback=|| {
            view! {
                <p class="text-[length:var(--text-sm)] text-[color:var(--text-muted)]">
                    "Memuat API key…"
                </p>
            }
        }>
            {
                let footer = footer.clone();
                move || {
                    let footer = footer.clone();
                    Suspend::new(async move {
                        match keys.await {
                            Ok(views) => rows(views, open_when_empty, toast, footer).into_any(),
                            Err(_) => {
                                view! {
                                    <Alert
                                        tone=AlertTone::Danger
                                        title="API key tidak bisa dimuat"
                                        description="Terjadi kesalahan di server. Muat ulang halaman sebentar lagi."
                                    />
                                }
                                    .into_any()
                            }
                        }
                    })
                }
            }
        </Suspense>
        <ToastHost message=toast />
    }
}

fn rows<F, V>(
    views: Vec<ApiKeyView>,
    open_when_empty: bool,
    toast: RwSignal<Option<String>>,
    footer: F,
) -> impl IntoView
where
    F: Fn(Vec<(KeyProvider, RwSignal<Option<SavedKey>>)>) -> V,
    V: IntoView + 'static,
{
    let states: Vec<_> = views
        .into_iter()
        .map(|view| (view.provider, RwSignal::new(view.saved)))
        .collect();
    let list = states
        .iter()
        .map(|&(provider, saved)| {
            view! { <ApiKeyRow provider saved toast open_when_empty /> }
        })
        .collect_view();
    view! {
        <div class="flex w-full flex-col gap-[10px]">{list}</div>
        {footer(states)}
    }
}
