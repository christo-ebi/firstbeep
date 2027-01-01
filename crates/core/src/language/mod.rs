//! What people type. The command box, runsheets and test procedures share one
//! language:
//!
//! ```text
//! EPS.SET_HEATER state=ON                      send a command
//! EPS.SET_HEATER state=ON expect BUS_I > 1.9   send it, then check a value
//! OBC.PING; wait 10s; THM.PING                 several steps, a queue
//! note harness swapped                         see `Entry` for the rest
//! ```

mod complete;
mod condition;
mod entry;
mod parse;
mod request;
mod sheet;
mod when;

pub use complete::{Action, Completion, complete};
pub use condition::{Comparison, Condition, find_param};
pub use entry::{Entry, Step, read_entry, send_steps};
pub use parse::parse;
pub use request::{ACK_WORDS, CommandRequest, ack_text, read_ack};
pub use sheet::{Line, Runsheet, examples, read_line};
pub use when::When;

/// Splits off a leading word, ignoring case. The rest has no spaces around it.
fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let (head, rest) = text.split_at_checked(word.len())?;
    let whole = rest.is_empty() || rest.starts_with(' ');
    (whole && head.eq_ignore_ascii_case(word)).then(|| rest.trim())
}
