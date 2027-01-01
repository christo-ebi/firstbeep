use firstbeep_core::format;
use firstbeep_core::mission::messages::report_length;
use firstbeep_core::mission::{Report, standard};
use firstbeep_core::proto::{Direction, Part, Standard};
use firstbeep_core::traffic::{Stream, UplinkFrame};
use leptos::prelude::*;

use super::Filters;
use crate::folder::in_folder;
use crate::state::{Topic, use_ctx};

#[derive(Clone, PartialEq)]
struct Shown {
    name: String,
    label: String,
    direction: Direction,
    size: f64,
    parts: Vec<(Part, f64)>,
    report: Option<Report>,
    last_packet: Option<u32>,
    /// Average seconds between two packets.
    interval: Option<f64>,
}

/// Class of a purpose. Values stand out, everything else is overhead.
fn part_class(part: Part) -> &'static str {
    match part {
        Part::Values => "part-values",
        Part::PrimaryHeader => "part-1",
        Part::SecondaryHeader => "part-2",
        Part::Identifier => "part-3",
        Part::Time => "part-4",
        Part::Checksum => "part-5",
        Part::Padding => "part-6",
    }
}

/// Where the bytes of the selected message go. Without a selection, those of
/// the busiest one.
#[component]
pub fn MessageDetails(filters: Filters) -> impl IntoView {
    let ctx = use_ctx();
    let busiest = filters.memo(|view, filters| {
        let rows = view.rows(firstbeep_core::traffic::Group::Message, filters.keeps());
        rows.first().and_then(|row| row.stream)
    });
    let shown = ctx.memo(Topic::Values, move |ground| {
        let stream = filters.selected.get().or(busiest.get())?;
        let message = ground.traffic.get(stream)?;
        let newest = |key| ground.packets.iter().rev().find(|p| p.key == Some(key) && !p.is_damaged()).map(|p| p.id);
        let between = message.last_t - message.first_t;
        Some(Shown {
            name: message.name.clone(),
            label: stream.label(),
            direction: stream.direction(),
            size: message.packet_size(),
            parts: Part::ALL.into_iter().map(|p| (p, message.part(p))).filter(|(_, b)| *b > 0.0).collect(),
            report: message.report(),
            last_packet: if let Stream::Message(key) = stream { newest(key) } else { None },
            interval: (message.packets > 1).then(|| between / (message.packets - 1) as f64),
        })
    });
    move || {
        shown.get().map(|shown| {
            let interval = shown.interval.map(|s| {
                let text = if s < 90.0 { format!("{s:.1} s") } else { format::span(s) };
                format!(", every {text} on average")
            });
            let text = format!("{:.0} bytes per packet{}", shown.size, interval.unwrap_or_default());
            let link = shown.last_packet.map(|id| {
                view! { <a href=in_folder(&format!("/packets?id={id}")) class="link">"Show the latest packet"</a> }
            });
            let uplink = (shown.direction == Direction::Command).then(|| uplink_note(shown.size));
            view! {
                <section class="card traffic-details">
                    <h2>"Where its bytes go"</h2>
                    <p><b>{shown.name.clone()}</b><small class="mono">{shown.label.clone()}</small></p>
                    <p class="muted num">{text}</p>
                    {parts_view(&shown)}
                    {shown.report.map(|report| view! { <InOtherStandards report=report/> })}
                    {uplink}
                    {link}
                </section>
            }
        })
    }
}

fn parts_view(shown: &Shown) -> impl IntoView + use<> {
    let segment = |(part, bytes): &(Part, f64)| {
        let title = format!("{}: {bytes:.1} bytes", part.label());
        view! { <i class=part_class(*part) style=format!("flex-grow:{bytes:.2}") title=title></i> }
    };
    let row = |(part, bytes): &(Part, f64)| {
        let share = bytes / shown.size.max(1.0) * 100.0;
        let class = format!("sw {}", part_class(*part));
        view! {
            <div class="kv">
                <span><i class=class></i>{part.label()}</span>
                <b class="num">{format!("{bytes:.0} B, {share:.0}%")}</b>
            </div>
        }
    };
    let values = shown.parts.iter().find(|(p, _)| *p == Part::Values).map_or(0.0, |(_, b)| *b);
    let overhead = shown.size - values;
    let label = format!("{values:.0} bytes of values and {overhead:.0} bytes of overhead");
    let summary =
        format!("Overhead {:.0} B of {:.0} B, {:.0}%", overhead, shown.size, overhead / shown.size.max(1.0) * 100.0);
    view! {
        <div class="parts-bar" role="img" aria-label=label>{shown.parts.iter().map(segment).collect_view()}</div>
        <p class="num"><b>{summary}</b></p>
        <div>{shown.parts.iter().map(row).collect_view()}</div>
    }
}

/// The same content packed in each standard.
#[component]
fn InOtherStandards(report: Report) -> impl IntoView {
    let row = |of: Standard| {
        let sizes = report_length(of, report)?;
        let is_used = if of == standard() { " (in use)" } else { "" };
        Some(view! {
            <div class="kv">
                <span>{of.label()}{is_used}</span>
                <b class="num">{format!("{} B, {} overhead", sizes.total(), sizes.overhead())}</b>
            </div>
        })
    };
    view! {
        <h3>"The same report in other standards"</h3>
        <div>{Standard::ALL.into_iter().filter_map(row).collect_view()}</div>
    }
}

/// A command grows a lot in its frame.
fn uplink_note(size: f64) -> impl IntoView {
    UplinkFrame::of(size.round() as u32).map(|f| {
        let text = format!(
            "On a CCSDS uplink this packet of {} bytes becomes a frame of {} and is sent as {} bytes (CLTU with BCH \
             coding).",
            f.packet, f.frame, f.on_channel
        );
        view! { <p class="muted">{text}</p> }
    })
}
