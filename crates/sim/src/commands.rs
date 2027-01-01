use firstbeep_core::ground::period_change;
use firstbeep_core::language::CommandRequest;
use firstbeep_core::mission::demo::{commands, params};
use firstbeep_core::mission::messages::{self, app_of};
use firstbeep_core::mission::{App, Operation, Param, ScheduleOperation, packets};
use firstbeep_core::proto::packet::u16_at;
use firstbeep_core::proto::{Ack, CommandReport, Integrity, Severity, Stage, TelemetryPacket, TimeFormat};
use firstbeep_core::wire;

use super::Simulator;

/// Why the simulated spacecraft refuses a command. The demo's mission file has
/// the texts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refusal {
    UnknownFunction = 1,
    ReleaseTimePassed = 2,
    NotInSchedule = 3,
    ForbiddenInSafe = 4,
}

impl Refusal {
    /// The number a report carries in the standard in use.
    fn number(self) -> u16 {
        messages::profile().refusal_number(self as u16)
    }
}

/// Seconds after which each stage is reached.
const DUE: [(Stage, f64); 4] =
    [(Stage::Accepted, 0.25), (Stage::Started, 0.6), (Stage::Progress, 1.0), (Stage::Completed, 1.7)];
/// A command that finds its subsystem switched off is forgotten after this time.
const FORGET_AFTER: f64 = 10.0;
/// Commands more overdue than this are not run. The computer was off.
const LATE: f64 = 3.0;
const REBOOT_SECONDS: f64 = 12.0;

/// A command that an app is working on.
pub struct Running {
    received: f64,
    app: App,
    /// None if the app does not know it.
    request: Option<CommandRequest>,
    /// Set when it puts another command into the schedule.
    insert: Option<Scheduled>,
    ack: Ack,
    count: u16,
    opcode: u32,
    id: [u8; 4],
    /// Stages already behind it.
    stages_done: usize,
}

/// A command kept on board until it is due.
#[derive(Clone)]
pub struct Scheduled {
    release: f64,
    packet: Vec<u8>,
}

impl Scheduled {
    fn id(&self) -> [u8; 4] {
        self.packet.first_chunk().copied().unwrap_or_default()
    }

    fn is(&self, apid: Option<u16>, count: Option<u16>) -> bool {
        let of = |at| u16_at(&self.packet, at);
        of(0).map(|id| id & 0x7FF) == apid && of(2).map(|sequence| sequence & 0x3FFF) == count
    }
}

impl Simulator {
    /// Takes a command from the link. Damaged ones, and ones for an app that
    /// does not exist, are dropped without a word.
    pub(super) fn accept(&mut self, packet: &[u8], now: f64) {
        let Ok(reading) = packets().read(packet) else { return };
        let Some(app) = app_of(&reading.key).filter(|_| reading.integrity != Integrity::Wrong) else { return };
        let insert =
            packets().read_schedule(packet).map(|(release, inner)| Scheduled { release, packet: inner.to_vec() });
        self.running.push(Running {
            received: now,
            app,
            request: wire::decode_command(packet),
            insert,
            ack: reading.ack,
            count: reading.header.count,
            opcode: reading.key.code,
            id: packet.first_chunk().copied().unwrap_or_default(),
            stages_done: 0,
        });
    }

    /// Moves every command on through its stages.
    pub(super) fn carry_out(&mut self, now: f64) {
        self.release_due(now);
        for mut command in std::mem::take(&mut self.running) {
            let is_open = if self.is_online(command.app.subsystem, now) {
                self.work_on(&mut command, now)
            } else {
                now - command.received <= FORGET_AFTER
            };
            if is_open {
                self.running.push(command);
            }
        }
    }

    /// Returns whether there is more to do.
    fn work_on(&mut self, command: &mut Running, now: f64) -> bool {
        // Apps do not all answer at the same speed.
        let pace = 0.6 + f64::from(command.count) * 37.0 % 100.0 / 100.0;
        for (stage, due) in DUE.into_iter().skip(command.stages_done) {
            if now - command.received < due * pace {
                return true;
            }
            command.stages_done += 1;
            let refusal = match stage {
                Stage::Accepted => self.check_known(command),
                Stage::Started => self.check_allowed(command, now),
                Stage::Progress | Stage::Completed => None,
            };
            self.count_decision(command.app, stage, refusal);
            if refusal.is_some() || command.ack.asks(stage) {
                self.report(command, stage, refusal, now);
            }
            if let Some(refusal) = refusal {
                let text = format!("TC {} rejected: {}", command.count, messages::failure_text(Some(refusal as u16)));
                self.send_event(now, command.app.hero(), Severity::Low, text);
                return false;
            }
        }
        if let Some(scheduled) = command.insert.take() {
            self.schedule.push(scheduled);
            self.count_schedule();
        } else if let Some(request) = &command.request {
            self.apply(request, now);
        }
        false
    }

    fn check_known(&self, command: &Running) -> Option<Refusal> {
        (command.request.is_none() && command.insert.is_none()).then_some(Refusal::UnknownFunction)
    }

    fn check_allowed(&self, command: &Running, now: f64) -> Option<Refusal> {
        if let Some(scheduled) = &command.insert {
            return (scheduled.release <= now).then_some(Refusal::ReleaseTimePassed);
        }
        let request = command.request.as_ref()?;
        let is_safe = self.target[params::MODE] == 0.0;
        match request.command.operation {
            Operation::Schedule(ScheduleOperation::Delete) => {
                self.named(&request.args).is_none().then_some(Refusal::NotInSchedule)
            }
            _ => (request.command == commands::SET_WHEEL_SPEED && is_safe).then_some(Refusal::ForbiddenInSafe),
        }
    }

    /// cFS apps count what they accepted and refused.
    fn count_decision(&mut self, app: App, stage: Stage, refusal: Option<Refusal>) {
        let (accepted, refused) = &mut self.counters[app];
        if refusal.is_some() {
            *refused = refused.wrapping_add(1);
        } else if stage == Stage::Started {
            *accepted = accepted.wrapping_add(1);
        }
    }

    /// Reports a stage, if the packet standard has a report for it.
    fn report(&mut self, command: &Running, stage: Stage, refusal: Option<Refusal>, now: f64) {
        let reference = messages::profile().reference(command.id, command.opcode, stage, refusal.is_some());
        let report = CommandReport {
            request: reference.request,
            stage: reference.stage,
            ok: refusal.is_none(),
            failure: refusal.map(Refusal::number),
        };
        self.transmit(now, |count| packets().encode_report(command.app.apid, &report, count, now));
    }

    /// Releases scheduled commands that are due.
    fn release_due(&mut self, now: f64) {
        // Commands come due while the computer is off, too. They are not made
        // up for afterwards.
        if !self.is_online(commands::ENABLE_SCHEDULE.app.subsystem, now) {
            return;
        }
        let (due, waiting) = std::mem::take(&mut self.schedule).into_iter().partition(|s| s.release <= now);
        self.schedule = waiting;
        let due: Vec<Scheduled> = due;
        let is_on = self.schedule_is_on;
        for scheduled in due.iter().filter(|s| is_on && now - s.release <= LATE) {
            self.accept(&scheduled.packet, now);
        }
        if !due.is_empty() {
            self.count_schedule();
        }
    }

    fn count_schedule(&mut self) {
        self.target[params::SCHED_N] = self.schedule.len() as f64;
    }

    /// Position of the scheduled command that `apid` and `seq` name.
    fn named(&self, args: &[String]) -> Option<usize> {
        let number = |i: usize| args.get(i).and_then(|a| a.parse::<u16>().ok());
        self.schedule.iter().position(|s| s.is(number(0), number(1)))
    }

    /// The effect of a completed command.
    fn apply(&mut self, request: &CommandRequest, now: f64) {
        let text = match request.command.operation {
            // The demonstration has none.
            Operation::Request { .. } => return,
            Operation::ConnectionTest => return self.answer_test(request.command.app, now),
            Operation::Schedule(operation) => self.change_schedule(operation, &request.args, now),
            Operation::ReportPeriod => {
                let Some((report, period)) = period_change(request.command.app, &request.args) else { return };
                self.periods[report] = period;
                format!("{} period set to {period} s", report.name)
            }
            Operation::Function(_) => match self.run_function(request, now) {
                Some(text) => text,
                None => return,
            },
        };
        self.send_event(now, request.command.shows, Severity::Info, text);
    }

    fn answer_test(&mut self, app: App, now: f64) {
        match messages::test_reply_key(app) {
            Some(key) => {
                self.transmit(now, |count| {
                    packets().encode_telemetry(&TelemetryPacket { key, count, time: now, data: &[] })
                });
            }
            None => self.send_event(now, app.hero(), Severity::Info, "Connection test answered".into()),
        }
    }

    fn change_schedule(&mut self, operation: ScheduleOperation, args: &[String], now: f64) -> String {
        let text = match operation {
            ScheduleOperation::Enable | ScheduleOperation::Disable => {
                self.schedule_is_on = operation == ScheduleOperation::Enable;
                format!("Schedule switched {}", if self.schedule_is_on { "on" } else { "off" })
            }
            ScheduleOperation::Reset => {
                format!("Schedule emptied, {} deleted", self.schedule.drain(..).count())
            }
            ScheduleOperation::Delete => {
                if let Some(at) = self.named(args) {
                    self.schedule.remove(at);
                }
                format!("Scheduled command {} deleted", args.join(" "))
            }
            ScheduleOperation::Report => {
                // How many, then the time and request ID of each.
                let mut data = vec![self.schedule.len().min(255) as u8];
                for scheduled in self.schedule.iter().take(255) {
                    data.extend(TimeFormat::DEFAULT.write(scheduled.release));
                    data.extend(scheduled.id());
                }
                if let Some(key) = messages::schedule_report_key() {
                    self.transmit(now, |count| {
                        packets().encode_telemetry(&TelemetryPacket { key, count, time: now, data: &data })
                    });
                }
                format!("Schedule reported, {} waiting", self.schedule.len())
            }
        };
        self.count_schedule();
        text
    }

    /// Changes the targets that values move to. Returns the event text.
    fn run_function(&mut self, request: &CommandRequest, now: f64) -> Option<String> {
        let value = request.args.first().map(String::as_str).unwrap_or_default();
        let is_on = value == "ON";
        let on_off = if is_on { "on" } else { "off" };
        let number = value.parse::<f64>().unwrap_or(0.0);
        let state = |param: Param| param.states.iter().position(|s| *s == value).unwrap_or(0) as f64;
        let text = match request.command {
            commands::SET_HEATER => {
                self.target[params::HEATER] = f64::from(is_on);
                self.target[params::BAT_TEMP] = if is_on { 43.0 } else { 22.0 };
                self.target[params::TANK_T] = if is_on { 31.0 } else { 21.6 };
                format!("Battery heater switched {on_off}")
            }
            commands::SET_PAYLOAD_RAIL => {
                self.target[params::PLD_RAIL] = f64::from(is_on);
                format!("Payload rail switched {on_off}")
            }
            commands::SET_MODE => {
                self.target[params::MODE] = state(params::MODE);
                format!("Software mode is now {value}")
            }
            commands::REBOOT => {
                self.target[params::MODE] = 1.0;
                self.switch_off(request.command.app.subsystem, now + REBOOT_SECONDS);
                "Restart requested".into()
            }
            commands::SET_TX => {
                self.target[params::TX] = f64::from(is_on);
                self.target[params::TX_PWR] = if is_on { 27.0 } else { 0.0 };
                self.target[params::PA_T] = if is_on { 39.0 } else { 26.0 };
                format!("Transmitter switched {on_off}")
            }
            commands::SET_TX_POWER => {
                self.target[params::TX_PWR] = number;
                self.target[params::PA_T] = 12.0 + number;
                format!("Transmit power set to {number} dBm")
            }
            commands::SET_ADCS_MODE => {
                self.target[params::ADCS_MODE] = state(params::ADCS_MODE);
                format!("Control mode is now {value}")
            }
            commands::SET_WHEEL_SPEED => {
                self.target[params::WHEEL] = number;
                format!("Wheel speed target set to {number} rpm")
            }
            _ => return None,
        };
        self.load_bus();
        Some(text)
    }

    /// Everything that draws power shows on the bus of the power subsystem.
    fn load_bus(&mut self) {
        let heater = self.target[params::HEATER];
        let payload = self.target[params::PLD_RAIL];
        let power = 10f64.powf((self.target[params::TX_PWR] - 27.0) / 10.0);
        let transmitter = self.target[params::TX] * 0.25 * power;
        self.target[params::BUS_I] = 1.07 + transmitter + 0.9 * heater + 1.1 * payload;
        self.target[params::BUS_V] = 28.17 - 0.28 * transmitter - 0.25 * heater - 0.3 * payload;
    }
}
