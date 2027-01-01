use firstbeep_core::format;
use firstbeep_core::proto::Direction;
use firstbeep_core::traffic::{Group, Row, rate_text, size_text};
use leptos::prelude::*;

use super::{Filters, subsystem_colour};
use crate::browser;
use crate::components::{Choice, icon, matches};
use crate::state::{Snapshot, use_ctx};

/// Column that the table is sorted by.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Rate,
    Packets,
    Size,
    Overhead,
    Total,
}

impl Sort {
    fn value(self, row: &Row) -> f64 {
        match self {
            Sort::Rate => row.usage.rate(),
            Sort::Packets => row.usage.packet_rate(),
            Sort::Size => row.usage.packet_size(),
            Sort::Overhead => row.usage.overhead_share(),
            Sort::Total => row.total as f64,
        }
    }
}

const GROUPS: [(Group, &str); 3] = [(Group::Subsystem, "Subsystem"), (Group::App, "App"), (Group::Message, "Message")];

/// Who uses the link, as numbers.
#[component]
pub fn TrafficTable(filters: Filters) -> impl IntoView {
    let ctx = use_ctx();
    let group = RwSignal::new(Group::Message);
    let sort = RwSignal::new(Sort::Rate);
    let search = RwSignal::new(String::new());
    let compared = RwSignal::new(None::<usize>);
    let rows = filters.memo(move |view, filters| {
        let mut rows = view.rows(group.get(), filters.keeps());
        let search = search.get();
        rows.retain(|r| r.usage.packets > 0 && matches(&search, &words(r)));
        let sort = sort.get();
        rows.sort_by(|a, b| sort.value(b).total_cmp(&sort.value(a)));
        rows
    });
    let silent = filters.memo(move |view, filters| {
        let rows = view.rows(group.get(), filters.keeps());
        rows.iter().filter(|r| r.usage.packets == 0).count()
    });
    let all = Memo::new(move |_| rows.with(|r| r.iter().map(|r| r.usage.bytes).sum::<u64>()));
    let snapshot = Memo::new(move |_| compared.get().and_then(|i| ctx.traffic.snapshots.with(|s| s.get(i).cloned())));
    let group_choice = move |(to, label): (Group, &'static str)| {
        let is_on = Signal::derive(move || group.get() == to);
        view! { <Choice is_on=is_on on_choose=move || group.set(to)>{label}</Choice> }
    };
    let head = move |to: Sort, label: &'static str, class: &'static str| {
        let order = move || if sort.get() == to { "descending" } else { "none" };
        let arrow = move || (sort.get() == to).then(|| icon("arrow-down"));
        view! {
            <th class=class aria-sort=order>
                <button type="button" class="sort" on:click=move |_| sort.set(to)>{label}{arrow}</button>
            </th>
        }
    };
    let key = |row: &Row| format!("{:?}{:?}{}", row.stream, row.app, row.name);
    let find = move |wanted: String| rows.with(|r| r.iter().find(|row| key(row) == wanted).cloned());
    let line = move |wanted: String| {
        let row = Memo::new(move |_| find(wanted.clone()));
        view! { <Line row=row all=all filters=filters snapshot=snapshot/> }
    };
    view! {
        <section class="card flush">
            <header class="card-head">
                <h2>"Who uses the link"</h2>
                <span class="grow"></span>
                <div class="seg" role="group" aria-label="Group by">
                    {GROUPS.map(group_choice).into_iter().collect_view()}
                </div>
            </header>
            <TableTools rows=rows search=search compared=compared filters=filters group=group/>
            <div class="scroll-x">
                <table class="grid traffic-table">
                    <thead>
                        <tr>
                            <th>"Name"</th>
                            {head(Sort::Rate, "Rate", "r")}
                            <th class="r">"Share"</th>
                            {head(Sort::Overhead, "Overhead", "r")}
                            {head(Sort::Packets, "Packets/s", "r hide-s")}
                            {head(Sort::Size, "Bytes each", "r hide-s")}
                            {head(Sort::Total, "Session", "r hide-m")}
                            <Show when=move || snapshot.with(Option::is_some)><th class="r">"Change"</th></Show>
                        </tr>
                    </thead>
                    <tbody>
                        <For
                            each=move || rows.with(|r| r.iter().map(key).collect::<Vec<_>>())
                            key=|key| key.clone()
                            children=line
                        />
                    </tbody>
                </table>
            </div>
            <Show when=move || silent.get() != 0>
                <p class="empty">
                    {move || format!("{} more were seen in this session, but not in this time.", silent.get())}
                </p>
            </Show>
            <Show when=move || rows.with(Vec::is_empty) && silent.get() == 0>
                <p class="empty">"No message matches. Nothing may have been sent in this direction yet."</p>
            </Show>
        </section>
    }
}

fn words(row: &Row) -> String {
    let app = row.app.map(|app| format!("{} {} 0x{:x}", app.label(), app.name, app.apid)).unwrap_or_default();
    format!("{} {} {app}", row.name, row.detail)
}

#[component]
fn Line(row: Memo<Option<Row>>, all: Memo<u64>, filters: Filters, snapshot: Memo<Option<Snapshot>>) -> impl IntoView {
    let stream = row.get_untracked().and_then(|r| r.stream);
    let select = move |_| {
        if stream.is_some() {
            filters.selected.set(stream);
        }
    };
    let cells = move || {
        let row = row.get()?;
        let usage = row.usage;
        let share = usage.bytes as f64 / all.get().max(1) as f64;
        let colour =
            row.subsystem.map(|subsystem| format!("s{}", subsystem_colour(subsystem))).unwrap_or("rest".into());
        let place = match (row.stream, row.app) {
            (Some(_), Some(app)) => format!("{} · {}", app.label(), row.detail),
            _ => row.detail.clone(),
        };
        // Rows that were not there before count as new traffic.
        let change = snapshot.get().map(|snapshot| {
            let same = |old: &&Row| (old.stream, old.app, &old.name) == (row.stream, row.app, &row.name);
            let before = snapshot.rows.iter().find(same).map_or(0.0, |old| old.usage.rate());
            view! { <td class="r num">{signed_rate(usage.rate() - before)}</td> }
        });
        Some(view! {
            <td>
                <b>{row.name.clone()}</b><small class="mono">{place}</small>
            </td>
            <td class="r num value">{rate_text(usage.rate())}</td>
            <td class="r num share">
                <span class="share-bar">
                    <i class=format!("layer {colour}") style=format!("width:{:.1}%", share * 100.0)></i>
                </span>
                <span class="share-text">{format!("{:.1}%", share * 100.0)}</span>
            </td>
            <td class="r num">
                {format!("{:.0}%", usage.overhead_share() * 100.0)}
                <small>{rate_text(usage.rate() * usage.overhead_share())}</small>
            </td>
            <td class="r num hide-s">{packet_rate(usage.packet_rate())}</td>
            <td class="r num hide-s">{format!("{:.0}", usage.packet_size())}</td>
            <td class="r num muted hide-m">
                {size_text(row.total as f64)}<small>{format!("last {}", format::clock(row.last_t))}</small>
            </td>
            {change}
        })
    };
    view! {
        <tr
            class:go=stream.is_some()
            class:on=move || stream.is_some() && filters.selected.get() == stream
            on:click=select
        >
            {cells}
        </tr>
    }
}

/// Packets per second. Rare messages need more digits.
fn packet_rate(rate: f64) -> String {
    if rate < 0.01 { format!("{rate:.4}") } else { format!("{rate:.2}") }
}

fn signed_rate(change: f64) -> String {
    match change {
        c if c >= 0.5 => format!("+{}", rate_text(c)),
        c if c <= -0.5 => format!("−{}", rate_text(-c)),
        _ => "same".into(),
    }
}

/// Search, snapshots and export.
#[component]
fn TableTools(
    rows: Memo<Vec<Row>>,
    search: RwSignal<String>,
    compared: RwSignal<Option<usize>>,
    filters: Filters,
    group: RwSignal<Group>,
) -> impl IntoView {
    let ctx = use_ctx();
    let snapshots = ctx.traffic.snapshots;
    let save = move |_| {
        let now = filters.shown_end();
        // Everything, so that it fits any filter that is chosen later.
        let rows = ctx.peek(|ground| {
            let view = untrack(|| filters.view(ground));
            [Group::Subsystem, Group::App, Group::Message].into_iter().flat_map(|g| view.rows(g, |_| true)).collect()
        });
        let window = filters.window.get_untracked();
        let name = format!("{}, {}", format::clock(now), window.label());
        ctx.traffic.save(Snapshot { name, t: now, window, rows });
        compared.set(Some(snapshots.with_untracked(|s| s.len().saturating_sub(1))));
    };
    let choice = move |(i, snapshot): (usize, Snapshot)| {
        let is_on = Signal::derive(move || compared.get() == Some(i));
        let toggle = move || compared.update(|c| *c = if *c == Some(i) { None } else { Some(i) });
        view! {
            <Choice is_on=is_on on_choose=toggle title="Compare with this snapshot">
                {snapshot.name}
            </Choice>
        }
    };
    let file = move || browser::text_file(&csv(&rows.get()));
    // Snapshots of another length of time would not be comparable.
    let differs = move || {
        let taken = compared.get().and_then(|i| snapshots.with(|s| s.get(i).map(|s| s.window)));
        taken.is_some_and(|window| window != filters.window.get())
    };
    let name = move || if group.get() == Group::Message { "traffic-messages.csv" } else { "traffic.csv" };
    view! {
        <div class="table-tools">
            <crate::components::SearchField text=search label="Search messages"/>
            <button
                type="button"
                class="btn"
                title="Keeps the present rates, to compare with later ones"
                on:click=save
            >
                {icon("plus")}"Snapshot"
            </button>
            <div class="pills" role="group" aria-label="Snapshots">
                {move || snapshots.get().into_iter().enumerate().map(choice).collect_view()}
            </div>
            <span class="grow"></span>
            <a class="link" download=name href=file>"Export CSV"</a>
        </div>
        <Show when=differs>
            <p class="empty warn-text">"The snapshot covers another length of time, so the change is only a hint."</p>
        </Show>
    }
}

fn csv(rows: &[Row]) -> String {
    let mut text = String::from(
        "name,message,app,direction,bit_per_s,packets_per_s,bytes_per_packet,overhead_percent,bytes_in_session\n",
    );
    for row in rows {
        let direction = match row.direction {
            Some(Direction::Command) => "TC",
            Some(Direction::Telemetry) => "TM",
            None => "",
        };
        text.push_str(&format!(
            "\"{}\",\"{}\",{},{direction},{:.1},{:.3},{:.1},{:.1},{}\n",
            row.name,
            row.detail,
            row.app.map(|app| app.label()).unwrap_or_default(),
            row.usage.rate(),
            row.usage.packet_rate(),
            row.usage.packet_size(),
            row.usage.overhead_share() * 100.0,
            row.total
        ));
    }
    text
}
