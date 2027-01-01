use firstbeep_core::format;
use firstbeep_core::language::{CommandRequest, When};
use firstbeep_core::mission::messages::{address, command_key, stage_report_name};
use firstbeep_core::mission::{ArgDef, ArgKind, Command, Origin, capabilities, packets};
use firstbeep_core::proto::{Ack, Stage};
use firstbeep_core::wire;
use leptos::prelude::*;

use crate::command_box::release_text;
use crate::components::{Choice, Help, SendButton, TickRow, ViewOnlyNote, icon};
use crate::state::{Topic, use_ctx};

/// What the user has filled in.
#[derive(Clone, Copy)]
struct FormState {
    command: Command,
    /// One value per argument.
    values: StoredValue<Vec<RwSignal<String>>>,
    ack: RwSignal<Ack>,
    is_timed: RwSignal<bool>,
    release: RwSignal<String>,
}

impl FormState {
    fn new(command: Command) -> FormState {
        let values = command.args.iter().map(|arg| RwSignal::new(arg.default.to_string()));
        FormState {
            command,
            values: StoredValue::new(values.collect()),
            ack: RwSignal::new(Ack::ALL),
            is_timed: RwSignal::new(false),
            release: RwSignal::new("+10m".into()),
        }
    }

    /// The request, or the first thing that is wrong.
    fn request(self) -> Result<CommandRequest, String> {
        let values: Vec<String> = self.values.with_value(|values| values.iter().map(|v| v.get()).collect());
        let checked = self.command.args.iter().zip(&values).map(|(arg, value)| arg.check(value.trim()));
        let mut request = CommandRequest::new(self.command, checked.collect::<Result<_, _>>()?);
        request.ack = self.ack.get();
        if self.is_timed.get() {
            let example = "Type a time, such as +10m, 12:30:00 or 2026-12-31T12:30:00";
            request.at = Some(When::read(self.release.get().trim()).ok_or(example)?);
        }
        Ok(request)
    }
}

#[component]
pub fn CommandForm(command: Command) -> impl IntoView {
    let ctx = use_ctx();
    let form = FormState::new(command);
    let request = Memo::new(move |_| form.request());
    // The packet, or why it cannot be sent right now.
    let packet = Memo::new(move |_| {
        let request = request.get()?;
        let now = if request.at.is_some() { ctx.now.get() } else { 0.0 };
        let count = ctx.read(Topic::Activity, |ground| ground.commands.next_count());
        wire::encode_for_link(&request, count, now)
    });
    let can = capabilities();
    let app = command.app;
    let place = format!("{}, {}, {}", app.subsystem.name, app.name, address(app));
    let absent = (app.subsystem.origin == Origin::Absent).then(|| {
        let text = format!("{} is not connected. This command will time out.", app.subsystem.name);
        view! { <p class="banner">{icon("stale")}{text}</p> }
    });
    let args = form.values.with_value(|values| {
        let field = |(arg, value): (&'static ArgDef, &RwSignal<String>)| argument(arg, *value);
        command.args.iter().zip(values).map(field).collect_view()
    });
    let packet_label = move || if form.is_timed.get() { "Packet, with the command inside" } else { "Packet" };
    let packet_text = move || match packet.get() {
        Ok(bytes) => format::hex(&bytes),
        Err(_) => "Fix the highlighted value to see the packet.".into(),
    };
    view! {
        <div class="card form">
            <header>
                <div>
                    <h2>{command.title}</h2>
                    <p class="mono muted">{command.path()}</p>
                    <p class="muted to">{place}</p>
                </div>
                <span class="tag plain mono">{packets().label(&command_key(command))}</span>
            </header>
            <p>{command.help}</p>
            {absent}
            {args}
            <div class="send-options">
                {(can.schedule && !command.manages_schedule()).then(|| view! { <WhenField form=form request=request/> })}
                {can.choose_reports.then(|| view! { <ReportsField form=form/> })}
            </div>
            <div class="bytes"><span class="muted">{packet_label}</span><code>{packet_text}</code></div>
            <FormButtons form=form request=request is_blocked=Signal::derive(move || packet.with(Result::is_err))/>
        </div>
    }
}

/// Field for one argument.
fn argument(arg: &'static ArgDef, value: RwSignal<String>) -> AnyView {
    let (keyboard, subsystem, hint) = match arg.kind {
        ArgKind::Choice { options, .. } => return choice_argument(arg, options, value).into_any(),
        ArgKind::Number { low, high, eng } => ("decimal", eng, format!("{low} to {high} {eng}")),
        ArgKind::Text { bytes, is_sized } => {
            let most = if is_sized { bytes } else { bytes.saturating_sub(1) };
            ("text", "", format!("Up to {most} characters"))
        }
        ArgKind::Whole { low, high } => ("numeric", "", format!("{low} to {high}, or hex such as 0x101")),
    };
    let is_wrong = move || arg.check(value.get().trim()).is_err();
    view! {
        <label class="arg">
            <span>{arg.help}</span>
            <span class="num-in" class:bad=is_wrong>
                <input
                    type="text"
                    inputmode=keyboard
                    aria-invalid=move || is_wrong().to_string()
                    prop:value=move || value.get()
                    on:input=move |e| value.set(event_target_value(&e))
                />
                {(!subsystem.is_empty()).then(|| view! { <em>{subsystem}</em> })}
            </span>
            <small class:alarm-text=is_wrong>{hint}</small>
        </label>
    }
    .into_any()
}

fn choice_argument(arg: &'static ArgDef, options: &'static [&'static str], value: RwSignal<String>) -> impl IntoView {
    let choice = |option: &'static str| {
        let is_on = Signal::derive(move || value.get() == option);
        view! { <Choice is_on=is_on on_choose=move || value.set(option.into())>{option}</Choice> }
    };
    view! {
        <fieldset class="arg">
            <legend>{arg.help}</legend>
            <div class="seg">{options.iter().map(|o| choice(o)).collect_view()}</div>
        </fieldset>
    }
}

/// Now, or at a time.
#[component]
fn WhenField(form: FormState, request: Memo<Result<CommandRequest, String>>) -> impl IntoView {
    let ctx = use_ctx();
    let (is_timed, text) = (form.is_timed, form.release);
    // When it will run, or what is wrong.
    let release = move || {
        let request = request.get()?;
        let now = ctx.now.get();
        let at = request.at.ok_or(String::new())?;
        at.resolve(now).map(|t| release_text(t, now))
    };
    let is_wrong = move || release().is_err();
    let suggestion = move |time: &'static str| {
        view! { <button type="button" class="btn" on:click=move |_| text.set(time.into())>{time}</button> }
    };
    view! {
        <fieldset class="arg">
            <legend>"When"</legend>
            <div class="seg">
                <Choice is_on=Signal::derive(move || !is_timed.get()) on_choose=move || is_timed.set(false)>
                    "Now"
                </Choice>
                <Choice is_on=is_timed on_choose=move || is_timed.set(true)>{icon("clock")}"At a time"</Choice>
            </div>
            <Show when=move || is_timed.get()>
                <span class="time-row">
                    <span class="num-in wide" class:bad=is_wrong>
                        <input
                            type="text"
                            aria-label="Release time"
                            placeholder="+10m or 12:30:00"
                            autocomplete="off"
                            prop:value=move || text.get()
                            on:input=move |e| text.set(event_target_value(&e))
                        />
                        <em>"UTC"</em>
                    </span>
                    {["+1m", "+10m", "+1h"].map(suggestion).into_iter().collect_view()}
                </span>
                <small class:alarm-text=is_wrong>{move || release().unwrap_or_else(|mistake| mistake)}</small>
            </Show>
        </fieldset>
    }
}

/// Which success reports to ask for.
#[component]
fn ReportsField(form: FormState) -> impl IntoView {
    let ack = form.ack;
    // Whether the user picks single reports.
    let is_custom = RwSignal::new(false);
    let is_set = move |to: Ack| Signal::derive(move || !is_custom.get() && ack.get() == to);
    let set = move |to: Ack| {
        move || {
            is_custom.set(false);
            ack.set(to);
        }
    };
    let row = move |stage: Stage| {
        let is_on = Signal::derive(move || ack.get().asks(stage));
        view! {
            <TickRow is_on=is_on on_toggle=move || ack.update(|a| *a = a.flip(stage))>
                <span>{stage.label()}</span><small class="mono faint">{stage_report_name(stage, true)}</small>
            </TickRow>
        }
    };
    let warning = if form.command.critical { "warn-text" } else { "" };
    view! {
        <fieldset class="arg">
            <legend>
                "Reports to ask for "
                <Help id="help-ack" title="Acknowledgement">
                    <p>"Every command carries four flags that say which success reports you want back."</p>
                    <p>
                        "Asking for none saves downlink, but the ground is then not told that the command worked. \
                        Check its effect in telemetry instead."
                    </p>
                    <p>
                        "A command that is not accepted, does not start or does not complete is always reported. \
                        Whether failed progress is reported depends on the mission."
                    </p>
                </Help>
            </legend>
            <div class="seg">
                <Choice is_on=is_set(Ack::ALL) on_choose=set(Ack::ALL)>"All"</Choice>
                <Choice is_on=is_set(Ack::NONE) on_choose=set(Ack::NONE)>"None"</Choice>
                <Choice is_on=is_custom on_choose=move || is_custom.set(true)>"Choose"</Choice>
            </div>
            <Show when=move || is_custom.get()>
                <div class="ack-boxes">{Stage::ALL.map(row).into_iter().collect_view()}</div>
            </Show>
            <Show when=move || !ack.get().asks(Stage::Completed)>
                <small class=warning>"You will not be told that it completed."</small>
            </Show>
        </fieldset>
    }
}

#[component]
fn FormButtons(
    form: FormState,
    request: Memo<Result<CommandRequest, String>>,
    is_blocked: Signal<bool>,
) -> impl IntoView {
    let ctx = use_ctx();
    let is_critical = form.command.critical;
    let place = RwSignal::new(None::<String>);
    let send = Callback::new(move |()| {
        if let Ok(request) = request.get_untracked() {
            ctx.send(request);
        }
    });
    let add = move |_| {
        if let Ok(request) = request.get_untracked() {
            place.set(Some(ctx.sheets.append(request.text(), untrack(|| ctx.runs.active_sheet()))));
        }
    };
    let button = move || {
        let (label, symbol) = if form.is_timed.get() { ("Schedule", "clock") } else { ("Send", "up") };
        view! { <SendButton label=label symbol=symbol is_critical=is_critical disabled=is_blocked on_send=send/> }
    };
    view! {
        <footer>
            <ViewOnlyNote/>
            {button}
            <button
                type="button"
                class="btn"
                disabled=move || request.with(Result::is_err) || ctx.view_only().is_some()
                on:click=add
            >
                {icon("queue")}"Add to runsheet"
            </button>
            {move || place.get().map(|text| view! { <span class="muted" role="status">{text}</span> })}
            {is_critical
                .then(|| view! { <span class="muted">"Critical command. Hold the send button for one second."</span> })}
        </footer>
    }
}
