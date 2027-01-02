//! What the table of values shows beyond the usual. Off until someone asks for it,
//! and then kept in this browser.

use firstbeep_core::format;
use leptos::html::Div;
use leptos::prelude::*;

use crate::components::{Choice, Help, TickRow, icon, place_popover};
use crate::state::storage;

const KEY: &str = "telemetry-table";
/// Minutes of the small curves. The first is the usual.
pub const TIMES: [u16; 4] = [2, 15, 60, 240];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// As in the mission file.
    Usual,
    /// What is nearest to a limit, or beyond it, comes first.
    Room,
    /// What has changed most comes first.
    Change,
}

const ORDERS: [(Order, &str, &str); 3] =
    [(Order::Usual, "usual", "As listed"), (Order::Room, "room", "Room left"), (Order::Change, "change", "Change")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Options {
    pub minutes: u16,
    pub order: Order,
    /// A column with the change over the time of the curves.
    pub has_change: bool,
    /// On the limit bar, how far the value went in that time.
    pub has_reach: bool,
    /// A chart beside the row under the mouse.
    pub has_peek: bool,
}

impl Options {
    pub const USUAL: Options =
        Options { minutes: 2, order: Order::Usual, has_change: false, has_reach: false, has_peek: false };

    /// Whether only what there always was is shown, which needs no extra work.
    pub fn has_usual_curves(self) -> bool {
        self.minutes == Options::USUAL.minutes
    }

    fn to_text(self) -> String {
        let order = ORDERS.iter().find(|(order, ..)| *order == self.order).map_or("usual", |(_, key, _)| key);
        let flags = [self.has_change, self.has_reach, self.has_peek].map(|flag| if flag { '1' } else { '0' });
        format!("{} {order} {}", self.minutes, String::from_iter(flags))
    }

    fn from_text(text: &str) -> Option<Options> {
        let mut words = text.split(' ');
        let minutes = words.next()?.parse().ok().filter(|minutes| TIMES.contains(minutes))?;
        let key = words.next()?;
        let order = ORDERS.iter().find(|(_, own, _)| *own == key).map(|(order, ..)| *order)?;
        let mut flags = words.next()?.chars().map(|flag| flag == '1');
        Some(Options { minutes, order, has_change: flags.next()?, has_reach: flags.next()?, has_peek: flags.next()? })
    }

    pub fn saved() -> Options {
        storage::load(KEY).and_then(|text| Options::from_text(&text)).unwrap_or(Options::USUAL)
    }
}

/// The button and its menu.
#[component]
pub fn OptionsMenu(options: RwSignal<Options>) -> impl IntoView {
    let popover = NodeRef::<Div>::new();
    Effect::new(move |_| storage::save(KEY, &options.get().to_text()));
    let is_changed = Memo::new(move |_| options.get() != Options::USUAL);
    let time = move |minutes: u16| {
        let is_on = Signal::derive(move || options.get().minutes == minutes);
        view! {
            <Choice is_on=is_on on_choose=move || options.update(|own| own.minutes = minutes)>
                {format::span(f64::from(minutes) * 60.0)}
            </Choice>
        }
    };
    let order = move |(order, _, name): (Order, &'static str, &'static str)| {
        let is_on = Signal::derive(move || options.get().order == order);
        view! { <Choice is_on=is_on on_choose=move || options.update(|own| own.order = order)>{name}</Choice> }
    };
    let flag = move |name: &'static str, about: &'static str, of: fn(&mut Options) -> &mut bool| {
        let is_on = Signal::derive(move || *of(&mut options.get()));
        let toggle = move || {
            options.update(|own| {
                let flag = of(own);
                *flag = !*flag;
            });
        };
        view! {
            <TickRow is_on=is_on on_toggle=toggle>
                <span class="grow"><b>{name}</b><small>{about}</small></span>
            </TickRow>
        }
    };
    view! {
        <button
            type="button"
            class="btn more-btn"
            class:used=is_changed
            popovertarget="table-menu"
            on:click=move |e| place_popover(&e, &popover)
        >
            "Options"{icon("down")}
        </button>
        <div node_ref=popover id="table-menu" popover="auto" class="pop marks-pop more-pop table-pop">
            <div role="group" aria-label="Time of the curves">
                <small class="group-name">"Time of the curves"</small>
                <div class="seg">{TIMES.map(time).collect_view()}</div>
            </div>
            <div role="group" aria-label="Order">
                <small class="group-name">
                    "Order "
                    <Help id="help-order" title="Order of the rows">
                        <p>
                            "“Room left” puts first what is nearest to a limit, or beyond it. “Change” puts first what \
                            has changed most, compared with its limits. The order is renewed every 5 seconds, so that \
                            rows do not jump."
                        </p>
                    </Help>
                </small>
                <div class="seg">{ORDERS.map(order).collect_view()}</div>
            </div>
            <hr/>
            <div>
                {flag("Change", "How much each value has changed in that time", |own| &mut own.has_change)}
                {flag("Range on the limits", "A thin line shows how far the value went", |own| &mut own.has_reach)}
                {flag("Chart when pointing", "Point at a row to see its chart", |own| &mut own.has_peek)}
            </div>
            <Show when=move || is_changed.get()>
                <button type="button" class="link" on:click=move |_| options.set(Options::USUAL)>"As it was"</button>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_kept_and_nonsense_is_not() {
        let some = Options { minutes: 60, order: Order::Room, has_reach: true, ..Options::USUAL };
        assert_eq!(Options::from_text(&some.to_text()), Some(some));
        assert_eq!(Options::from_text(&Options::USUAL.to_text()), Some(Options::USUAL));
        for odd in ["", "3 usual 000", "2 odd 000", "2 usual 1"] {
            assert_eq!(Options::from_text(odd), None, "{odd}");
        }
    }
}
