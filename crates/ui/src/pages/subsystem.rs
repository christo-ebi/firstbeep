use firstbeep_core::ground::SentCommand;
use firstbeep_core::mission::messages::{address, services, stage_label};
use firstbeep_core::mission::{App, Param, Scope, Subsystem, packets};
use firstbeep_core::proto::Stage;
use leptos::prelude::*;
use leptos_router::hooks::{use_params_map, use_query_map};

use super::NotFound;
use super::commands::CommandPanel;
use super::packets::PacketPanel;
use super::telemetry::TelemetryTable;
use crate::charts::ChartCard;
use crate::components::{EventPanel, HealthChip, ReportsHelp, ScopePills, scope_of, subsystem_href};
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

#[component]
pub fn SubsystemPage() -> impl IntoView {
    let params = use_params_map();
    let subsystem = Memo::new(move |_| params.with(|p| p.get("key")).and_then(|key| Subsystem::by_key(&key)));
    // Each subsystem gets a page of its own, so nothing is left from the last one.
    move || match subsystem.get() {
        Some(subsystem) => view! { <SubsystemView subsystem=subsystem/> }.into_any(),
        None => view! { <NotFound/> }.into_any(),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Overview,
    Telemetry,
    Commands,
    Events,
    Packets,
}

impl Tab {
    /// Each tab with its name in the address and on screen.
    const ALL: [(Tab, &str, &str); 5] = [
        (Tab::Overview, "", "Overview"),
        (Tab::Telemetry, "telemetry", "Telemetry"),
        (Tab::Commands, "commands", "Commands"),
        (Tab::Events, "events", "Events"),
        (Tab::Packets, "packets", "Packets"),
    ];

    fn from_key(key: &str) -> Tab {
        Tab::ALL.into_iter().find(|(_, k, _)| *k == key).map_or(Tab::Overview, |(tab, _, _)| tab)
    }
}

#[component]
fn SubsystemView(subsystem: Subsystem) -> impl IntoView {
    let ctx = use_ctx();
    let query = use_query_map();
    let tab = Memo::new(move |_| Tab::from_key(&query.with(|q| q.get("tab")).unwrap_or_default()));
    let shown = Memo::new(move |_| {
        let wanted = query.with(|q| q.get("p"));
        subsystem.params().find(|p| Some(p.id) == wanted.as_deref()).unwrap_or(subsystem.hero)
    });
    let health = ctx.memo(Topic::Values, move |ground| ground.subsystem_health(subsystem));
    let addresses: Vec<String> = subsystem.apps().map(address).collect();
    let tab_link = move |(to, key, label): (Tab, &'static str, &'static str)| {
        let address =
            if key.is_empty() { subsystem_href(subsystem) } else { format!("{}?tab={key}", subsystem_href(subsystem)) };
        view! {
            <a href=in_folder(&address) data-noscroll="true" class=move || if tab.get() == to { "on" } else { "" }>{label}</a>
        }
    };
    let content = move || match tab.get() {
        Tab::Overview => view! { <Overview subsystem=subsystem shown=shown/> }.into_any(),
        Tab::Telemetry => view! { <div class="enter"><AllParameters subsystem=subsystem/></div> }.into_any(),
        Tab::Commands => view! { <div class="enter"><CommandPanel subsystem=Some(subsystem)/></div> }.into_any(),
        Tab::Events => view! { <div class="enter"><EventPanel subsystem=Some(subsystem)/></div> }.into_any(),
        Tab::Packets => view! { <div class="enter"><PacketPanel subsystem=Some(subsystem)/></div> }.into_any(),
    };
    view! {
        <div class="page">
            <header class="subsystem-head">
                <span class="badge mono">{subsystem.key}</span>
                <div class="grow">
                    <h1>{subsystem.name}</h1>
                    <p class="mono">{format!("{} · {}", addresses.join(", "), subsystem.origin.label())}</p>
                </div>
                <HealthChip health=health/>
            </header>
            <nav class="tabs" aria-label="Subsystem sections">{Tab::ALL.map(tab_link).into_iter().collect_view()}</nav>
            {content}
        </div>
    }
}

/// The subsystem's parameters, with a filter by app.
#[component]
fn AllParameters(
    subsystem: Subsystem,
    #[prop(into, default = Signal::from(None))] selected: Signal<Option<Param>>,
) -> impl IntoView {
    let chosen = RwSignal::new(Scope::default());
    let scope = scope_of(Signal::from(Some(subsystem)), chosen);
    view! {
        <div class="filters"><ScopePills chosen=chosen subsystem=Some(subsystem)/></div>
        <TelemetryTable scope=scope search=String::new() selected=selected/>
    }
}

#[component]
fn Overview(subsystem: Subsystem, shown: Memo<Param>) -> impl IntoView {
    let extras = RwSignal::new(vec![]);
    let lead = Signal::derive(move || Some(shown.get()));
    let facts = [
        ("Connection", subsystem.link),
        ("Hardware", subsystem.model),
        ("Firmware", subsystem.firmware),
        ("Owner", subsystem.owner),
    ];
    let facts = facts.into_iter().filter(|(_, value)| !value.is_empty());
    let fact = |(name, value)| view! { <div class="kv"><span>{name}</span><b>{value}</b></div> };
    view! {
        <div class="cols enter">
            <div class="main-col">
                <ChartCard lead=lead extras=extras/>
                <h2>"All parameters"</h2>
                <AllParameters subsystem=subsystem selected=lead/>
            </div>
            <aside class="side-col">
                <section class="card facts">
                    {facts.map(fact).collect_view()}
                    <p>{subsystem.about}</p>
                </section>
                <section class="card apps">
                    <h2>{if subsystem.has_several_apps() { "Apps" } else { "App" }}</h2>
                    {subsystem.apps().map(|app| view! { <AppRow app=app/> }).collect_view()}
                </section>
                <VerificationCard subsystem=subsystem/>
            </aside>
        </div>
    }
}

/// An app with its address, services and link quality.
#[component]
fn AppRow(app: App) -> impl IntoView {
    const MINUTE: usize = 60;
    const HOUR: usize = 3600;
    let ctx = use_ctx();
    let minute = ctx.memo(Topic::Values, move |ground| ground.history.recent_packets(app, MINUTE).received);
    let hour = ctx.memo(Topic::Values, move |ground| ground.history.recent_packets(app, HOUR));
    let quality = move || {
        let hour = hour.get();
        format!("{} packets a minute. Last hour: {} damaged, {} missing", minute.get(), hour.damaged, hour.lost)
    };
    let service = |(number, name): (String, &'static str)| view! { <span class="mono" title=name>{number}</span> };
    view! {
        <div class="app-row">
            <div class="row"><b>{app.name}</b><span class="mono">{address(app)}</span></div>
            <p class="services">{services(app).into_iter().map(service).collect_view()}</p>
            <p class="num muted">{quality}</p>
        </div>
    }
}

/// One column per recent command, one row per stage.
#[component]
fn VerificationCard(subsystem: Subsystem) -> impl IntoView {
    const SHOWN: usize = 6;
    let recent = use_ctx().memo(Topic::Activity, move |ground| {
        let ours = ground.commands.iter().rev().filter(|c| c.left_the_ground() && c.app.subsystem == subsystem);
        let mut recent: Vec<_> = ours.take(SHOWN).cloned().collect();
        recent.reverse();
        recent
    });
    let column = |sent: SentCommand| {
        let cell = |stage: Stage| {
            let class = match sent.stages.get(stage) {
                Some(report) if report.ok => "dot ok",
                Some(_) => "dot alarm",
                None if !sent.ack.asks(stage) => "dot off",
                None => "dot",
            };
            view! { <span><i class=class></i></span> }
        };
        let cells = packets().capabilities().stages.iter().rev().copied().map(cell).collect_view();
        view! {
            <div class="col" title=format!("{}: {}", sent.text, sent.summary())>
                {cells}<em class="num">{sent.count}</em>
            </div>
        }
    };
    let can = packets().capabilities();
    let label = |stage: &Stage| view! { <span>{stage_label(*stage)}</span> };
    let labels = move || can.stages.iter().rev().map(label).collect_view();
    view! {
        <section class="card">
            <h2>
                "Command verification "
                {(!can.choose_reports).then(|| view! { <ReportsHelp id="help-verification"/> })}
            </h2>
            <Show
                when=move || recent.with(|r| !r.is_empty())
                fallback=|| {
                    view! { <p class="muted">"No commands sent to this subsystem yet. Use the command box below."</p> }
                }
            >
                <div class="verify">
                    <div class="col labels">{labels()}<em></em></div>
                    {move || recent.get().into_iter().map(column).collect_view()}
                </div>
                <p class="legend">
                    <span><i class="dot ok"></i>"Passed"</span>
                    <span><i class="dot alarm"></i>"Failed"</span>
                    <span><i class="dot"></i>"No report"</span>
                    {can.choose_reports.then(|| view! { <span><i class="dot off"></i>"Not asked for"</span> })}
                </p>
            </Show>
        </section>
    }
}
