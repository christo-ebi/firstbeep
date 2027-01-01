//! Puts test scripts together from the lines that they left in the recording.
//!
//! The screens do the same in `TestLog`, but they keep only as much as fits on a
//! page. A report has everything.

use firstbeep_core::format;
use firstbeep_core::run::{TestLine, Verdict};
use firstbeep_link::record::seconds;
use firstbeep_link::session::Result;
use firstbeep_link::{Reader, Record, RecordKind};

use super::PAGE;
use super::requirements;
use super::run::{Item, Kind, Standing, Step, StepMark};

/// All test scripts that were run, oldest first.
pub fn find(reader: &Reader) -> Result<Vec<Item>> {
    let mut finder = Finder::default();
    let mut after = 0;
    loop {
        let page = reader.records_of(RecordKind::Test, after, PAGE)?;
        let Some(last) = page.last() else { break };
        after = last.id;
        page.iter().for_each(|record| finder.take(record));
    }
    finder.close();
    Ok(finder.items)
}

#[derive(Default)]
struct Finder {
    items: Vec<Item>,
    /// A question to a person, and when it was asked.
    question: Option<(f64, String)>,
}

impl Finder {
    fn take(&mut self, record: &Record) {
        let t = seconds(record.t);
        let line = TestLine::read(&record.bytes);
        if let Some(TestLine::Started { file, name, about, by }) = line {
            self.close();
            let mut item = Item::begun(Kind::Test, record.id, record.t);
            item.requirements = requirements::in_title(&about);
            item.sign = format!("test {file}:{name}");
            item.place = format!("{file} · {name}");
            item.title = if about.is_empty() { name } else { about };
            item.by = by;
            return self.items.push(item);
        }
        let Some(item) = self.items.last_mut().filter(|item| !item.has_ended) else { return };
        (item.last, item.until) = (record.id, record.t);
        match line {
            Some(TestLine::Step { mark, line, text, note }) => {
                let mark = match mark {
                    Some(true) => StepMark::Ok,
                    Some(false) => StepMark::Wrong,
                    None => StepMark::Plain,
                };
                let line = (line > 0).then_some(line.into());
                // This step says already that nobody answered.
                self.question.take_if(|(_, question)| text == format!("Ask \"{question}\""));
                item.steps.push(Step { t: Some(t), line, mark, text, note });
            }
            Some(TestLine::Asked(question)) => self.question = Some((t, question)),
            Some(TestLine::Answered(yes)) => {
                let text = self.question.take().map_or(String::new(), |(_, question)| question);
                let note = if yes { "A person answered: yes" } else { "A person answered: no" };
                item.steps.push(Step { t: Some(t), line: None, mark: StepMark::Plain, text, note: note.into() });
            }
            Some(TestLine::Ended { verdict, note }) => {
                close_question(item, self.question.take());
                let standing = match verdict {
                    Verdict::Passed => Standing::Good,
                    Verdict::Failed => Standing::Bad,
                    Verdict::Stopped | Verdict::Broken | Verdict::Interrupted => Standing::Open,
                };
                item.end(standing, verdict.label(), note);
                look_back(item, verdict);
            }
            Some(TestLine::Started { .. }) => {}
            None => {
                item.remarks.push(format!("Record {} of this test cannot be read by this version", record.id));
            }
        }
    }

    /// Whatever has not ended by now never will.
    fn close(&mut self) {
        let question = self.question.take();
        let Some(item) = self.items.last_mut().filter(|item| !item.has_ended) else { return };
        close_question(item, question);
        item.why = format!("There is nothing more about it after {} UTC", format::clock_ms(seconds(item.until)));
    }
}

fn close_question(item: &mut Item, question: Option<(f64, String)>) {
    if let Some((t, text)) = question {
        item.steps.push(Step { t: Some(t), line: None, mark: StepMark::Plain, text, note: "Nobody answered".into() });
    }
}

/// Says what a result does not mean.
fn look_back(item: &mut Item, verdict: Verdict) {
    let has = |mark| item.steps.iter().any(|step| step.mark == mark);
    let remark = match verdict {
        Verdict::Passed if has(StepMark::Wrong) => {
            item.standing = Standing::Open;
            "It is recorded as passed, although one of its steps was wrong"
        }
        Verdict::Passed if !has(StepMark::Ok) => "None of its steps says what was checked. Only the script tells",
        Verdict::Broken => "The script has a mistake, or its program ended. This says nothing about the spacecraft",
        Verdict::Interrupted => "The test was cut off. This says nothing about the spacecraft",
        _ => return,
    };
    item.remarks.push(remark.into());
}
