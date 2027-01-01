use firstbeep_core::mission::Health;
use firstbeep_core::proto::Severity;
use web_sys::HtmlCanvasElement;

use crate::browser;
use crate::state::series::MAX_LINES;

/// Colours and sizes of the theme, read from the stylesheet.
#[derive(Default, Clone)]
pub struct Theme {
    ok: String,
    warn: String,
    pub alarm: String,
    pub ink: String,
    pub ink2: String,
    pub ink3: String,
    pub grid: String,
    pub card: String,
    pub raise: String,
    pub damaged: String,
    pub font: String,
    lines: Vec<String>,
    /// Space that the toolbar covers at the top, in pixels.
    pub inset: f64,
    /// Text size in pixels. Most distances are given in it.
    pub em: f64,
}

impl Theme {
    pub fn read(canvas: &HtmlCanvasElement) -> Theme {
        let value = |name: &str| browser::style_of(canvas, name);
        let number = |text: &str, unit: &str, usual| text.trim_end_matches(unit).parse().unwrap_or(usual);
        let rem = root_text_size();
        Theme {
            ok: value("--ok"),
            warn: value("--warn"),
            alarm: value("--alarm"),
            ink: value("--ink"),
            ink2: value("--ink-2"),
            ink3: value("--ink-3"),
            grid: value("--grid"),
            card: value("--card"),
            raise: value("--raise"),
            damaged: value("--damaged"),
            font: value("--font"),
            lines: (0..MAX_LINES).map(|i| value(&format!("--s{i}"))).collect(),
            inset: number(&value("--inset"), "rem", 0.0) * rem,
            em: rem * number(&value("--fs"), "", 1.0),
        }
    }

    pub fn health(&self, health: Health) -> &str {
        match health {
            Health::Warning => &self.warn,
            Health::Alarm => &self.alarm,
            Health::Nominal | Health::Stale => &self.ok,
        }
    }

    pub fn received(&self) -> &str {
        &self.ok
    }

    pub fn severity(&self, severity: Severity) -> &str {
        match severity {
            Severity::High => &self.alarm,
            Severity::Medium => &self.warn,
            Severity::Low => &self.ink2,
            Severity::Info => &self.ink3,
        }
    }

    pub fn line(&self, colour: u8) -> &str {
        self.lines.get(usize::from(colour)).unwrap_or(&self.ink)
    }
}

/// Size of 1rem in pixels, which is the interface scale.
fn root_text_size() -> f64 {
    let size = leptos::prelude::document().document_element().map(|root| browser::style_of(&root, "font-size"));
    size.and_then(|s| s.trim_end_matches("px").parse().ok()).unwrap_or(16.0)
}
