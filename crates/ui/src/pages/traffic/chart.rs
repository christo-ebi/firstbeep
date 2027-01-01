use firstbeep_core::format;
use firstbeep_core::mission::{App, Subsystem, packets};
use firstbeep_core::traffic::{MessageTraffic, Stream, TrafficView, rate_text};
use leptos::prelude::*;

use super::time::{Drag, TimeButtons};
use super::{Filters, subsystem_colour};
use crate::state::{Topic, use_ctx};

/// What one colour of the chart stands for. Follows the filter: all subsystems, then
/// the apps of one subsystem, then the messages of one app.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Subsystem(Subsystem),
    App(App),
    Message(Stream),
    /// Apps that the mission file does not have.
    Foreign,
    /// Everything that has no place of its own.
    Rest,
}

impl Layer {
    fn name(self) -> String {
        match self {
            Layer::Subsystem(subsystem) => subsystem.name.into(),
            Layer::App(app) => app.name.into(),
            Layer::Message(Stream::Message(key)) => packets().label(&key),
            Layer::Foreign => "Not in mission file".into(),
            Layer::Message(_) | Layer::Rest => "Other".into(),
        }
    }
}

/// Most colours that can be told apart.
const MAX_LAYERS: usize = 8;

#[derive(Clone, PartialEq)]
struct Series {
    name: String,
    /// Number of the colour, or none for the rest.
    colour: Option<usize>,
    /// Bits per second in each bar.
    rates: Vec<f64>,
}

#[derive(Clone, PartialEq, Default)]
struct Stack {
    /// Start of each bar.
    times: Vec<f64>,
    seconds: f64,
    series: Vec<Series>,
}

/// A command that was sent: when, and what.
type Sent = (f64, String);

/// Most commands that are listed for one bar.
const MOST_LISTED: usize = 3;

impl Stack {
    /// The commands that were sent during each bar.
    fn sort_in(&self, commands: &[Sent]) -> Vec<Vec<Sent>> {
        let during = |start: &f64| {
            let is_during = |(t, _): &&Sent| *t >= *start && *t < start + self.seconds;
            commands.iter().filter(is_during).cloned().collect()
        };
        self.times.iter().map(during).collect()
    }

    fn total(&self, bar: usize) -> f64 {
        self.series.iter().filter_map(|s| s.rates.get(bar)).sum()
    }
}

fn layer_of(message: &MessageTraffic, filters: Filters) -> Layer {
    let scope = filters.scope.get();
    let shows_messages = scope.app.is_some() || scope.subsystem.is_some_and(|subsystem| !subsystem.has_several_apps());
    match message.app {
        Some(_) if shows_messages => Layer::Message(message.stream),
        Some(app) if scope.subsystem.is_some() => Layer::App(app),
        Some(app) => Layer::Subsystem(app.subsystem),
        None if matches!(message.stream, Stream::Foreign(..)) => Layer::Foreign,
        None => Layer::Rest,
    }
}

fn stack(view: &TrafficView, filters: Filters, messages: &[&MessageTraffic]) -> Stack {
    let (times, seconds) = view.bars();
    let mut layers: Vec<(Layer, Vec<f64>)> = vec![];
    for message in messages {
        let layer = layer_of(message, filters);
        let rates = times.iter().map(|t| view.bar_rate(message, *t));
        match layers.iter_mut().find(|(other, _)| *other == layer) {
            Some((_, sum)) => sum.iter_mut().zip(rates).for_each(|(sum, rate)| *sum += rate),
            None => layers.push((layer, rates.collect())),
        }
    }
    // A colour belongs to a subsystem, app or message, and does not depend on how
    // busy it is.
    let order = |layer: &Layer| match layer {
        Layer::Subsystem(subsystem) => (0, subsystem_colour(*subsystem), None),
        Layer::App(app) => (0, App::all().position(|a| a == *app).unwrap_or(0), None),
        Layer::Message(stream) => (0, 0, Some(*stream)),
        Layer::Foreign => (1, 0, None),
        Layer::Rest => (2, 0, None),
    };
    layers.sort_by_key(|(layer, _)| order(layer));
    let mut series: Vec<Series> = vec![];
    for (place, (layer, rates)) in layers.into_iter().enumerate() {
        let colour = match layer {
            Layer::Subsystem(subsystem) => Some(subsystem_colour(subsystem)),
            Layer::Foreign | Layer::Rest => None,
            _ => Some(place),
        };
        // Grey is for the rest alone, so nothing else may look like it.
        let colour = colour.filter(|number| *number < MAX_LAYERS);
        // Everything without a colour is one grey layer.
        match series.last_mut().filter(|last| last.colour.is_none() && colour.is_none()) {
            Some(rest) => {
                rest.name = Layer::Rest.name();
                rest.rates.iter_mut().zip(rates).for_each(|(sum, rate)| *sum += rate);
            }
            None => series.push(Series { name: layer.name(), colour, rates }),
        }
    }
    Stack { times, seconds, series }
}

fn colour_class(colour: Option<usize>) -> String {
    colour.map_or("rest".into(), |c| format!("s{c}"))
}

/// Rates over time, stacked, with the commands that were sent.
#[component]
pub fn TrafficChart(filters: Filters) -> impl IntoView {
    let ctx = use_ctx();
    let data = ctx.memo(Topic::Values, move |ground| {
        let view = filters.view(ground);
        let keep = filters.keeps();
        let messages: Vec<&MessageTraffic> = ground.traffic.messages().filter(|m| keep(m)).collect();
        stack(&view, filters, &messages)
    });
    // To any subsystem: they often explain a change.
    let commands = ctx.memo(Topic::Activity, |ground| {
        ground.commands.iter().filter(|c| c.left_the_ground()).map(|c| (c.t, c.text.clone())).collect::<Vec<_>>()
    });
    let sent = Memo::new(move |_| data.with(|d| commands.with(|all| d.sort_in(all))));
    let hovered = RwSignal::new(None::<usize>);
    let highest =
        Memo::new(move |_| data.with(|d| round_up((0..d.times.len()).map(|bar| d.total(bar)).fold(0.0, f64::max))));
    let bars = move || {
        let highest = highest.get();
        data.with(|d| (0..d.times.len()).map(|bar| bar_view(d, bar, highest, hovered)).collect_view())
    };
    let grid = move || {
        let line = |part: f64| {
            let label = rate_text(highest.get() * part);
            view! { <i style=format!("bottom:{:.1}%", part * 100.0)><span class="num">{label}</span></i> }
        };
        [0.25, 0.5, 0.75, 1.0].map(line).into_iter().collect_view()
    };
    let times = move || {
        data.with(|d| {
            let count = d.times.len();
            let shown = [0, count / 3, count * 2 / 3];
            let label = |bar: usize| {
                let time = d.times.get(bar).map(|t| format::hhmm(*t))?;
                let left = bar as f64 / count.max(1) as f64 * 100.0;
                Some(view! { <span style=format!("left:{left:.1}%")>{time}</span> })
            };
            shown.into_iter().filter_map(label).collect_view()
        })
    };
    let legend = move || {
        let item = |s: &Series| {
            view! { <span><i class=format!("sw layer {}", colour_class(s.colour))></i>{s.name.clone()}</span> }
        };
        data.with(|d| d.series.iter().map(item).collect_view())
    };
    let drag = Drag::new(filters);
    let tip = move || {
        let bar = hovered.get().filter(|_| !drag.is_on.get())?;
        data.with(|d| sent.with(|sent| tip_view(d, bar, sent.get(bar).map_or(&[], Vec::as_slice))))
    };
    let nothing = move || data.with(|d| d.times.is_empty() || d.series.is_empty());
    view! {
        <section class="card traffic-chart" aria-label="Rate over time">
            <header><h2>"Rate over time"</h2><TimeButtons filters=filters/></header>
            <Show
                when=move || !nothing()
                fallback=|| view! { <p class="empty">"Nothing was sent in this time."</p> }
            >
                <div
                    class="bars-hand"
                    class:dragging=drag.is_on
                    on:pointerdown=move |e| drag.down(&e)
                    on:pointermove=move |e| drag.moved(&e)
                    on:pointerup=move |_| drag.up()
                    on:pointercancel=move |_| drag.up()
                    on:pointerleave=move |_| hovered.set(None)
                    on:wheel=move |e| drag.wheel(&e)
                >
                    <div class="bars-plot">
                        <div class="bars-grid" aria-hidden="true">{grid}</div>
                        <div class="bars-area">{bars}</div>
                        {tip}
                    </div>
                    <SentRow sent=sent hovered=hovered/>
                </div>
                <div class="bars-times num" aria-hidden="true">{times}</div>
                <p class="legend">{legend}</p>
            </Show>
        </section>
    }
}

/// Under each bar, how many commands were sent during it.
#[component]
fn SentRow(sent: Memo<Vec<Vec<Sent>>>, hovered: RwSignal<Option<usize>>) -> impl IntoView {
    let counts = Memo::new(move |_| sent.with(|sent| sent.iter().map(Vec::len).collect::<Vec<_>>()));
    let cell = move |(bar, count): (usize, usize)| {
        view! {
            <div
                class="sent-slot"
                class:on=move || hovered.get() == Some(bar)
                on:pointerenter=move |_| hovered.set(Some(bar))
            >
                {(count > 0).then(|| view! { <i aria-label=counted(count)><span class="num">{count}</span></i> })}
            </div>
        }
    };
    view! {
        <div class="sent-row">
            <span>"Commands"</span>
            <div>{move || counts.get().into_iter().enumerate().map(cell).collect_view()}</div>
        </div>
    }
}

fn counted(count: usize) -> String {
    if count == 1 { "1 command".into() } else { format!("{count} commands") }
}

fn bar_view(stack: &Stack, bar: usize, highest: f64, hovered: RwSignal<Option<usize>>) -> impl IntoView + use<> {
    let part = |s: &Series| {
        let rate = s.rates.get(bar).copied().unwrap_or(0.0);
        let height = rate / highest * 100.0;
        (rate > 0.0).then(|| {
            view! { <i class=format!("layer {}", colour_class(s.colour)) style=format!("height:{height:.2}%")></i> }
        })
    };
    // The first series is at the foot.
    let parts = stack.series.iter().rev().map(part).collect_view();
    view! {
        <div
            class="bar-slot"
            class:on=move || hovered.get() == Some(bar)
            on:pointerenter=move |_| hovered.set(Some(bar))
        >
            {parts}
        </div>
    }
}

fn tip_view(stack: &Stack, bar: usize, sent: &[Sent]) -> Option<impl IntoView + use<>> {
    let t = *stack.times.get(bar)?;
    let row = |s: &Series| {
        let rate = s.rates.get(bar).copied().filter(|r| *r > 0.0)?;
        Some(view! {
            <div>
                <dt><i class=format!("sw layer {}", colour_class(s.colour))></i>{s.name.clone()}</dt>
                <dd>{rate_text(rate)}</dd>
            </div>
        })
    };
    let rows = stack.series.iter().rev().filter_map(row).collect_view();
    let middle = (bar as f64 + 0.5) / stack.times.len() as f64;
    // The labels of the axis take 5.5rem on the left. Next to the bar, not on it.
    let (side, far, axis) = if middle > 0.5 { ("right", 1.0 - middle, 0.0) } else { ("left", middle, 5.5) };
    // 18rem is its greatest width, so it never sticks out, also on a phone.
    let style = format!("{side}:clamp(0px, {axis}rem + (100% - 5.5rem) * {far:.3} + 1.25rem, max(0px, 100% - 18rem))");
    let title = format!("{} UTC, {}", format::clock(t), format::span(stack.seconds));
    Some(view! {
        <div class="tip" style=style>
            <header>{title}</header>
            <dl><div><dt><b>"Total"</b></dt><dd><b>{rate_text(stack.total(bar))}</b></dd></div>{rows}</dl>
            {(!sent.is_empty()).then(|| sent_view(sent))}
        </div>
    })
}

fn sent_view(sent: &[Sent]) -> impl IntoView + use<> {
    let line =
        |(t, text): &Sent| view! { <li><span class="num">{format::clock(*t)}</span><span>{text.clone()}</span></li> };
    let more = sent.len().saturating_sub(MOST_LISTED);
    view! {
        <ul class="sent-list">
            <li><b>{counted(sent.len())}</b></li>
            {sent.iter().take(MOST_LISTED).map(line).collect_view()}
            {(more > 0).then(|| view! { <li>{format!("and {more} more")}</li> })}
        </ul>
    }
}

/// A round number at or above, for the top of the axis.
fn round_up(rate: f64) -> f64 {
    if rate <= 0.0 {
        return 1.0;
    }
    let magnitude = 10f64.powf(rate.log10().floor());
    let steps = [1.0, 1.2, 1.6, 2.0, 2.4, 3.2, 4.0, 6.0, 8.0, 10.0];
    steps.into_iter().map(|s| s * magnitude).find(|top| *top >= rate).unwrap_or(rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_ends_at_a_round_number_above_the_data() {
        assert_eq!([0.0, 950.0, 6_100.0, 16_000.0].map(round_up), [1.0, 1000.0, 8000.0, 16_000.0]);
    }

    #[test]
    fn each_command_belongs_to_one_bar_or_to_none() {
        let stack = Stack { times: vec![100.0, 110.0], seconds: 10.0, series: vec![] };
        let commands = [99.9, 100.0, 109.9, 110.0, 120.0].map(|t| (t, String::new()));
        let counts: Vec<_> = stack.sort_in(&commands).iter().map(Vec::len).collect();
        assert_eq!(counts, [2, 1]);
        assert_eq!([1, 2].map(counted), ["1 command", "2 commands"]);
    }
}
