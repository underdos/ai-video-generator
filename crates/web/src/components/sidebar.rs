use leptos::prelude::*;

use super::icon::{Icon, IconName};
use super::nav_item::NavItem;

/// pen.dev `ZZSDG` · Sidebar: brand, the main navigation, and at the bottom
/// `children` (the Spending Meter `L0Y1dt`, loaded by the app shell).
///
/// Nav counts arrive with the data they count.
#[component]
pub fn Sidebar(#[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <aside
            data-pencil-id="ZZSDG"
            class="flex h-full w-[248px] shrink-0 flex-col gap-[var(--space-5)] px-[var(--space-4)] py-[20px] bg-[var(--bg-raised)] border-r border-[color:var(--border)]"
        >
            <div data-pencil-id="GZp9h" class="flex items-center gap-[10px] px-[var(--space-1)]">
                <div
                    data-pencil-id="NFB74"
                    class="flex size-[30px] items-center justify-center rounded-[9px] bg-gradient-brand-mark shadow-[0_4px_16px_var(--accent-glow)] text-[color:var(--on-accent)]"
                >
                    <Icon name=IconName::Clapperboard />
                </div>
                <div class="flex flex-col">
                    <span class="text-[15px] font-semibold text-[color:var(--text-primary)]">
                        "AI Video Studio"
                    </span>
                    <span class="text-[length:var(--text-2xs)] text-[color:var(--text-muted)]">
                        "Operator"
                    </span>
                </div>
            </div>
            <nav data-pencil-id="gw3Gu" class="flex w-full flex-col gap-[2px]">
                <NavItem href="/" label="Produksi" icon=IconName::Clapperboard />
                <NavItem href="/niche" label="Niche" icon=IconName::Layers />
                <NavItem href="/cadangan-ide" label="Cadangan Ide" icon=IconName::Lightbulb />
                <NavItem href="/pengeluaran" label="Pengeluaran" icon=IconName::Wallet />
                <NavItem href="/pengaturan" label="Pengaturan" icon=IconName::Settings />
            </nav>
            <div data-pencil-id="RfZX2" class="flex-1"></div>
            {children.map(|meter| meter())}
        </aside>
    }
}
