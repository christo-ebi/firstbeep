use firstbeep_cards::{Drawing, Label, Place, Shape, Style, Tone};
use leptos::prelude::*;

/// Name of a tone in the stylesheet.
pub fn tone_class(tone: Tone) -> &'static str {
    const LINES: [&str; 6] = ["t-0", "t-1", "t-2", "t-3", "t-4", "t-5"];
    match tone {
        Tone::Ok => "t-ok",
        Tone::Warning => "t-warn",
        Tone::Alarm => "t-alarm",
        Tone::Stale => "t-stale",
        Tone::Damaged => "t-damaged",
        Tone::Line(i) => LINES.get(i % LINES.len()).copied().unwrap_or("t-0"),
        Tone::Ink => "t-ink",
        Tone::Quiet => "t-quiet",
        Tone::Grid => "t-grid",
    }
}

fn style_class(style: Style) -> &'static str {
    match style {
        Style::Line => "s-line",
        Style::Thin => "s-thin",
        Style::Dashed => "s-dashed",
        Style::Dotted => "s-dotted",
        Style::Dots => "s-dots",
        Style::BigDot => "s-dot",
        Style::Fill => "s-fill",
        Style::Shade => "s-shade",
        Style::Bar => "s-bar",
    }
}

fn shape(shape: &Shape) -> impl IntoView + use<> {
    let class = format!("{} {}", tone_class(shape.tone), style_class(shape.style));
    view! { <path class=class d=shape.path.clone() vector-effect="non-scaling-stroke"></path> }
}

fn label(label: &Label) -> impl IntoView + use<> {
    let class = match label.place {
        Place::Right => "right",
        Place::Below => "below",
        Place::Tag => "tag",
        Place::Start => "start",
        Place::End => "end",
    };
    view! { <span class=class style=format!("left:{}%;top:{}%", label.x, label.y)>{label.text.clone()}</span> }
}

/// A drawing in the size of its place. Lines keep their width, and labels their
/// letters, however it is stretched.
pub fn drawing(drawing: &Drawing) -> impl IntoView + use<> {
    let has = |place| drawing.labels.iter().any(|label| label.place == place);
    let class = match (has(Place::Right), has(Place::Below)) {
        (true, true) => "sketch has-right has-below",
        (true, false) => "sketch has-right",
        (false, true) => "sketch has-below",
        (false, false) => "sketch",
    };
    view! {
        <div class=class>
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                {drawing.shapes.iter().map(shape).collect_view()}
            </svg>
            {drawing.labels.iter().map(label).collect_view()}
        </div>
    }
}
