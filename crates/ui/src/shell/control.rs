//! Shows who has control, and hands it over.

use firstbeep_link::control::{Person, Wish};
use leptos::html::Div;
use leptos::prelude::*;

use crate::components::{icon, place_popover};
use crate::link::{Mode, View, call_me, my_name, wish};
use crate::state::use_ctx;

/// What the button in the top bar says. The last part is left out where there
/// is little room.
fn describe(view: &View) -> Option<(&'static str, &'static str, String, String)> {
    let holder = view.holder();
    Some(match holder {
        _ if view.mode != Mode::Live => return None,
        Some(holder) if holder.id == view.me => ("chip run", "key", "You".into(), " have control".into()),
        Some(holder) if view.asks_for_control() => {
            ("chip warn", "clock", "Asked".into(), format!(" {} for control", holder.name))
        }
        Some(holder) => ("chip", "lock", holder.name.clone(), " has control".into()),
        None if view.me == 0 => return None,
        None => ("chip", "key", "Free".into(), ": whoever commands first gets control".into()),
    })
}

#[component]
pub fn ControlMenu() -> impl IntoView {
    let link = use_ctx().link;
    let popover = NodeRef::<Div>::new();
    let chip = Memo::new(move |_| link.with(describe));
    let button = move || {
        let (class, symbol, name, rest) = chip.get()?;
        let title = format!("{name}{rest}");
        Some(view! {
            <button
                type="button"
                class=format!("{class} control-chip")
                title=title
                popovertarget="control-menu"
                on:click=move |e| place_popover(&e, &popover)
            >
                {icon(symbol)}<span class="who">{name}</span><span class="desk">{rest}</span>{icon("down")}
            </button>
        })
    };
    view! {
        {button}
        <div node_ref=popover id="control-menu" popover="auto" class="pop menu control-pop">
            <ControlDetails popover=popover/>
        </div>
    }
}

#[component]
fn ControlDetails(popover: NodeRef<Div>) -> impl IntoView {
    let link = use_ctx().link;
    let act = move |what: Wish| {
        if let Some(popover) = popover.get_untracked() {
            let _ = popover.hide_popover();
        }
        wish(what);
    };
    let row = move |symbol: &'static str, name: String, about: &'static str, what: Wish| {
        view! {
            <button type="button" class="menu-row" on:click=move |_| act(what.clone())>
                {icon(symbol)}<span><b>{name}</b><small>{about}</small></span>
            </button>
        }
    };
    // All that matters here, so that nothing is drawn again without need.
    let known =
        Memo::new(move |_| link.with(|view| (view.control.clone(), view.me, view.can_take, view.user.is_empty())));
    let choices = move || {
        let (control, me, can_take, is_device) = known.get();
        let holder = control.find(control.holder).cloned();
        if control.holder != me {
            let text = holder.map(|holder| match holder.is_there {
                true => format!("{} has control. Only one can command at a time.", holder.name),
                false => format!("{} has control, but is not connected right now.", holder.name),
            });
            let is_free = control.holder == 0;
            let asks = control.find(me).is_some_and(|person| person.asks);
            let ask = (me != 0 && !is_free).then(|| match asks {
                false => row("person", "Ask for control".into(), "They can say yes or no", Wish::Ask),
                true => row("close", "Do not ask any more".into(), "They have not answered yet", Wish::Withdraw),
            });
            let take = (me != 0 && (can_take || is_free))
                .then(|| row("key", "Take control".into(), "At once, without asking", Wish::Take));
            return view! { <p>{text.unwrap_or("Nobody has control.".into())}</p>{ask}{take} }.into_any();
        }
        let others: Vec<Person> = control.people.into_iter().filter(|person| person.id != me).collect();
        let text = match others.is_empty() {
            true => "You have control. Nobody else is connected.",
            false => "You have control. Hand it over to",
        };
        let others = others.into_iter().map(|person| {
            let about = match (person.asks, person.is_there) {
                (true, _) => "Asks for control",
                (_, true) => "Looks on",
                (_, false) => "No page is open there",
            };
            row("person", person.name, about, Wish::Give(person.id))
        });
        let let_go = (!is_device)
            .then(|| row("key", "Let go of control".into(), "Whoever commands first gets it", Wish::Give(0)));
        view! { <p>{text}</p>{others.collect_view()}{let_go} }.into_any()
    };
    let has_name = Memo::new(move |_| link.with(|view| view.user.is_empty() && view.me != 0));
    let my_person =
        Memo::new(move |_| link.with(|view| view.control.find(view.me).map(|me| me.name.clone())).unwrap_or_default());
    view! {
        {choices}
        <Show when=move || has_name.get()>
            <label class="ask-field">
                <span>"Your name, for others to see"</span>
                <input
                    type="text"
                    maxlength="40"
                    autocomplete="name"
                    placeholder=my_person
                    prop:value=my_name()
                    on:change=move |e| call_me(&event_target_value(&e))
                />
            </label>
        </Show>
    }
}

/// Across the page of whoever has control: someone else would like to have it.
#[component]
pub fn ControlBar() -> impl IntoView {
    let link = use_ctx().link;
    let asking = Memo::new(move |_| {
        link.with(|view| {
            let is_mine = view.mode == Mode::Live && view.me != 0 && view.control.holder == view.me;
            let people = view.control.people.iter().filter(|person| is_mine && person.asks);
            people.map(|person| (person.id, person.name.clone())).collect::<Vec<_>>()
        })
    });
    view! {
        <div role="alert">
            <For
                each=move || asking.get()
                key=Clone::clone
                children=|(id, name)| {
                    view! {
                        <div class="link-banner control-bar">
                            {icon("person")}<span class="grow"><b>{name}</b>" asks for control"</span>
                            <button type="button" class="btn" on:click=move |_| wish(Wish::Refuse(id))>"Keep"</button>
                            <button type="button" class="btn solid" on:click=move |_| wish(Wish::Give(id))>
                                "Hand over"
                            </button>
                        </div>
                    }
                }
            />
        </div>
    }
}
