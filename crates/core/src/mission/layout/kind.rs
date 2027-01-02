//! The kinds of cards. What a screen calls them, and how each is read, is in the
//! catalogue of the screens. What they show is worked out in the crate `cards`.

use crate::mission::Param;

/// How wide a card is: one, two or three columns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    S,
    M,
    L,
}

impl Size {
    pub const ALL: [(Size, &'static str); 3] = [(Size::S, "s"), (Size::M, "m"), (Size::L, "l")];

    pub fn key(self) -> &'static str {
        Size::ALL.into_iter().find(|(size, _)| *size == self).map_or("s", |(_, key)| key)
    }

    pub fn from_key(key: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|(_, own)| *own == key).map(|(size, _)| size)
    }
}

/// Which parameters a card can show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fits {
    Anything,
    Numbers,
    /// Numbers with at least one limit.
    Limited,
    /// Numbers with a low and a high limit.
    Between,
    /// Modes and switches.
    States,
    /// Only on or off.
    Switches,
}

impl Fits {
    pub fn takes(self, param: Param) -> bool {
        let (low, high) = param.good_range();
        match self {
            Fits::Anything => true,
            Fits::Numbers => param.is_number(),
            Fits::Limited => param.is_number() && (low.is_some() || high.is_some()),
            Fits::Between => param.is_number() && low.is_some() && high.is_some(),
            Fits::States => !param.is_number(),
            Fits::Switches => param.states.len() == 2,
        }
    }

    /// Why a card cannot show a parameter.
    pub fn refusal(self) -> &'static str {
        match self {
            Fits::Anything => "",
            Fits::Numbers => "This card needs a number, not a mode or switch",
            Fits::Limited => "This card needs a parameter with limits",
            Fits::Between => "This card needs a low and a high limit",
            Fits::States => "This card needs a mode or a switch",
            Fits::Switches => "This card needs a switch with two states",
        }
    }
}

/// What a kind of card needs, and how it begins.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// Its name in `bench.kdl`.
    pub key: &'static str,
    pub size: Size,
    /// The time it looks back, in minutes. None where it has none to choose.
    pub minutes: Option<u16>,
    /// Least and most parameters, and which.
    pub params: (usize, usize),
    pub fits: Fits,
    /// It is about one command.
    pub has_command: bool,
}

/// Declares the kinds, each with its [`Spec`], in the order of the catalogue.
macro_rules! kinds {
    ($($kind:ident: $key:literal $size:ident $minutes:expr, $least:literal to $most:literal $fits:ident $($command:ident)?;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Kind { $($kind),* }

        impl Kind {
            pub const ALL: &'static [Kind] = &[$(Kind::$kind),*];

            pub fn spec(self) -> Spec {
                match self {
                    $(Kind::$kind => Spec {
                        key: $key,
                        size: Size::$size,
                        minutes: $minutes,
                        params: ($least, $most),
                        fits: Fits::$fits,
                        has_command: false $(|| stringify!($command) == "command")?,
                    }),*
                }
            }
        }
    };
}

kinds! {
    Tiles: "tiles" L None, 0 to 0 Anything;
    Value: "value" S Some(60), 1 to 1 Anything;
    Limits: "limits" S Some(60), 1 to 1 Limited;
    Watch: "watch" M Some(60), 1 to 8 Anything;
    Movers: "movers" S Some(5), 0 to 0 Anything;
    Trend: "trend" M Some(60), 1 to 1 Numbers;
    Compare: "compare" M Some(60), 1 to 4 Between;
    Ranges: "ranges" S Some(30), 1 to 1 Numbers;
    Spread: "spread" S Some(60), 1 to 1 Numbers;
    Pair: "pair" S Some(60), 2 to 2 Numbers;
    Outlook: "outlook" S Some(60), 1 to 1 Limited;
    States: "states" M Some(60), 1 to 6 States;
    Health: "health" M Some(60), 0 to 0 Anything;
    Packets: "packets" S Some(30), 0 to 0 Anything;
    Commands: "commands" S None, 0 to 0 Anything;
    Tests: "tests" S None, 0 to 0 Anything;
    Again: "again" S None, 1 to 1 Numbers command;
    Usual: "usual" S Some(60), 1 to 1 Numbers;
    After: "after" S None, 0 to 0 Anything;
    Drift: "drift" S Some(240), 1 to 1 Numbers;
    Answer: "answer" S Some(60), 0 to 0 Anything;
    Duty: "duty" S Some(60), 1 to 6 Switches;
    Orbit: "orbit" S Some(95), 1 to 1 Numbers;
    Rhythm: "rhythm" S None, 0 to 0 Anything;
    Many: "many" M Some(60), 1 to 8 Numbers;
}

impl Kind {
    pub fn from_key(key: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|kind| kind.spec().key == key)
    }
}
