//! Interfaces: what FirstBeep listens on, and where commands go. A section for each
//! kind, because there will be more than one.

use firstbeep_core::format;
use firstbeep_link::interface::{Interface, Network, Setup};
use firstbeep_link::record::seconds;
use leptos::prelude::*;

use crate::components::{Help, PageHead, icon};
use crate::link::{self, Mode, View};
use crate::state::use_ctx;

/// A link without anything new for so long is called silent, in seconds.
const SILENT_AFTER: f64 = 5.0;

#[component]
pub fn InterfacesPage() -> impl IntoView {
    let ctx = use_ctx();
    // They come once a second, as the clock does.
    let interfaces = Memo::new(move |_| {
        ctx.now.track();
        ctx.link.track();
        link::interfaces()
    });
    let count = Memo::new(move |_| interfaces.with(Vec::len));
    let none = move || {
        let why = ctx.link.with(|view| match view.mode {
            Mode::Past => "A recording does not say which interfaces it came from.",
            _ if view.has_recorder => "Waiting for the recorder to say what it listens on.",
            _ => "The recorder is not running, so nothing is listened on.",
        });
        (count.get() == 0).then(|| view! { <p class="card empty">{why}</p> })
    };
    view! {
        <div class="page">
            <PageHead title="Interfaces" text="Where telemetry comes in, and where commands go out."/>
            {none}
            <Show when=move || count.get() != 0>
                <section class="interfaces" aria-labelledby="udp">
                    <h2 id="udp">
                        "UDP"
                        <Help id="help-interfaces" title="Interfaces">
                            <p>
                                "FirstBeep listens on one port, on all networks of the computer that it runs on. It takes \
                                telemetry only from the address of the spacecraft."
                            </p>
                            <p>
                                "Addresses and ports are in the mission file, at " <code>"link"</code> ". After a change, \
                                run " <code>"firstbeep down"</code> " and " <code>"firstbeep up"</code> "."
                            </p>
                        </Help>
                    </h2>
                    <For each=move || 0..count.get() key=|at| *at let:at>
                        <InterfaceCard of=Memo::new(move |_| interfaces.with(|all| all.get(at).cloned()))/>
                    </For>
                </section>
            </Show>
        </div>
    }
}

#[component]
fn InterfaceCard(of: Memo<Option<Interface>>) -> impl IntoView {
    let setup = Memo::new(move |_| of.with(|one| one.as_ref().map(|one| (one.setup.clone(), one.wanted.clone()))));
    let networks = Memo::new(move |_| of.with(|one| one.as_ref().map(|one| one.networks.clone()).unwrap_or_default()));
    let ctx = use_ctx();
    // By the clock as well: when nothing arrives, nothing else changes.
    let chip = Memo::new(move |_| {
        let (now, is_stale) = (ctx.now.get(), ctx.link.with(View::is_stale));
        of.with(|one| one.as_ref().map(|one| state_of(one.heard, now, is_stale)))
    });
    let state = move || {
        chip.get()
            .map(|(class, symbol, text)| view! { <span class=format!("chip {class}")>{icon(symbol)}{text}</span> })
    };
    let ways = move || {
        let (Setup::Udp { spacecraft, tm_port, tc_port }, _) = setup.get()?;
        let leading = networks.with(|all| all.iter().find(|one| one.leads_there).map(|one| one.name.clone()));
        let (way, class) = match leading {
            Some(name) => (format!("through {name}"), "muted"),
            None => ("No network of this computer leads there".into(), "alarm-text"),
        };
        let commands_to = format!("{spacecraft}:{tc_port}");
        Some(view! {
            <div class="ways">
                <Way symbol="arrow-down" title="Telemetry in" address=format!("UDP port {tm_port}")>
                    <small class="muted">"only from "<span class="mono">{spacecraft}</span></small>
                </Way>
                <Way symbol="up" title="Commands out" address=commands_to>
                    <small class=class>{way}</small>
                </Way>
            </div>
        })
    };
    let differs = move || {
        let Setup::Udp { spacecraft, tm_port, tc_port } = setup.get()?.1?;
        let text = format!(
            "The mission file says something else by now: {spacecraft}, telemetry port {tm_port}, command port \
             {tc_port}. It counts after “firstbeep down” and “firstbeep up”."
        );
        Some(view! { <p class="banner" role="status">{icon("warn")}{text}</p> })
    };
    view! {
        <article class="card flush interface">
            <header>{icon("plug")}<h3 class="grow">"Spacecraft link"</h3>{state}</header>
            {differs}
            {ways}
            <div class="networks">
                <h4>"Listening on"</h4>
                <ul>{move || networks.get().into_iter().map(network).collect_view()}</ul>
            </div>
            <Counts of=of/>
        </article>
    }
}

/// One direction of a link.
#[component]
fn Way(symbol: &'static str, title: &'static str, address: String, children: Children) -> impl IntoView {
    view! {
        <div class="way">
            {icon(symbol)}
            <div><span class="muted">{title}</span><strong class="mono">{address}</strong>{children()}</div>
        </div>
    }
}

fn network(network: Network) -> impl IntoView {
    let note = network.leads_there.then(|| view! { <small>"to the spacecraft"</small> });
    view! {
        <li class:leading=network.leads_there>
            <b>{network.name}</b><span class="mono">{network.address}</span>{note}
        </li>
    }
}

#[component]
fn Counts(of: Memo<Option<Interface>>) -> impl IntoView {
    let counts = move || {
        let one = of.get()?;
        let last = match one.heard {
            0 => "Nothing yet".into(),
            heard => format!("{} UTC", format::clock(seconds(heard))),
        };
        let warn = |count: u64| if count > 0 { "num warn-text" } else { "num" };
        let rows = [
            ("Datagrams received", one.received.to_string(), "num"),
            ("Last one", last, "num"),
            ("Lost by this computer", one.lost.to_string(), warn(one.lost)),
            ("Ignored, other addresses", one.strangers.to_string(), warn(one.strangers)),
        ];
        Some(rows.map(|(name, value, class)| view! { <div><dt>{name}</dt><dd class=class>{value}</dd></div> }))
    };
    view! { <dl class="stats">{move || counts().map(|rows| rows.into_iter().collect_view())}</dl> }
}

/// Class, icon and text for how a link is doing.
fn state_of(heard: i64, now: f64, is_stale: bool) -> (&'static str, &'static str, &'static str) {
    match heard {
        _ if is_stale => ("alarm", "alarm", "Not known"),
        0 => ("", "clock", "Waiting for telemetry"),
        heard if now - seconds(heard) > SILENT_AFTER => ("warn", "stale", "Silent"),
        _ => ("ok", "ok", "Receiving"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_only_counts_as_receiving_while_something_arrives() {
        let text = |heard: i64, now, is_stale| state_of(heard * 1_000_000_000, now, is_stale).2;
        assert_eq!(text(0, 9.0, false), "Waiting for telemetry");
        assert_eq!([text(100, 104.0, false), text(100, 106.0, false)], ["Receiving", "Silent"]);
        assert_eq!(text(100, 100.0, true), "Not known");
    }
}
