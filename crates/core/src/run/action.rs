//! What people ask of the runner, and how it is told to a server.

/// Starts, steers or ends what is being carried out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    /// Steps as typed. Short names are looked for on `subsystem` first.
    StartQueue {
        text: String,
        subsystem: String,
    },
    /// By its ID.
    StartProcedure(String),
    /// Some lines of a runsheet. `key` is where it is kept, such as its file.
    StartSheet {
        key: String,
        lines: Vec<usize>,
        is_single: bool,
        text: String,
    },
    Stop,
    /// After the present line.
    Pause,
    GoOn {
        is_single: bool,
    },
    Skip,
    AddAlert(String),
    RemoveAlert(String),
}

impl Action {
    /// The first line has words between tabs. A runsheet follows it.
    pub fn to_text(&self) -> String {
        let single = |is_single: &bool| if *is_single { "single" } else { "all" };
        match self {
            Action::StartQueue { text, subsystem } => {
                format!("queue\t{subsystem}\t{}", text.replace(['\t', '\n'], " "))
            }
            Action::StartProcedure(id) => format!("procedure\t{id}"),
            Action::StartSheet { key, lines, is_single, text } => {
                let lines: Vec<String> = lines.iter().map(usize::to_string).collect();
                format!("sheet\t{key}\t{}\t{}\n{text}", single(is_single), lines.join(" "))
            }
            Action::Stop => "stop".into(),
            Action::Pause => "pause".into(),
            Action::GoOn { is_single } => format!("go-on\t{}", single(is_single)),
            Action::Skip => "skip".into(),
            Action::AddAlert(condition) => format!("add-alert\t{condition}"),
            Action::RemoveAlert(condition) => format!("remove-alert\t{condition}"),
        }
    }

    pub fn read(text: &str) -> Option<Action> {
        let (head, rest) = text.split_once('\n').unwrap_or((text, ""));
        let words: Vec<&str> = head.split('\t').collect();
        Some(match words[..] {
            ["queue", subsystem, text] => Action::StartQueue { text: text.into(), subsystem: subsystem.into() },
            ["procedure", id] => Action::StartProcedure(id.into()),
            ["sheet", key, single, lines] => Action::StartSheet {
                key: key.into(),
                lines: lines.split_whitespace().map(|line| line.parse().ok()).collect::<Option<_>>()?,
                is_single: single == "single",
                text: rest.into(),
            },
            ["stop"] => Action::Stop,
            ["pause"] => Action::Pause,
            ["go-on", single] => Action::GoOn { is_single: single == "single" },
            ["skip"] => Action::Skip,
            ["add-alert", condition] => Action::AddAlert(condition.into()),
            ["remove-alert", condition] => Action::RemoveAlert(condition.into()),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_read_back() {
        let sheet = Action::StartSheet {
            key: "a b.txt".into(),
            lines: vec![0, 12],
            is_single: true,
            text: "runsheet: A\nwait 1s\n".into(),
        };
        let queue = Action::StartQueue { text: "OBC.PING; wait 1s".into(), subsystem: String::new() };
        let more = [Action::Stop, Action::Pause, Action::GoOn { is_single: false }, Action::Skip];
        let alerts = [Action::AddAlert("EPS.BUS_V < 27".into()), Action::RemoveAlert("X".into())];
        for action in [sheet, queue, Action::StartProcedure("P".into())].into_iter().chain(more).chain(alerts) {
            assert_eq!(Action::read(&action.to_text()), Some(action));
        }
        for nonsense in ["", "start", "sheet\ta\tall\t1 x", "stop\tnow"] {
            assert_eq!(Action::read(nonsense), None);
        }
    }
}
