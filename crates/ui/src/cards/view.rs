use std::time::Duration;

use firstbeep_cards::{Body, Face, Lane, Row, Tone, face};
use firstbeep_core::mission::{Card, Kind, Param};
use leptos::prelude::*;

use super::catalog::entry_of;
use super::drawing::{drawing, tone_class};
use crate::components::{Help, icon, param_href};
use crate::folder::in_folder;
use crate::state::{Ctx, Topic, use_ctx};

/// Explains a kind of card.
#[component]
pub fn CardHelp(kind: Kind, #[prop(into)] id: String) -> impl IntoView {
    let entry = entry_of(kind);
    view! {
        <Help id=id title=entry.name>
            <p>{entry.read}</p>
            {(!entry.caution.is_empty()).then(|| view! { <p class="muted">{entry.caution}</p> })}
        </Help>
    }
}

/// Moments in a second at which cards are worked out, and the time between them.
/// All at once would hold up everything else on a small computer.
const MOMENTS: u32 = 30;
const APART: Duration = Duration::from_millis(30);

/// Cards that answer at once when a command is sent or reported on.
fn is_about_commands(kind: Kind) -> bool {
    matches!(kind, Kind::Commands | Kind::After | Kind::Again | Kind::Answer | Kind::Tests)
}

/// What a card shows, worked out once a second, each card at its own moment. Values
/// come many times a second, but nobody can read that fast.
fn face_of(ctx: Ctx, card: Card, place: u32) -> Memo<Face> {
    let second = ctx.memo(Topic::Values, |ground| ground.history.last_t() as i64);
    let beat = RwSignal::new(second.get_untracked());
    Effect::new(move |before: Option<i64>| {
        let now = second.get();
        if before.is_some() {
            // The card may be gone by then.
            set_timeout(
                move || {
                    let _ = beat.try_set(now);
                },
                APART * (place % MOMENTS),
            );
        }
        now
    });
    Memo::new(move |_| {
        beat.get();
        match is_about_commands(card.kind) {
            true => ctx.read(Topic::Activity, |ground| face(ground, &card)),
            false => ctx.peek(|ground| face(ground, &card)),
        }
    })
}

fn chip(chip: Option<(Tone, String)>) -> impl IntoView {
    chip.map(|(tone, text)| {
        let title = text.clone();
        let (class, symbol) = match tone {
            Tone::Ok => ("chip ok", Some("ok")),
            Tone::Warning => ("chip warn", Some("warn")),
            Tone::Alarm => ("chip alarm", Some("alarm")),
            Tone::Stale => ("chip stale", Some("stale")),
            _ => ("chip hint", None),
        };
        view! { <span class=class title=title>{symbol.map(icon)}<span>{text}</span></span> }
    })
}

/// A link if there is something to open.
fn named(text: String, opens: Option<Param>) -> AnyView {
    match opens {
        Some(param) => view! { <a href=in_folder(&param_href(param))>{text}</a> }.into_any(),
        None => view! { <span>{text}</span> }.into_any(),
    }
}

fn row(row: &Row) -> impl IntoView + use<> {
    let tone = match row.tone {
        Tone::Warning | Tone::Alarm | Tone::Stale | Tone::Ok => tone_class(row.tone),
        _ => "",
    };
    let bar = row.share.map(|share| {
        view! { <span class="share"><i style=format!("width:{:.0}%", share * 100.0)></i></span> }
    });
    view! {
        <li class=tone>
            <div class="name">{named(row.name.clone(), row.opens)}<small class="mono">{row.sub.clone()}</small></div>
            {row.spark.as_ref().map(drawing)}
            {bar}
            <b class="num">{row.value.clone()}</b>
            <span class="num note">{row.note.clone()}</span>
        </li>
    }
}

fn lane(lane: &Lane) -> impl IntoView + use<> {
    view! { <div class="strip"><span>{lane.name.clone()}</span>{drawing(&lane.drawing)}</div> }
}

fn body(body: &Body) -> AnyView {
    match body {
        Body::None => ().into_any(),
        Body::Nothing(why) => view! { <p class="nothing">{why.clone()}</p> }.into_any(),
        Body::Plot(plot) => drawing(plot).into_any(),
        Body::Lanes(lanes) => view! { <div class="strips">{lanes.iter().map(lane).collect_view()}</div> }.into_any(),
        Body::Rows(rows) => view! { <ul class="rows">{rows.iter().map(row).collect_view()}</ul> }.into_any(),
    }
}

/// Everything inside the frame of a card. Only what differs is put on the screen
/// anew.
#[component]
pub fn CardFace(
    card: Card,
    #[prop(into)] id: String,
    /// Which of several cards it is, so that not all are worked out at once.
    #[prop(optional)]
    place: u32,
) -> impl IntoView {
    let kind = card.kind;
    let face = face_of(use_ctx(), card, place);
    let part = move |read: fn(&Face) -> String| Memo::new(move |_| face.with(read));
    let (sub, note) = (part(|face| face.sub.clone()), part(|face| face.note.clone()));
    let title = Memo::new(move |_| face.with(|face| (face.title.clone(), face.opens)));
    let chips = Memo::new(move |_| face.with(|face| face.chip.clone()));
    let value = Memo::new(move |_| face.with(|face| face.value.clone()));
    let names = Memo::new(move |_| face.with(|face| face.names.clone()));
    let foot = Memo::new(move |_| face.with(|face| face.foot.clone()));
    let name = |(tone, name): (Tone, String)| view! { <span><i class=tone_class(tone)></i>{name}</span> };
    view! {
        <header>
            <div>
                <b title=move || title.get().0>{move || { let (title, opens) = title.get(); named(title, opens) }}</b>
                <small class="mono">{sub}</small>
            </div>
            {move || chip(chips.get())}
            <CardHelp kind=kind id=format!("help-{id}")/>
        </header>
        <Show when=move || value.with(Option::is_some)>
            <div class="now">
                {move || value.get().map(|(number, unit)| view! { <strong>{number}" "<em>{unit}</em></strong> })}
                <span class="num">{note}</span>
            </div>
        </Show>
        {move || face.with(|face| body(&face.body))}
        <Show when=move || names.with(|names| !names.is_empty())>
            <div class="names">{move || names.get().into_iter().map(name).collect_view()}</div>
        </Show>
        <Show when=move || foot.with(|foot| !foot.is_empty())>
            <div class="foot">{move || foot.get().into_iter().map(|t| view! { <span>{t}</span> }).collect_view()}</div>
        </Show>
    }
}
