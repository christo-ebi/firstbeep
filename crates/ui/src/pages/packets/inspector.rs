use firstbeep_core::format;
use firstbeep_core::ground::Packet;
use firstbeep_core::proto::checksum::find_damage;
use firstbeep_core::proto::{Field, Integrity, Part};
use firstbeep_core::wire;
use leptos::prelude::*;

use super::damage::DamageReport;
use super::list::packet_param;
use crate::components::{icon, param_at};
use crate::folder::in_folder;

/// Colour of the bytes with a purpose, as named in the stylesheet.
fn part_class(part: Part) -> &'static str {
    match part {
        Part::PrimaryHeader => "g1",
        Part::SecondaryHeader | Part::Identifier | Part::Time => "g2",
        Part::Values | Part::Padding => "g3",
        Part::Checksum => "g4",
    }
}

/// The field a byte belongs to. Where fields overlap, the smallest one.
pub fn field_at(fields: &[Field], byte: usize) -> Option<&Field> {
    fields.iter().filter(|f| f.covers(byte)).min_by_key(|f| f.len)
}

/// The bytes of a packet beside their meaning. Pointing at one marks the other.
#[component]
pub fn Inspector(
    packet: Packet,
    on_around: Callback<Packet>,
    /// Class of the movement with which it comes in.
    comes_from: &'static str,
) -> impl IntoView {
    let fields = wire::fields(&packet.bytes);
    // First byte and length of what is pointed at.
    let marked = RwSignal::new(None::<(usize, usize)>);
    let is_damaged_telemetry = packet.is_damaged() && !packet.is_command();
    let broken: Vec<usize> = match find_damage(&packet.bytes).filter(|_| packet.is_damaged()) {
        Some(bits) => bits.iter().map(|bit| bit / 8).collect(),
        None => vec![],
    };
    let byte = |(i, byte): (usize, &u8)| {
        let own = field_at(&fields, i);
        let place = own.map(|f| (f.start, f.len));
        let class = own.map_or("g3", |f| part_class(f.part));
        let is_marked = move || marked.get().is_some_and(|(start, len)| (start..start + len).contains(&i));
        view! {
            <span
                class=format!("byte {class}")
                class:flipped=broken.contains(&i)
                class:hot=is_marked
                on:pointerenter=move |_| marked.set(place)
            >
                {format!("{byte:02X}")}
            </span>
        }
    };
    let bytes = packet.bytes.iter().enumerate().map(byte).collect_view();
    let time = format!("{} UTC, {} bytes", format::clock_ms(packet.t), packet.bytes.len());
    let chart = packet_param(&packet).map(|param| {
        view! { <a href=in_folder(&param_at(param, packet.t)) class="link">"Show on chart"</a> }
    });
    let note = packet.is_damaged().then(|| damage_note(packet.is_command(), fields.is_empty()));
    let unchecked = (packet.integrity == Integrity::NotChecked && !packet.is_foreign).then(|| {
        view! { <p class="muted unchecked">"Not checked: this packet has no checksum, so damage cannot be seen."</p> }
    });
    let foreign = packet.is_foreign.then(|| {
        view! {
            <p class="muted unchecked">
                "This APID is not in the mission file, so FirstBeep cannot tell what the packet holds."
            </p>
        }
    });
    let name = packet.name.clone();
    let report = is_damaged_telemetry.then(|| view! { <DamageReport packet=packet.clone()/> });
    view! {
        <div class=format!("card inspector {comes_from}") on:pointerleave=move |_| marked.set(None)>
            <header>
                <div>
                    <h2>{name}</h2>
                    <p class="muted num">{time}</p>
                    {chart}
                    <button type="button" class="link" on:click=move |_| on_around.run(packet.clone())>
                        "Show packets around it"
                    </button>
                </div>
            </header>
            {note}
            {unchecked}
            {foreign}
            <div class="hex mono">{bytes}</div>
            {report}
            {field_list(fields, marked)}
        </div>
    }
}

fn damage_note(is_command: bool, is_unreadable: bool) -> impl IntoView {
    let text = if is_unreadable {
        "These bytes are not a packet of the standard in use. The standard can be changed in the settings."
    } else if is_command {
        "This command was sent with a wrong checksum, so the subsystem should ignore it."
    } else {
        "The checksum is wrong, so some of these bytes changed on the way. The values were not used, and the header \
         itself may be wrong too."
    };
    view! { <p class="damage-note">{icon("broken")}{text}</p> }
}

fn field_list(fields: Vec<Field>, marked: RwSignal<Option<(usize, usize)>>) -> impl IntoView {
    let mut group = "";
    let mut rows = vec![];
    for field in fields {
        let heading = (field.group != group).then(|| view! { <h3 class=part_class(field.part)>{field.group}</h3> });
        group = field.group;
        let place = Some((field.start, field.len));
        rows.push(view! {
            {heading}
            <div class="kv" class:hot=move || marked.get() == place on:pointerenter=move |_| marked.set(place)>
                <span>{field.name}</span><b class="num">{field.value}</b>
            </div>
        });
    }
    rows.into_iter().collect_view()
}
