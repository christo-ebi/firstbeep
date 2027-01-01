//! The page as a whole. It is one file that needs nothing else: no script, no
//! picture and no other address, so it looks the same in many years.

use firstbeep_link::record::seconds;

use super::parts::{badge, duration, item, kind, list, moment, plain};
use super::requirements::{self, Requirement};
use super::run::Item;
use super::{Report, proves_completion};
use crate::packet_counts::many;

const STYLE: &str = include_str!("page.css");
/// Nothing in the page may run or load anything, also where it is opened as a file.
const POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'";

pub fn write(report: &Report) -> String {
    let about = match (&report.items[..], report.title.is_empty()) {
        ([only], _) if report.is_single => &only.title,
        (_, false) => &report.title,
        _ => &report.recording,
    };
    let title = plain(about);
    let mut page = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>Test report: {title}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n<main>\n\
         <header class=\"head\"><p class=\"kind\">Test report · {mission}</p><h1>{title}</h1>\
         <p class=\"overall\">{badge}{remarks}</p></header>\n",
        mission = plain(report.mission),
        badge = badge(report.standing(), &report.headline()),
        remarks = with_remarks(&report.items),
    );
    page += &facts(report);
    if !report.remarks.is_empty() {
        page += &format!(
            "<section class=\"remarks\"><h2>What to know about the evidence</h2>{}</section>\n",
            list("", &report.remarks)
        );
    }
    if !report.is_single && !report.items.is_empty() {
        page += &summary(&report.items);
    }
    let judged = requirements::judge(&report.items);
    if !judged.is_empty() {
        page += &requirements_table(&judged, &report.items);
    }
    if report.items.is_empty() {
        page += "<p class=\"none\">There are no test scripts, procedures or runsheets in this recording.</p>\n";
    } else {
        page += "<h2 class=\"details\">In detail</h2>\n";
        page.extend(report.items.iter().map(item));
    }
    page += &meaning();
    page + "</main>\n</body>\n</html>\n"
}

/// Nobody should see a good result without hearing that something weakens it.
fn with_remarks(items: &[Item]) -> String {
    match items.iter().filter(|item| !item.remarks.is_empty()).count() {
        0 => String::new(),
        _ if items.len() == 1 => "<small>with remarks that weaken it, see below</small>".into(),
        count => format!("<small>{count} of {} with remarks that weaken them, see below</small>", items.len()),
    }
}

fn facts(report: &Report) -> String {
    let (from, to) = report.period;
    let title = if report.title.is_empty() { "not named".into() } else { report.title.clone() };
    let rows = [
        ("Mission", format!("{}, {}", report.mission, report.standard), ""),
        ("Recording", title, ""),
        ("File", report.recording.clone(), "mono"),
        ("Recorded", format!("{} to {} UTC", moment(from), moment(to)), ""),
        ("Report made", format!("{} UTC, by FirstBeep {}", moment(report.made), env!("CARGO_PKG_VERSION")), ""),
        ("SHA-256 of the kept mission file", report.mission_sum.clone(), "mono"),
        ("SHA-256 of the recording", report.recording_sum.clone(), "mono"),
    ];
    let row = |(name, value, class): &(&str, String, &str)| {
        format!("<div><dt>{name}</dt><dd class=\"{class}\">{}</dd></div>\n", plain(value))
    };
    format!("<dl class=\"about\">\n{}</dl>\n", rows.iter().map(row).collect::<String>())
}

fn summary(items: &[Item]) -> String {
    let row = |item: &Item| {
        let remarks = match item.remarks.len() {
            0 => String::new(),
            count => format!("<small>{}</small>", many(count as u64, "remark")),
        };
        format!(
            "<tr><td><a href=\"#run-{number}\">{title}</a><small>{kind} · number {number}</small></td>\
             <td class=\"names\">{names}</td>\
             <td>{badge}{remarks}</td><td class=\"start\">{start}</td><td class=\"n\">{took}</td></tr>\n",
            number = item.number,
            title = plain(&item.title),
            kind = kind(item.kind),
            names = item.requirements.iter().map(|name| plain(name)).collect::<Vec<_>>().join("<br>"),
            badge = badge(item.standing, &item.result),
            start = moment(seconds(item.from)),
            took = if item.has_ended { duration(item.from, item.until) } else { "no end".into() },
        )
    };
    format!(
        "<section><h2>Summary</h2>\n<table class=\"summary\"><thead><tr><th>Test</th><th>Requirement</th>\
         <th>Result</th><th class=\"start\">Started, UTC</th><th class=\"n\">Took</th></tr></thead>\n\
         <tbody>{}</tbody></table></section>\n",
        items.iter().map(row).collect::<String>()
    )
}

fn requirements_table(judged: &[Requirement], items: &[Item]) -> String {
    let run =
        |item: &&Item| format!("<li><a href=\"#run-{0}\">Number {0}</a>: {1}</li>", item.number, plain(&item.result));
    let row = |requirement: &Requirement| {
        let history = if requirement.has_history() { "<small>not at the first try</small>" } else { "" };
        format!(
            "<tr><td class=\"mono\">{}</td><td>{}{history}</td><td><ul class=\"runs\">{}</ul></td></tr>\n",
            plain(requirement.name),
            badge(requirement.standing, requirement.label()),
            requirement.runs.iter().map(run).collect::<String>()
        )
    };
    let without = items.iter().filter(|item| item.requirements.is_empty()).count() as u64;
    let rest = match without {
        0 => String::new(),
        1 => "<p class=\"fine\">1 run names no requirement.</p>".into(),
        _ => format!("<p class=\"fine\">{without} runs name no requirement.</p>"),
    };
    format!(
        "<section><h2>Requirements</h2>\n<table class=\"requirements\"><thead><tr><th>Requirement</th><th>Result</th>\
         <th>Shown by</th></tr></thead>\n<tbody>{}</tbody></table>\n\
         <p class=\"fine\">Verified means that every test of the requirement in this report passed when it was run \
         last. It does not say whether these tests are enough.</p>{rest}</section>\n",
        judged.iter().map(row).collect::<String>()
    )
}

fn meaning() -> String {
    let completion = if proves_completion() {
        "“Completed” beside a command means that the spacecraft reported so."
    } else {
        "“Accepted” beside a command means that the spacecraft took it, not that it was carried out."
    };
    format!(
        "<footer><h2>What the results mean</h2>\n<dl class=\"meaning\">\
         <div><dt>Passed, Completed</dt><dd>It ran to its end, and every step was as expected.</dd></div>\
         <div><dt>Failed</dt><dd>A step was not as expected.</dd></div>\
         <div><dt>Stopped</dt><dd>A person or the ground system ended it early.</dd></div>\
         <div><dt>Script mistake, Interrupted</dt><dd>The test or the ground system failed. \
         It says nothing about the spacecraft.</dd></div>\
         <div><dt>Not finished</dt><dd>The recording has no end of it.</dd></div>\
         <div><dt>Done in part, Lines skipped</dt><dd>Not every line of the runsheet was carried out.</dd></div>\
         </dl>\n<p class=\"fine\">{completion} The number of a run is that of its first record. All times are UTC, \
         by the clock of the computer that recorded.</p></footer>\n"
    )
}
