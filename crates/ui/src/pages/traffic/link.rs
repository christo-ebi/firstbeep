use firstbeep_core::traffic::{Coding, LinkBudget, LinkProfile, PlanTotals, rate_text, size_text};
use leptos::prelude::*;

use crate::components::{Choice, Help, icon};
use crate::state::use_ctx;

/// Load from which there is little room for anything unexpected.
const HIGH_LOAD: f64 = 0.8;

/// A number of the profile that can be edited.
struct Field {
    label: &'static str,
    unit: &'static str,
    get: fn(&LinkProfile) -> f64,
    set: fn(&mut LinkProfile, f64),
}

const FIELDS: [Field; 5] = [
    Field {
        label: "Channel rate",
        unit: "kbit/s",
        get: |p| p.channel_rate / 1e3,
        set: |p, v| p.channel_rate = v * 1e3,
    },
    Field {
        label: "Frame length",
        unit: "bytes",
        get: |p| f64::from(p.frame_length),
        set: |p, v| p.frame_length = v as u32,
    },
    Field {
        label: "End of frame (CRC, control field)",
        unit: "bytes",
        get: |p| f64::from(p.frame_trailer),
        set: |p, v| p.frame_trailer = v as u32,
    },
    Field { label: "Contact per pass", unit: "min", get: |p| p.pass_minutes, set: |p, v| p.pass_minutes = v },
    Field { label: "Passes per day", unit: "", get: |p| p.passes_per_day, set: |p, v| p.passes_per_day = v },
];

/// The radio link that a plan has to fit on. Off until the user wants it.
#[component]
pub fn LinkCard(planned: Memo<PlanTotals>) -> impl IntoView {
    let link = use_ctx().traffic.link;
    let choice = move |preset: Option<LinkProfile>, label: &'static str| {
        let is_on = Signal::derive(move || link.get().map(|l| l.name) == preset.map(|p| p.name));
        view! { <Choice is_on=is_on on_choose=move || link.set(preset)>{label}</Choice> }
    };
    let presets = LinkProfile::PRESETS.map(|preset| choice(Some(preset), preset.name));
    // Editing a number must not build the fields again.
    let is_chosen = Memo::new(move |_| link.with(Option::is_some));
    view! {
        <section class="card link-card">
            <h2>
                "Radio link "
                <Help id="help-link" title="From packets to the radio link">
                    <p>
                        "Packets travel in transfer frames of a fixed length. Error correction and a sync marker are \
                        added to each frame, and unused space is filled up. So only a part of the channel rate is \
                        left for packets."
                    </p>
                    <p>
                        "The presets are examples. Enter the numbers of your own link. Reed-Solomon adds 32 check \
                        bytes for every 223, and the convolutional code sends every bit twice."
                    </p>
                </Help>
            </h2>
            <div class="pills" role="group" aria-label="Link">
                {choice(None, "Packets only")}{presets.into_iter().collect_view()}
            </div>
            <Show when=move || is_chosen.get()>
                <LinkFields link=link/>
                <Budget link=link planned=planned/>
            </Show>
        </section>
    }
}

#[component]
fn LinkFields(link: RwSignal<Option<LinkProfile>>) -> impl IntoView {
    let field = move |field: Field| {
        let Field { label, unit, get, set } = field;
        let value = move || link.with(|l| l.as_ref().map(get)).unwrap_or_default();
        let change = move |e| {
            if let Ok(number) = event_target_value(&e).trim().parse::<f64>()
                && number.is_finite()
                && number >= 0.0
            {
                link.update(|l| {
                    if let Some(profile) = l {
                        set(profile, number);
                    }
                });
            }
        };
        view! {
            <label class="link-field">
                <span>{label}</span>
                <span class="num-in narrow">
                    <input
                        type="text"
                        inputmode="decimal"
                        prop:value=move || value().to_string()
                        on:change=change
                    />
                    {(!unit.is_empty()).then(|| view! { <em>{unit}</em> })}
                </span>
            </label>
        }
    };
    let coding = move |to: Coding| {
        let is_on = Signal::derive(move || link.with(|l| l.is_some_and(|l| l.coding == to)));
        let choose = move || link.update(|l| l.iter_mut().for_each(|l| l.coding = to));
        view! { <Choice is_on=is_on on_choose=choose>{to.label()}</Choice> }
    };
    view! {
        <div class="link-fields">{FIELDS.map(field).into_iter().collect_view()}</div>
        <fieldset class="arg">
            <legend>"Coding"</legend>
            <div class="pills">{Coding::ALL.map(coding).into_iter().collect_view()}</div>
        </fieldset>
    }
}

/// Whether the plan fits.
#[component]
fn Budget(link: RwSignal<Option<LinkProfile>>, planned: Memo<PlanTotals>) -> impl IntoView {
    move || {
        let profile = link.get()?;
        if !profile.is_valid() {
            let text = "These numbers do not fit together. Check the frame length, the rate and the passes.";
            return Some(view! { <p class="banner">{icon("warn")}{text}</p> }.into_any());
        }
        let totals = planned.get();
        let budget = profile.budget(totals.downlink, totals.stored_per_day);
        let share = budget.capacity / profile.channel_rate * 100.0;
        let row = |label: &'static str, value: String| {
            view! { <div class="kv"><span>{label}</span><b class="num">{value}</b></div> }
        };
        Some(
            view! {
                {load_view(&budget)}
                {row("Left for packets", format!("{}, {share:.0}%", rate_text(budget.capacity)))}
                {row("Live telemetry with frames and coding", rate_text(budget.on_channel))}
                {row("Spare", rate_text(budget.spare))}
                {row("Stored data that fits in one pass", size_text(budget.stored_per_pass))}
                {storage_note(&budget, profile.passes_per_day, totals.stored_per_day)}
            }
            .into_any(),
        )
    }
}

fn load_view(budget: &LinkBudget) -> impl IntoView + use<> {
    let (class, verdict) = match budget.load {
        load if load > 1.0 => ("alarm", "Does not fit"),
        load if load > HIGH_LOAD => ("warn", "Little room left"),
        _ => ("ok", "Fits"),
    };
    let width = (budget.load * 100.0).min(100.0);
    view! {
        <p class="figure">
            <span class="muted">"Load during contact"</span>
            <strong class="num">{percent(budget.load)}</strong>
            <span class=format!("{class}-text")>{icon(class)}{verdict}</span>
        </p>
        <span class=format!("bar {class}")><i style=format!("transform:scaleX({:.4})", width / 100.0)></i></span>
    }
}

/// Small loads need more digits.
fn percent(load: f64) -> String {
    let percent = load * 100.0;
    if percent < 1.0 { format!("{percent:.2}%") } else { format!("{percent:.0}%") }
}

fn storage_note(budget: &LinkBudget, passes: f64, stored: f64) -> impl IntoView + use<> {
    let (class, text) = match budget.passes_needed {
        Some(0.0) => ("muted", "Nothing is stored on board.".to_string()),
        Some(needed) if needed <= passes => {
            let share = needed / passes.max(1e-9) * 100.0;
            ("muted", format!("A day's storage comes down in {needed:.2} passes, {share:.0}% of those in a day."))
        }
        Some(needed) => {
            let left = stored - passes * budget.stored_per_pass;
            let text = format!(
                "A day's storage would need {needed:.1} passes, more than there are. {} more pile up every day.",
                size_text(left)
            );
            ("alarm-text", text)
        }
        None => ("alarm-text", "No capacity is left to bring down stored data.".to_string()),
    };
    view! { <p class=class>{text}</p> }
}
