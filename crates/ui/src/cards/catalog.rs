//! What the kinds of cards are called, and how each is read. Short, because
//! people read it while they work.

use firstbeep_core::mission::Kind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Overview,
    Values,
    Charts,
    States,
    Commands,
    Hints,
}

impl Group {
    pub const ALL: [(Group, &'static str); 6] = [
        (Group::Overview, "Overview"),
        (Group::Values, "Values"),
        (Group::Charts, "Charts"),
        (Group::States, "States and packets"),
        (Group::Commands, "Commands and tests"),
        (Group::Hints, "Finds what limits miss"),
    ];
}

pub struct Entry {
    pub group: Group,
    pub name: &'static str,
    /// What it is for, in one line.
    pub about: &'static str,
    /// How to read it.
    pub read: &'static str,
    /// What it cannot do.
    pub caution: &'static str,
}

const fn entry(
    group: Group,
    name: &'static str,
    about: &'static str,
    read: &'static str,
    caution: &'static str,
) -> Entry {
    Entry { group, name, about, read, caution }
}

#[expect(clippy::too_many_lines, reason = "a list of texts, with nothing to follow")]
pub fn entry_of(kind: Kind) -> Entry {
    use Group::{Charts, Commands, Hints, Overview, States, Values};
    match kind {
        Kind::Tiles => entry(
            Overview,
            "Coloured tiles",
            "Every parameter at a glance",
            "Green is within limits. The darker the green, the more room is left. Yellow is a warning, red an alarm.",
            "Parameters you hide still appear while they are out of limits.",
        ),
        Kind::Health => entry(
            Overview,
            "Health history",
            "Was anything wrong while you were away?",
            "One row for each subsystem, one box for a piece of time. A box has the colour of its worst moment.",
            "It says that something was wrong, not what.",
        ),
        Kind::Value => entry(
            Values,
            "Value",
            "A subsystem and its most important value",
            "The large number is now. Below it is the change over the time of the small curve.",
            "",
        ),
        Kind::Limits => entry(
            Values,
            "Limits",
            "How much room is left",
            "The white mark is now. Green is the normal range, yellow warns, red is an alarm. The grey line above shows \
             how far the value went.",
            "",
        ),
        Kind::Watch => entry(
            Values,
            "Watch list",
            "The values you always look at",
            "One line for each: its curve, the value now, and the change over that time.",
            "",
        ),
        Kind::Movers => entry(
            Values,
            "Biggest changes",
            "What has moved most, found by itself",
            "The values that changed most, compared with how much each of them usually moves.",
            "Values that always move a little are left out.",
        ),
        Kind::Trend => entry(
            Charts,
            "Trend",
            "One value over time, with commands",
            "The dotted line is where it began. TC marks a command to this subsystem. The pale band shows the true \
             lowest and highest values.",
            "",
        ),
        Kind::Compare => entry(
            Charts,
            "Compare",
            "Several values, each between its own limits",
            "All lines share one scale: the foot is the low warning of each value, the top its high warning. The \
             nearest line to an edge is the closest to its limit.",
            "Equal height does not mean equal values.",
        ),
        Kind::Ranges => entry(
            Charts,
            "Ranges",
            "Short peaks that an average hides",
            "Each bar goes from the lowest to the highest value of its time. The dot is the average.",
            "",
        ),
        Kind::Spread => entry(
            Charts,
            "Distribution",
            "Where a value usually is",
            "The higher a bar, the more often the value was there. The strong bar is now.",
            "It does not show when something happened.",
        ),
        Kind::Pair => entry(
            Charts,
            "One against another",
            "Do two values depend on each other?",
            "Each dot is one moment. If the dots form a line, the two values move together. Blue dots are newer, the \
             large one is now.",
            "Moving together does not prove that one causes the other.",
        ),
        Kind::Many => entry(
            Charts,
            "Many values at once",
            "Patterns across many values",
            "Blue is below the middle of what each value did, orange above. The stronger the colour, the further away.",
            "For patterns only. It shows no exact values.",
        ),
        Kind::Orbit => entry(
            Charts,
            "Orbit on orbit",
            "This orbit compared with the last ones",
            "Each line is one orbit, and the right edge is now. Blue is the last orbit, grey are those before.",
            "Set how long an orbit takes. If it is wrong, the lines do not match.",
        ),
        Kind::States => entry(
            States,
            "Modes and switches",
            "What was on, and when",
            "One row for each. Green is on or a special mode, grey is the usual state. Pale grey means nothing arrived.",
            "",
        ),
        Kind::Duty => entry(
            States,
            "On time",
            "How long and how often something was on",
            "The bar and the percentage show how much of the time it was on. 3× means switched on three times.",
            "Shorter than the time between two reports is not seen.",
        ),
        Kind::Packets => entry(
            States,
            "Packets",
            "Is the link good?",
            "Green packets arrived well, violet ones were damaged, red ones are missing.",
            "",
        ),
        Kind::Rhythm => entry(
            States,
            "Packet rhythm",
            "Do packets come regularly?",
            "One mark for each packet. Even spacing is good. A hole means that one is late or missing.",
            "",
        ),
        Kind::Commands => entry(
            Commands,
            "Commands",
            "The last ones, and the next",
            "Commands that wait on board come first, with the time left. Below are the last ones, with their result.",
            "",
        ),
        Kind::After => entry(
            Commands,
            "After a command",
            "What changed after the last command",
            "Every value that moved after the last command, the quickest first.",
            "Close in time does not prove the cause.",
        ),
        Kind::Again => entry(
            Commands,
            "Same command again",
            "Does it react as it did before?",
            "Every run of one command, laid on top of each other at the moment of sending. Blue is the last one. If it \
             leaves the grey lines, something is different.",
            "Only runs of the last 4 hours.",
        ),
        Kind::Answer => entry(
            Commands,
            "Time to answer",
            "How quickly commands are answered",
            "Each dot is a command: the higher, the longer until its first answer. Red dots at the top never got one.",
            "",
        ),
        Kind::Tests => entry(
            Commands,
            "Tests",
            "How the test scripts ended",
            "One box for each test of this session. Green passed, red failed, yellow was stopped.",
            "",
        ),
        Kind::Usual => entry(
            Hints,
            "Usual range",
            "Within limits, but not as usual",
            "The grey band is where the value nearly always was. “Unusual” means that it has left this band.",
            "A hint, not an alarm. A fault that was there from the beginning looks usual.",
        ),
        Kind::Drift => entry(
            Hints,
            "Slow drift",
            "Small, slow changes that noise hides",
            "The dots are the values, the blue line is smoothed. “Drifting” means that the line has left the grey band \
             where it began.",
            "Only for values that should stay the same.",
        ),
        Kind::Outlook => entry(
            Hints,
            "Outlook",
            "When a limit will be reached",
            "The dashed line goes on as the value did lately. The grey fan shows how unsure that is.",
            "Only an estimate. It is wrong as soon as something is switched.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_explained_in_a_few_words() {
        for (group, _) in Group::ALL {
            assert!(Kind::ALL.iter().any(|kind| entry_of(*kind).group == group));
        }
        for kind in Kind::ALL {
            let entry = entry_of(*kind);
            assert!(entry.read.len() < 240 && entry.about.len() < 50 && entry.caution.len() < 90, "{}", entry.name);
            assert!(!entry.read.contains("  ") && !entry.about.ends_with('.'), "{}", entry.name);
        }
    }
}
