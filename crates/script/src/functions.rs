//! The functions a script can call. Each one that checks something writes a step
//! into the log, and ends the test if it finds something wrong.

use anyhow::anyhow;
use firstbeep_core::ground::{Ground, Outcome, SentCommand};
use firstbeep_core::language::{Comparison, Condition, find_param, parse};
use firstbeep_core::mission::Param;
use firstbeep_core::proto::Stage;
use firstbeep_core::run::{TestLine, Verdict};
use starlark::collections::SmallMap;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::float::UnpackFloat;
use starlark::values::none::{NoneOr, NoneType};

use crate::bench::Bench;

/// Seconds that something may take, unless the script says otherwise.
const WITHIN: f64 = 10.0;
/// The same for a command, which can report progress for a long time.
const COMMAND_WITHIN: f64 = 120.0;
/// A person needs longer.
const ANSWER_WITHIN: f64 = 3600.0;

/// The line of the script that is being carried out.
fn line(eval: &Evaluator) -> u32 {
    let place = eval.call_stack_top_location();
    place.map_or(0, |place| place.resolve_span().begin.line as u32 + 1)
}

fn step(eval: &Evaluator, text: String, result: Result<String, String>) -> anyhow::Result<NoneType> {
    let bench = Bench::current()?;
    let (mark, note) = match &result {
        Ok(note) => (true, note.clone()),
        Err(note) => (false, note.clone()),
    };
    let line = line(eval);
    bench.tell(TestLine::Step { mark: Some(mark), line, text: text.clone(), note });
    match result {
        Ok(_) => Ok(NoneType),
        Err(why) => Err(bench.finish(Verdict::Failed, format!("Line {line}: {text}. {why}"))),
    }
}

/// A number or a text of the script, as it would be typed.
fn typed(value: Value) -> String {
    match value.unpack_str() {
        Some(text) => text.into(),
        None => value.to_str(),
    }
}

fn param(name: &str) -> anyhow::Result<Param> {
    find_param(name, None).map_err(|why| anyhow!(why))
}

/// What a script wants to become of a command.
#[derive(Clone, Copy, PartialEq)]
enum Wish {
    Done,
    /// It must not be carried out, not even in part.
    Refused,
    /// It is carried out, and reports that it did not succeed.
    Fails,
}

/// Whether a command turned out as wanted. None while it is not known.
fn judge(sent: &SentCommand, wish: Wish) -> Option<Result<String, String>> {
    let summary = sent.summary();
    let has_failed = |stage| sent.stages.get(stage).is_some_and(|report| !report.ok);
    let was_refused = has_failed(Stage::Accepted) || has_failed(Stage::Started);
    let failed_later = has_failed(Stage::Progress) || has_failed(Stage::Completed);
    let is_good = match sent.outcome {
        Outcome::Running => return None,
        Outcome::Done => true,
        // Without any reports asked for, silence is what was wanted.
        Outcome::Unconfirmed => sent.is_accepted_only() || sent.reason.is_none(),
        Outcome::Failed | Outcome::TimedOut => false,
    };
    Some(match wish {
        Wish::Done if is_good => Ok(summary),
        Wish::Refused if was_refused => Ok(format!("Refused, as it should be. {summary}")),
        Wish::Refused if is_good || failed_later => Err(format!("It should have been refused. {summary}")),
        Wish::Fails if failed_later => Ok(format!("Failed, as it should. {summary}")),
        Wish::Fails if is_good => Err(format!("It should have failed. {summary}")),
        _ => Err(summary),
    })
}

/// The value as a script sees it: a number, or the name of a state.
enum Shown {
    Number(f64),
    State(String),
}

fn newest(ground: &Ground, param: Param, since: f64) -> Option<Shown> {
    let value = ground.history.newer_than(param, since)?;
    Some(if param.is_number() { Shown::Number(value) } else { Shown::State(param.text(value)) })
}

#[starlark_module]
pub(crate) fn functions(builder: &mut GlobalsBuilder) {
    /// Sends a command and waits for its reports. Fails unless they are good.
    fn send<'v>(
        #[starlark(require = pos)] command: &str,
        #[starlark(require = named, default = false)] critical: bool,
        #[starlark(require = named, default = false)] refused: bool,
        #[starlark(require = named, default = false)] fails: bool,
        #[starlark(require = named, default = UnpackFloat(COMMAND_WITHIN))] within: UnpackFloat,
        #[starlark(kwargs)] args: SmallMap<String, Value<'v>>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let bench = Bench::current()?;
        let words = args.iter().map(|(name, value)| format!(" {name}={}", typed(*value)));
        let text = format!("{command}{}", words.collect::<String>());
        let request = parse(&text).map_err(|why| anyhow!("{text}: {why}"))?;
        if request.command.critical && !critical {
            return Err(anyhow!("{command} is critical. Add critical=True if the test really has to send it"));
        }
        let wish = match (refused, fails) {
            (false, false) => Wish::Done,
            (true, false) => Wish::Refused,
            (false, true) => Wish::Fails,
            (true, true) => return Err(anyhow!("a command that is refused cannot fail as well")),
        };
        let now = bench.now();
        let id = bench.with(|ground| ground.send(request, now))?;
        let result = bench.until(within.0, |ground| match ground.commands.get(id) {
            Some(sent) => judge(sent, wish).map(|result| (result, sent.t)),
            None => Some((Err("It is no longer recorded".into()), now)),
        })?;
        let (result, t) = result.unwrap_or_else(|| (Err(format!("Not finished after {:.0} s", within.0)), now));
        bench.count_from(t);
        step(eval, format!("Send {text}"), result)
    }

    /// Waits for a value that arrived after the last command.
    fn expect<'v>(
        #[starlark(require = pos)] name: &str,
        #[starlark(require = named)] above: Option<UnpackFloat>,
        #[starlark(require = named)] below: Option<UnpackFloat>,
        #[starlark(require = named)] equals: Option<Value<'v>>,
        #[starlark(require = named, default = UnpackFloat(WITHIN))] within: UnpackFloat,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let bench = Bench::current()?;
        let param = param(name)?;
        let given = [
            (Comparison::Above, above.map(|n| n.0.to_string())),
            (Comparison::Below, below.map(|n| n.0.to_string())),
            (Comparison::Equal, equals.map(typed)),
        ];
        let conditions = given
            .into_iter()
            .filter_map(|(comparison, text)| Some(Condition::new(param, comparison, &text?)))
            .collect::<Result<Vec<_>, String>>()
            .map_err(|why| anyhow!(why))?;
        if conditions.is_empty() {
            return Err(anyhow!("say what to expect: above=, below= or equals="));
        }
        let (begin, since) = (bench.now(), bench.since());
        let good = bench.until(within.0, |ground| {
            let value = ground.history.newer_than(param, since)?;
            conditions.iter().all(|condition| condition.holds(value)).then_some(value)
        })?;
        let result = match good {
            Some(value) => Ok(format!("{} after {:.1} s", param.text(value), bench.now() - begin)),
            None => Err(match bench.with(|ground| ground.history.newer_than(param, since))? {
                Some(value) => format!("Still {} after {:.0} s", param.text(value), within.0),
                None => format!("No value arrived in {:.0} s", within.0),
            }),
        };
        let text = conditions.iter().map(Condition::text).collect::<Vec<_>>().join(" and ");
        step(eval, format!("Expect {text}"), result)
    }

    /// The newest value that arrived after the last command.
    fn tm<'v>(
        #[starlark(require = pos)] name: &str,
        #[starlark(require = named, default = UnpackFloat(WITHIN))] within: UnpackFloat,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<Value<'v>> {
        let bench = Bench::current()?;
        let param = param(name)?;
        let since = bench.since();
        match bench.until(within.0, |ground| newest(ground, param, since))? {
            Some(Shown::Number(number)) => Ok(eval.heap().alloc(number)),
            Some(Shown::State(state)) => Ok(eval.heap().alloc(state)),
            None => {
                let why = Err(format!("No value arrived in {:.0} s", within.0));
                step(eval, format!("Read {}", param.path()), why).map(|_| Value::new_none())
            }
        }
    }

    /// Waits for an event of the spacecraft that contains a text.
    fn event<'v>(
        #[starlark(require = pos)] text: &str,
        #[starlark(require = named)] subsystem: Option<&str>,
        #[starlark(require = named, default = UnpackFloat(WITHIN))] within: UnpackFloat,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let bench = Bench::current()?;
        let (since, wanted) = (bench.since(), text.to_lowercase());
        let from = |ours: Option<&str>| {
            subsystem.is_none_or(|subsystem| ours.is_some_and(|key| key.eq_ignore_ascii_case(subsystem)))
        };
        let found = bench.until(within.0, |ground| {
            let mut new = ground.events.iter().filter(|event| event.t >= since && !event.from_ground);
            let ours =
                new.find(|e| from(e.app.map(|app| app.subsystem.key)) && e.text.to_lowercase().contains(&wanted));
            ours.map(|event| format!("{}: {}", event.label, event.text))
        })?;
        let result = found.ok_or_else(|| format!("No such event in {:.0} s", within.0));
        step(eval, format!("Expect the event \"{text}\""), result)
    }

    /// Lets time pass.
    fn wait<'v>(
        #[starlark(require = pos)] seconds: UnpackFloat,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        let bench = Bench::current()?;
        bench.until(seconds.0, |_| None::<()>)?;
        let line = line(eval);
        bench.tell(TestLine::Step { mark: None, line, text: format!("Waited {} s", seconds.0), note: String::new() });
        Ok(NoneType)
    }

    /// Writes something into the log.
    fn log<'v>(
        #[starlark(require = pos)] text: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        /// More is not read by anybody, and everybody would get it.
        const LONGEST: usize = 2_000;
        let text: String = typed(text).chars().take(LONGEST).collect();
        let step = TestLine::Step { mark: None, line: line(eval), text, note: String::new() };
        Bench::current()?.log(step)?;
        Ok(NoneType)
    }

    /// Asks a person something. True for yes.
    fn ask<'v>(
        #[starlark(require = pos)] question: &str,
        #[starlark(require = named, default = UnpackFloat(ANSWER_WITHIN))] within: UnpackFloat,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<bool> {
        let bench = Bench::current()?;
        // Said before the question was asked, so it is no answer to it.
        bench.answer();
        bench.tell(TestLine::Asked(question.into()));
        match bench.until(within.0, |_| bench.answer())? {
            Some(yes) => {
                bench.tell(TestLine::Answered(yes));
                Ok(yes)
            }
            None => step(eval, format!("Ask \"{question}\""), Err("Nobody answered".into())).map(|_| false),
        }
    }

    /// Ends the test as failed.
    fn fail<'v>(
        #[starlark(require = pos)] why: NoneOr<&str>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        step(eval, "Fail".into(), Err(why.into_option().unwrap_or("No reason given").into()))
    }
}
