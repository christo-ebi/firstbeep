//! Pieces of the page. Everything that comes from the recording goes through
//! [`plain`], because anyone who sends a packet or names a test can choose it.

use firstbeep_core::format;

use super::run::{Item, Kind, Sent, Standing, Step, StepMark};
use crate::packet_counts::many;

/// Text that a browser takes for nothing but text.
pub fn plain(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#39;"),
            '\n' | '\t' => safe.push(' '),
            // Could turn the text around it into something else.
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' => safe.push('\u{fffd}'),
            c if c.is_control() => safe.push('\u{fffd}'),
            c => safe.push(c),
        }
    }
    safe
}

/// A result with a sign, so that it can be told without colours.
pub fn badge(standing: Standing, text: &str) -> String {
    let (class, sign) = match standing {
        Standing::Good => ("good", "✓"),
        Standing::Bad => ("bad", "✗"),
        Standing::Open => ("open", "–"),
    };
    format!("<span class=\"badge {class}\"><i>{sign}</i> {}</span>", plain(text))
}

pub fn duration(from: i64, until: i64) -> String {
    let seconds = until.saturating_sub(from).max(0) as f64 / 1e9;
    if seconds < 60.0 { format!("{seconds:.1} s") } else { format::span(seconds) }
}

/// `2026-12-31 12:30:00`
pub fn moment(t: f64) -> String {
    format::stamp(t).replace('T', " ")
}

pub fn list(class: &str, lines: &[String]) -> String {
    let lines: String = lines.iter().map(|line| format!("<li>{}</li>", plain(line))).collect();
    format!("<ul class=\"{class}\">{lines}</ul>\n")
}

pub fn kind(kind: Kind) -> &'static str {
    match kind {
        Kind::Test => "Test script",
        Kind::Procedure => "Procedure",
        Kind::Sheet => "Runsheet",
    }
}

/// Everything about one run.
pub fn item(item: &Item) -> String {
    let requirements = if item.requirements.is_empty() { "none named".into() } else { item.requirements.join(", ") };
    let end = if item.has_ended { "Took" } else { "Last sign after" };
    let by = if item.by.is_empty() { "not recorded" } else { &item.by };
    let mut page = format!(
        "<section class=\"run\" id=\"run-{number}\">\n<header><div><p class=\"kind\">{kind} · number {number}</p>\
         <h3>{title}</h3></div>{badge}</header>\n<dl class=\"facts\">\
         <div><dt>Where</dt><dd class=\"mono\">{place}</dd></div>\
         <div><dt>Requirement</dt><dd>{requirements}</dd></div>\
         <div><dt>Started</dt><dd>{started} UTC</dd></div>\
         <div><dt>{end}</dt><dd>{took}</dd></div>\
         <div><dt>Started by</dt><dd>{by}</dd></div></dl>\n",
        number = item.number,
        kind = kind(item.kind),
        title = plain(&item.title),
        badge = badge(item.standing, &item.result),
        place = plain(&item.place),
        requirements = plain(&requirements),
        started = moment(firstbeep_link::record::seconds(item.from)),
        took = duration(item.from, item.until),
        by = plain(by),
    );
    if !item.why.is_empty() {
        page += &format!("<p class=\"why\">{}</p>\n", plain(&item.why));
    }
    if !item.remarks.is_empty() {
        page += &format!("<div class=\"remarks\"><h4>What weakens this</h4>{}</div>\n", list("", &item.remarks));
    }
    page += &steps(item);
    if !item.sent.is_empty() {
        page += &commands(&item.sent);
    }
    if !item.notes.is_empty() {
        let notes: Vec<String> = item.notes.iter().map(|(t, text)| format!("{} {text}", format::clock(*t))).collect();
        page += &format!("<h4>Notes written meanwhile</h4>{}", list("notes", &notes));
    }
    page + "</section>\n"
}

fn steps(item: &Item) -> String {
    if item.steps.is_empty() {
        return "<p class=\"none\">It left no steps.</p>\n".into();
    }
    // A procedure has steps, the others have lines in a file.
    let line = if item.kind == Kind::Procedure { "Step" } else { "Line" };
    let rows: String = item.steps.iter().map(step).collect();
    format!(
        "<h4>Steps</h4>\n<table class=\"steps\"><thead><tr><th class=\"time\">Time, UTC</th><th class=\"n\">{line}</th>\
         <th class=\"mark\">Result</th><th>What was done, and what came of it</th></tr></thead>\n\
         <tbody>{rows}</tbody></table>\n"
    )
}

fn step(step: &Step) -> String {
    let (class, mark) = match step.mark {
        StepMark::Ok => ("good", "✓ OK"),
        StepMark::Wrong => ("bad", "✗ Wrong"),
        StepMark::Skipped => ("open", "Skipped"),
        StepMark::NotDone => ("not", "Not done"),
        StepMark::Plain => ("", ""),
    };
    let note = if step.note.is_empty() { String::new() } else { format!("<small>{}</small>", plain(&step.note)) };
    format!(
        "<tr class=\"{class}\"><td class=\"time\">{}</td><td class=\"n\">{}</td><td class=\"mark\">{mark}</td>\
         <td>{}{note}</td></tr>\n",
        step.t.map_or(String::new(), format::clock_ms),
        step.line.map_or(String::new(), |line| line.to_string()),
        plain(&step.text),
    )
}

fn commands(all: &[Sent]) -> String {
    let row = |sent: &Sent| {
        let by = if sent.by.is_empty() { "sender not recorded".into() } else { format!("by {}", sent.by) };
        format!(
            "<tr><td class=\"time\">{}</td><td class=\"n\">{}</td><td><b class=\"mono\">{}</b>\
             <small class=\"mono\">{}</small></td><td>{}<small>{}</small></td></tr>\n",
            format::clock_ms(sent.t),
            sent.count.map_or(String::new(), |count| count.to_string()),
            plain(&sent.text),
            format::hex(&sent.bytes),
            plain(&sent.outcome),
            plain(&by),
        )
    };
    let rows: String = all.iter().map(row).collect();
    format!(
        "<h4>{} sent during it</h4>\n<table class=\"sent\"><thead><tr><th class=\"time\">Time, UTC</th>\
         <th class=\"n\">Count</th><th>Command and its bytes</th>\
         <th class=\"outcome\">What came of it, and who sent it</th></tr></thead>\n<tbody>{rows}</tbody></table>\n",
        many(all.len() as u64, "command")
    )
}
