//! One function for each kind of card.

mod again;
mod commands;
mod course;
mod duty;
mod health;
mod limits;
mod link;
mod many;
mod orbit;
mod outlook;
mod pair;
mod spread;
pub(crate) mod states;
mod tests;
mod unusual;
mod values;

use firstbeep_core::ground::Ground;
use firstbeep_core::mission::{Card, Kind, Param};

use crate::face::Face;

/// What a card shows now.
pub fn face(ground: &Ground, card: &Card) -> Face {
    let (least, _) = card.kind.spec().params;
    if let Some(misfit) = card.params.iter().find(|param| !card.kind.spec().fits.takes(**param)) {
        return Face::of(*misfit, f64::NAN).nothing(card.kind.spec().fits.refusal());
    }
    if card.params.len() < least {
        return Face::default().nothing("What this card was about is not in the mission file any more");
    }
    let about = |show: fn(&Ground, &Card, Param) -> Face| match card.params.first() {
        Some(param) => show(ground, card, *param),
        None => Face::default().nothing("Choose a parameter"),
    };
    match card.kind {
        // The screens draw these themselves.
        Kind::Tiles => Face::default(),
        Kind::Value => about(values::value),
        Kind::Limits => about(limits::limits),
        Kind::Watch => values::watch(ground, card),
        Kind::Movers => values::movers(ground, card),
        Kind::Trend => about(course::trend),
        Kind::Compare => many::compare(ground, card),
        Kind::Ranges => about(course::ranges),
        Kind::Spread => about(spread::spread),
        Kind::Pair => pair::pair(ground, card),
        Kind::Outlook => about(outlook::outlook),
        Kind::States => states::states(ground, card),
        Kind::Health => health::health(ground, card),
        Kind::Packets => link::packets(ground, card),
        Kind::Commands => commands::commands(ground, card),
        Kind::Tests => tests::tests(ground),
        Kind::Again => about(again::again),
        Kind::Usual => about(unusual::usual),
        Kind::After => commands::after(ground, card),
        Kind::Drift => about(unusual::drift),
        Kind::Answer => commands::answer(ground, card),
        Kind::Duty => duty::duty(ground, card),
        Kind::Orbit => about(orbit::orbit),
        Kind::Rhythm => link::rhythm(ground),
        Kind::Many => many::many(ground, card),
    }
}

/// How many lines a list has room for.
fn rows(card: &Card) -> usize {
    if card.size == firstbeep_core::mission::Size::S { 4 } else { 5 }
}
