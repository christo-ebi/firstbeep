use firstbeep_core::format;
use firstbeep_core::ground::{Event, EventKind, Ground, PacketTotals};
use firstbeep_core::mission::{Param, Subsystem};
use leptos::prelude::*;

use super::is_marked;
use super::pointer::Pointer;
use super::scale::TimeScale;
use super::smooth::{Pt, point};
use super::view::ChartView;
use crate::components::{event_symbol, icon, severity_class};
use crate::state::{ChartLine, Marks, Topic, use_ctx};

const MAX_EVENTS: usize = 4;

/// The values at the time that is being read, and what happened around it.
#[component]
pub fn Tooltip(
    lines: Signal<Vec<ChartLine>>,
    view: ChartView,
    time: RwSignal<TimeScale>,
    pointer: Pointer,
) -> impl IntoView {
    let ctx = use_ctx();
    move || {
        let t = view.hover.get().filter(|_| !pointer.is_dragging())?;
        let time = time.get();
        let is_outside = t < time.t0 - time.bucket || t > time.t1 + time.bucket;
        if is_outside || time.plot_width <= 0.0 {
            return None;
        }
        let marks = ctx.settings.marks.get();
        let lines = lines.get();
        let (values, happened) = ctx.read(Topic::Values, |ground| {
            (value_rows(ground, &lines, t, time.bucket), happenings(ground, &lines, &time, t, marks))
        });
        let x = time.x(t);
        // On the side where there is more room.
        let style = if x > time.width * 0.6 {
            format!("right:{:.1}px", time.width - x + 14.0)
        } else {
            format!("left:{:.1}px", x + 14.0)
        };
        let clock = format::clock(t);
        let head = if time.bucket > 1.0 {
            format!("{clock} UTC, {} average", format::span(time.bucket))
        } else {
            format!("{clock} UTC")
        };
        let flaw = pointer.flaw.get().map(|mark| {
            let class = if mark.is_damage { "sw bad" } else { "sw alarm" };
            view! { <p class="plain flaw-tip"><i class=class></i><span>{mark.text()}</span></p> }
        });
        Some(view! { <div class="tip" style=style><header>{head}</header>{flaw}<dl>{values}</dl>{happened}</div> })
    }
}

/// Average, low and high of the raw samples in the bucket around `t`.
fn bucket_around(ground: &Ground, param: Param, t: f64, size: f64) -> Option<Pt> {
    let from = (t - (size - 1.0) / 2.0).round();
    let values = ground.history.between(param, from, from + size - 1.0);
    let values: Vec<f64> = values.iter().filter(|v| !v.is_nan()).copied().collect();
    if values.is_empty() {
        // Between two reports that come less often, the last one still holds.
        let value = ground.history.known_at(param, from + size - 1.0)?;
        return Some(Pt { t, mean: value, lo: value, hi: value });
    }
    let (lo, hi) = ground.history.range(param, from, from + size - 1.0)?;
    point(t, &values).map(|point| Pt { lo, hi, ..point })
}

fn value_rows(ground: &Ground, lines: &[ChartLine], t: f64, bucket: f64) -> AnyView {
    if let [line] = lines {
        let rows = single_rows(ground, line.param, t, bucket);
        let row = |(name, value): (&'static str, String)| view! { <div><dt>{name}</dt><dd>{value}</dd></div> };
        return rows.into_iter().map(row).collect_view().into_any();
    }
    let row = |line: &ChartLine| {
        let param = line.param;
        let found = bucket_around(ground, param, t, bucket);
        let shown = |b: Pt| param.text(if param.is_number() { b.mean } else { b.hi });
        view! {
            <div>
                <dt><i class=format!("key s{}", line.colour)></i>{param.name}</dt>
                <dd>{found.map_or("No data".into(), shown)}</dd>
            </div>
        }
    };
    lines.iter().map(row).collect_view().into_any()
}

/// Details of a chart with one line.
fn single_rows(ground: &Ground, param: Param, t: f64, bucket: f64) -> Vec<(&'static str, String)> {
    let mut rows = match bucket_around(ground, param, t, bucket) {
        None => vec![(param.name, "No data".into())],
        Some(b) if bucket > 1.0 && param.is_number() => vec![
            ("Average", param.text(b.mean)),
            ("High", param.text(b.hi)),
            ("Low", param.text(b.lo)),
            ("State", param.health_of(b.lo).max(param.health_of(b.hi)).label().into()),
        ],
        Some(b) => vec![("Value", param.text(b.hi)), ("State", param.health_of(b.hi).label().into())],
    };
    let from = (t - (bucket - 1.0) / 2.0).round();
    let PacketTotals { received, damaged, lost } = ground.history.packets(param.app, from, bucket as usize);
    rows.push(("Packets", received.to_string()));
    rows.extend((damaged > 0).then(|| ("Damaged", damaged.to_string())));
    rows.extend((lost > 0).then(|| ("Missing", lost.to_string())));
    rows
}

/// Events, commands and notes near the time being read.
fn happenings(ground: &Ground, lines: &[ChartLine], time: &TimeScale, t: f64, marks: Marks) -> impl IntoView + use<> {
    let subsystems: Vec<Subsystem> = lines.iter().map(|line| line.param.app.subsystem).collect();
    let near = (time.seconds_per_pixel() * 9.0).max(0.5);
    let is_near = |other: f64| (other - t).abs() <= near.max(time.bucket);

    let events: Vec<&Event> =
        ground.events.iter().filter(|e| is_near(e.t) && is_marked(e, marks, &subsystems)).collect();
    let more = events.len().saturating_sub(MAX_EVENTS);
    let names_subsystem = marks.shows(Marks::EVERY_SUBSYSTEM);
    let rows = events.iter().rev().take(MAX_EVENTS).map(|e| event_line(e, names_subsystem)).collect_view();
    let more = (more > 0).then(|| view! { <p class="plain">{format!("and {more} more events")}</p> });

    let shows_commands = marks.shows(Marks::COMMANDS);
    let commands = ground.commands.iter().filter(|c| shows_commands && (c.t - t).abs() <= near);
    let commands = commands.map(|c| view! { <p>{format!("TC {} {}", c.count, c.text)}</p> }).collect_view();

    let here = |subsystem: Option<Subsystem>| subsystem.is_none_or(|u| subsystems.contains(&u));
    let notes = ground.notes.iter().filter(|n| here(n.subsystem) && is_near(n.t));
    let notes = notes.map(|n| view! { <p class="plain">{format!("Note: {}", n.text)}</p> }).collect_view();
    view! { {rows}{more}{commands}{notes} }
}

fn event_line(event: &Event, names_subsystem: bool) -> impl IntoView + use<> {
    let symbol = event_symbol(EventKind::of(event));
    let named = event.app.filter(|_| names_subsystem);
    let subsystem = named.map_or(String::new(), |app| format!("{}: ", app.subsystem.key));
    view! {
        <p class="plain event-tip">
            <span class=format!("{}-text", severity_class(event.severity))>{icon(symbol)}</span>
            <span>{format!("{} {subsystem}{}", format::clock(event.t), event.text)}</span>
        </p>
    }
}
