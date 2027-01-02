//! What can be worked out about a packet that arrived broken.

use firstbeep_core::ground::Packet;
use firstbeep_core::mission::{App, Param, packets};
use firstbeep_core::proto::PrimaryHeader;
use firstbeep_core::proto::checksum::find_damage;
use firstbeep_core::wire::{self, ReportValue, report_values};
use firstbeep_core::{format, mission::messages::app_of};
use leptos::prelude::*;

use super::inspector::field_at;
use crate::components::icon;
use crate::state::use_ctx;

/// Damage within this many seconds counts as happening together.
const TOGETHER: f64 = 5.0;

#[component]
pub fn DamageReport(packet: Packet) -> impl IntoView {
    let bits = find_damage(&packet.bytes).unwrap_or_default();
    let mut broken: Vec<usize> = bits.iter().map(|bit| bit / 8).collect();
    broken.dedup();
    view! {
        <section class="findings">
            <h4>"Where it broke"</h4>
            {place(&packet, &bits, &broken)}
            <h4>"Header"</h4>
            {header_checks(&packet)}
            <Values packet=packet.clone() broken=broken/>
            <h4>"Around the same time"</h4>
            <Company packet=packet/>
        </section>
    }
}

/// The bytes that probably changed, with their likely original.
fn place(packet: &Packet, bits: &[usize], broken: &[usize]) -> AnyView {
    if bits.is_empty() {
        return view! {
            <p>
                "No change to one or two neighbouring bits makes the checksum correct. Either more of the packet is \
                broken, or the sender calculated the checksum wrongly."
            </p>
        }
        .into_any();
    }
    let fields = wire::fields(&packet.bytes);
    let row = |at: &usize| {
        let byte = packet.bytes.get(*at).copied().unwrap_or_default();
        let flipped = bits.iter().filter(|bit| *bit / 8 == *at).fold(0u8, |mask, bit| mask | 0x80 >> (bit % 8));
        let name = field_at(&fields, *at).map_or("the packet", |f| f.name);
        view! {
            <li>
                <b>{format!("Byte {at}")}</b>
                {format!(", {name}: arrived as ")}
                <code>{format!("{byte:02X}")}</code>
                ", probably sent as "
                <code>{format!("{:02X}", byte ^ flipped)}</code>
            </li>
        }
    };
    let what = if bits.len() == 1 { "this one bit".to_string() } else { format!("these {} bits", bits.len()) };
    let certainty = format!(
        "Flipping {what} makes the checksum correct. This is the smallest change that does, so it is likely but not \
         certain."
    );
    view! { <ul>{broken.iter().map(row).collect_view()}</ul><p class="muted">{certainty}</p> }.into_any()
}

fn header_checks(packet: &Packet) -> impl IntoView + use<> {
    let header = PrimaryHeader::read(&packet.bytes);
    let has_length = header.is_some_and(|h| h.length == packet.bytes.len());
    let apid = header.map_or(0, |h| h.apid);
    let is_known = packet.key.as_ref().and_then(app_of).is_some();
    let length = if has_length { "matches" } else { "does not match" };
    let known = if is_known { "is known" } else { "is not known" };
    let check = |ok: bool, text: String| {
        let (class, symbol) = if ok { ("ok-text", "ok") } else { ("alarm-text", "alarm") };
        view! { <li class=class>{icon(symbol)}<span>{text}</span></li> }
    };
    view! {
        <ul class="checks">
            {check(has_length, format!("Length field {length} the bytes received"))}
            {check(is_known, format!("APID 0x{apid:03X} {known}"))}
        </ul>
    }
}

fn values_of(packet: &Packet) -> Vec<ReportValue> {
    packets().read(&packet.bytes).map(|reading| report_values(&packet.bytes, &reading)).unwrap_or_default()
}

/// A value as text, also when broken bytes make it absurd.
fn reading(param: Param, value: f64) -> String {
    if value.is_nan() {
        "Not a number".into()
    } else if !param.is_number() {
        let state = (value.round() >= 0.0).then_some(value.round() as usize).and_then(|at| param.states.get(at));
        state.map_or(format!("{value:.3e}, no such state"), |s| s.to_string())
    } else if value.abs() >= 1e7 || (value != 0.0 && value.abs() < 1e-7) {
        format!("{value:.2e} {}", param.eng)
    } else {
        param.text(value)
    }
}

/// The values it carried, beside those of the last good packet.
#[component]
fn Values(packet: Packet, broken: Vec<usize>) -> impl IntoView {
    let good = use_ctx().peek(|ground| ground.packets.good_report_before(&packet).cloned());
    let before = good.as_ref().map(values_of).unwrap_or_default();
    let values = values_of(&packet);
    let row = |now: &ReportValue| {
        let param = now.param;
        let was = before.iter().find(|v| v.param == param).map(|v| v.value);
        let is_suspect = if broken.is_empty() {
            // Without a located bit, point at values that moved too far.
            let usual = 8.0 * (param.swing + param.noise) + 1e-6;
            was.is_some_and(|was| now.value.is_nan() || (now.value - was).abs() > usual)
        } else {
            broken.iter().any(|byte| now.covers(*byte))
        };
        let mark = is_suspect.then(|| view! { <small class="alarm-text">"Suspect"</small> });
        view! {
            <tr class:odd=is_suspect>
                <td>{param.name}{mark}</td>
                <td class="r num">{reading(param, now.value)}</td>
                <td class="r num muted">{was.map_or("—".into(), |was| reading(param, was))}</td>
            </tr>
        }
    };
    let last = good.map_or("Last good".to_string(), |g| format!("Last good, {}", format::clock(g.t)));
    (!values.is_empty()).then(|| {
        view! {
            <h4>"Values it carried"</h4>
            <table class="grid">
                <thead>
                    <tr><th>"Parameter"</th><th class="r">"This packet"</th><th class="r">{last}</th></tr>
                </thead>
                <tbody>{values.iter().map(row).collect_view()}</tbody>
            </table>
        }
    })
}

/// Whether other packets broke at the same time, which hints at the reason.
#[component]
fn Company(packet: Packet) -> impl IntoView {
    let others = use_ctx().peek(|ground| ground.packets.damaged_around(&packet, TOGETHER));
    let count = others.len();
    if count == 0 {
        let text = format!(
            "No other telemetry packet was damaged within {TOGETHER} s, on any subsystem. That points to a one-off error."
        );
        return view! { <p>{text}</p> };
    }
    let mut names: Vec<String> = others.iter().map(|app| app.map_or("an unknown app".into(), App::label)).collect();
    names.sort_unstable();
    names.dedup();
    let subsystem = packet.app.map(|app| app.subsystem);
    let hint = if others.iter().all(|app| app.map(|app| app.subsystem) == subsystem) {
        "All from this subsystem, so check its link first."
    } else {
        "More than one subsystem is affected, so check what they share."
    };
    let were = if count == 1 { "other packet was" } else { "other packets were" };
    view! { <p>{format!("{count} {were} damaged within {TOGETHER} s, from {}. {hint}", names.join(", "))}</p> }
}
