//! What weakens the evidence: what the recorder noted, and what the packet
//! standard cannot tell.

use firstbeep_core::format;
use firstbeep_core::mission::{capabilities, standard};
use firstbeep_core::run::Procedure;
use firstbeep_link::record::seconds;
use firstbeep_link::session::Result;
use firstbeep_link::{Incident, IncidentKind, Reader};

use super::run::Item;
use crate::packet_counts::many;

/// Losses are noted up to a second or so after they happened.
const NOTED_WITHIN: i64 = 2_000_000_000;

/// What the recorder noted about itself.
pub struct Losses {
    incidents: Vec<Incident>,
    /// Numbers of records that were not stored.
    ranges: Vec<(u64, u64)>,
}

impl Losses {
    pub fn read(reader: &Reader) -> Result<Losses> {
        Ok(Losses { incidents: reader.incidents()?, ranges: reader.missing_ids()? })
    }

    /// Whether the recording was never closed. It may be the present one.
    pub fn is_open(&self) -> bool {
        self.incidents.last().is_some_and(|incident| incident.kind != IncidentKind::Stopped)
    }

    /// About the recording as a whole.
    pub fn remarks(&self) -> Vec<String> {
        let mut remarks = vec![];
        let lost: u64 = self.incidents.iter().filter(|i| i.kind.is_loss()).map(|i| i.count).sum();
        if lost > 0 {
            remarks.push(format!("Known to be lost in this recording: {}", many(lost, "datagram")));
        }
        let missing: u64 = self.ranges.iter().map(|(from, to)| to.saturating_sub(*from) + 1).sum();
        if missing > 0 {
            remarks.push(format!("{} not stored, by the gaps in their numbers", were(missing, "record")));
        }
        let starts = self.incidents.iter().filter(|i| i.kind == IncidentKind::Started).count() as u64;
        if starts > 1 {
            let restarts = many(starts - 1, "restart");
            remarks.push(format!("{restarts} of the recorder. What arrived in between may be missing"));
        }
        remarks
    }

    /// Adds what concerns a run to its remarks, and says which of its commands
    /// never left.
    pub fn tell(&self, item: &mut Item) {
        let until = item.until.saturating_add(NOTED_WITHIN);
        for incident in &self.incidents {
            let at = format::clock_ms(seconds(incident.t));
            if incident.kind == IncidentKind::NotSent {
                // Its count is the number of the command.
                if let Some(sent) = item.sent.iter_mut().find(|sent| sent.record == incident.count) {
                    (sent.outcome, sent.is_confirmed) = ("It could not be sent".into(), false);
                    item.remarks.push(format!("{at} UTC: {} could not be sent", sent.text));
                }
                continue;
            }
            if incident.t < item.from || incident.t > until {
                continue;
            }
            item.remarks.push(match incident.kind {
                IncidentKind::Started => {
                    format!("{at} UTC: the recorder started again. What arrived just before is lost")
                }
                kind => format!("{at} UTC: {}", kind.text(incident.count)),
            });
        }
        for (from, to) in self.ranges.iter().filter(|(from, to)| *from <= item.last && *to >= item.number) {
            let count = to.saturating_sub(*from) + 1;
            item.remarks.push(format!("{} not stored during it, from number {from} on", were(count, "record")));
        }
    }
}

fn were(count: u64, noun: &str) -> String {
    format!("{} {}", many(count, noun), if count == 1 { "was" } else { "were" })
}

/// Says what the commands of a run do not prove.
pub fn weigh_commands(item: &mut Item) {
    let all = item.sent.len() as u64;
    let open = item.sent.iter().filter(|sent| !sent.is_confirmed).count() as u64;
    if open > 0 && Procedure::proves_completion() {
        item.remarks.push(format!("{open} of {} not reported as completed. See the commands", were(all, "command")));
    } else if open > 0 {
        item.remarks.push(format!(
            "{} does not report completion. Of its commands it is known at most that they were accepted, so the \
             result rests on the values that were checked",
            standard().label()
        ));
    }
    // An older recording does not say who sent a command.
    let is_foreign = |by: &str| !by.is_empty() && !by.ends_with(&item.sign);
    let mut others: Vec<&str> = item.sent.iter().map(|sent| sent.by.as_str()).filter(|by| is_foreign(by)).collect();
    let count = others.len() as u64;
    others.sort_unstable();
    others.dedup();
    if count > 0 {
        let others = others.join("; ");
        item.remarks.push(format!("{} sent by others meanwhile: {others}", were(count, "command")));
    }
}

/// What holds for every recording of this mission.
pub fn limits() -> Vec<String> {
    let mut limits = vec![];
    if !Procedure::proves_completion() {
        limits.push(format!(
            "{} does not report completion. A command is known to be accepted at most, and a pass rests on the values \
             that were checked",
            standard().label()
        ));
    }
    if !capabilities().telemetry_checksum {
        limits.push(format!(
            "Telemetry of {} has no checksum, so packets that were damaged on their way cannot be told from others",
            standard().label()
        ));
    }
    limits
}
