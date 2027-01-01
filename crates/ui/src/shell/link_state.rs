//! Says where the data comes from, and what is wrong with the connection.

use firstbeep_core::format;
use firstbeep_core::mission::mission;
use leptos::html::Div;
use leptos::prelude::*;

use crate::components::{icon, place_popover};
use crate::folder::in_folder;
use crate::link::{Cause, Mode, Trouble, View, close_recording, sign_out, start_link};
use crate::state::use_ctx;

/// A line across the page, for what everyone has to know at once.
#[component]
pub fn LinkBanner() -> impl IntoView {
    let link = use_ctx().link;
    let mode = Memo::new(move |_| link.with(|view| view.mode));
    let banner = Memo::new(move |_| link.with(describe));
    // Changes every second, and must not be read out each time.
    let age = Memo::new(move |_| link.with(age));
    move || {
        let Banner { class, symbol, text } = banner.get()?;
        let back = (mode.get() == Mode::Past).then(|| {
            view! {
                <button type="button" class="btn" on:click=|_| close_recording()>"Back to now"</button>
            }
        });
        let start = (symbol == "stop").then(|| view! { <a href=in_folder("/recordings") class="btn">"Recordings"</a> });
        Some(view! {
            <div class=format!("link-banner {class}") role="status">
                {icon(symbol)}<span class="grow">{text}</span>
                <span class="link-age num" aria-live="off">{move || age.get()}</span>{back}{start}
            </div>
        })
    }
}

#[derive(Clone, PartialEq)]
struct Banner {
    class: &'static str,
    symbol: &'static str,
    text: String,
}

/// The most important thing that is not as it should be: what is wrong, and what
/// that means for whoever looks at the screen.
fn describe(view: &View) -> Option<Banner> {
    let banner = |class, symbol, text: String| Some(Banner { class, symbol, text });
    match view.mode {
        Mode::Past => return banner("past", "clock", format!("Recording {}. Nothing here is live", view.session)),
        Mode::Live => {}
    }
    if let Some(since) = view.lost_since {
        return banner("alarm", "alarm", why_lost(view.trouble, since));
    }
    if !view.has_recorder {
        let text = "The recorder is not running: no telemetry, no recording, and nothing can be sent";
        return banner("alarm", "alarm", text.into());
    }
    if let Some(trouble) = view.trouble.filter(|trouble| trouble.is_serious()) {
        return banner("alarm", "alarm", explain(trouble));
    }
    if view.is_stopped {
        return banner("warn", "stop", "Recording is stopped. What arrives is shown but not kept".into());
    }
    if !view.is_recording {
        return banner("alarm", "alarm", "NOT RECORDING. The disk may be full or broken".into());
    }
    if let Some(trouble) = view.trouble {
        let loading = view.loaded.map(|loaded| format!(". Loading earlier data, {loaded} %")).unwrap_or_default();
        return banner("warn", "warn", format!("{}{loading}", explain(trouble)));
    }
    let loaded = view.loaded?;
    let text = format!("Values are live. Loading earlier data, {loaded} %: graphs and lists are not complete yet");
    banner("note", "clock", text)
}

fn why_lost(trouble: Option<Trouble>, since: f64) -> String {
    let since = format::clock(since);
    match trouble {
        Some(Trouble::NoNetwork) => {
            format!("This device has no network since {since} UTC. Nothing here is live. It connects again by itself")
        }
        Some(Trouble::Silent(_)) => format!(
            "The network is silent or very slow: nothing has come since {since} UTC. Nothing here is live. \
             Another connection is being tried"
        ),
        _ => {
            format!("No connection to the server since {since} UTC. Nothing here is live. It is tried again by itself")
        }
    }
}

/// What is wrong with a connection that is there.
fn explain(trouble: Trouble) -> String {
    match trouble {
        Trouble::Late(_, cause) => {
            let why = match cause {
                Cause::Delay => "The network is slow: every message takes long",
                Cause::Volume => "The network is too slow for all data",
                Cause::Device => "This device is too slow for all data",
            };
            if trouble.is_serious() {
                format!("{why}. What you see is old, so no commands are sent until it is live again")
            } else {
                format!("{why}. What you see comes a little late")
            }
        }
        Trouble::Slow(tenths) => {
            // In half seconds, so that it does not change all the time.
            let seconds = f64::from(tenths / 5) / 2.0;
            format!("The network is slow: an answer takes about {seconds} s. Commands take longer than usual")
        }
        Trouble::Unsteady(breaks) => {
            format!("The connection broke {breaks} times in 2 minutes. What was missed is loaded afterwards")
        }
        Trouble::NoNetwork | Trouble::Silent(_) | Trouble::Broken(_) => "Nothing here is live".into(),
    }
}

/// How old the values are, if they are.
fn age(view: &View) -> Option<String> {
    match view.trouble? {
        Trouble::Silent(seconds) | Trouble::Broken(seconds) => Some(format!("{seconds} s ago")),
        Trouble::Late(seconds, _) => Some(format!("{seconds} s late")),
        _ => None,
    }
}

/// Opens the details of the connection.
#[component]
pub fn LinkMenu() -> impl IntoView {
    let link = use_ctx().link;
    let popover = NodeRef::<Div>::new();
    let chip = move || {
        let view = link.get();
        match view.mode {
            Mode::Past => ("chip", "clock", "Recording"),
            // Before "Not live", because it says more.
            _ if view.is_too_late() && view.is_connected => ("chip alarm", "alarm", "Too late"),
            _ if view.is_stale() => ("chip alarm", "alarm", "Not live"),
            _ if view.is_stopped => ("chip warn", "warn", "Not recording"),
            _ if !view.is_recording => ("chip alarm", "alarm", "Not recording"),
            _ if matches!(view.trouble, Some(Trouble::Unsteady(_))) => ("chip warn", "warn", "Unsteady"),
            _ if view.trouble.is_some() => ("chip warn", "warn", "Slow network"),
            // Everyone else can ask for control, which has a button of its own.
            _ if view.me == 0 => ("chip", "lock", "Live, view only"),
            _ => ("chip ok", "ok", "Live"),
        }
    };
    let row = |name: &'static str, value: String| view! { <div class="kv"><span>{name}</span><b>{value}</b></div> };
    let details = move || {
        let view = link.get();
        let commanding = match view.me {
            _ if view.mode == Mode::Past => "Not in a recording",
            _ if view.can_command => "From here",
            0 if view.user.is_empty() => "Not from this device",
            0 => "Not in your role",
            _ => "Someone else has control",
        };
        let user = (!view.user.is_empty()).then(|| row("Signed in", format!("{}, {}", view.user, view.role)));
        view! {
            {user}
            {row("Session", view.session.trim_end_matches(".db").to_string())}
            {row("Commands", commanding.into())}
            {(view.mode == Mode::Live)
                .then(|| {
                    view! {
                        {view.wait.map(|wait| row("Network answers in", answer_time(wait)))}
                        {row("Datagrams lost", view.lost.to_string())}
                        {row("From other addresses", view.strangers.to_string())}
                    }
                })}
        }
    };
    // A spacecraft that has restarted may wait for these packets.
    let has_start = mission().link.as_ref().is_some_and(|link| !link.on_start.is_empty());
    let restart = move || {
        let can_start = link.with(|view| has_start && view.can_command && view.mode == Mode::Live);
        can_start.then(|| {
            view! {
                <button type="button" class="menu-row" on:click=|_| start_link()>
                    {icon("up")}
                    <span><b>"Start the link again"</b><small>"After the spacecraft has restarted"</small></span>
                </button>
            }
        })
    };
    let leave = move || {
        link.with(|view| !view.user.is_empty()).then(|| {
            view! {
                <button type="button" class="menu-row" on:click=|_| sign_out()>
                    {icon("lock")}<span><b>"Sign out"</b><small>"In all tabs of this browser"</small></span>
                </button>
            }
        })
    };
    view! {
        <button
            type="button"
            class=move || format!("{} link-chip", chip().0)
            title="Where the data comes from"
            popovertarget="link-menu"
            on:click=move |e| place_popover(&e, &popover)
        >
            {move || icon(chip().1)}<span>{move || chip().2}</span>{icon("down")}
        </button>
        <div node_ref=popover id="link-menu" popover="auto" class="pop menu link-pop">
            {details}
            {restart}
            <a href=in_folder("/interfaces") class="menu-row">
                {icon("plug")}<span><b>"Interfaces"</b><small>"Networks, addresses and ports"</small></span>
            </a>
            <a href=in_folder("/recordings") class="menu-row">
                {icon("clock")}<span><b>"Recordings"</b><small>"Start, stop, open and download"</small></span>
            </a>
            {leave}
        </div>
    }
}

/// From hundredths of a second.
fn answer_time(wait: u32) -> String {
    match wait {
        0..5 => "under 50 ms".into(),
        5..100 => format!("{} ms", wait * 10),
        _ => format!("{:.1} s", f64::from(wait) / 100.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_problem_is_named_first() {
        let good = View {
            mode: Mode::Live,
            is_connected: true,
            has_recorder: true,
            is_recording: true,
            can_command: true,
            me: 1,
            ..View::default()
        };
        assert!(describe(&good).is_none() && !good.is_stale());
        let text = |view: &View| describe(view).unwrap().text;
        assert!(text(&View { is_recording: false, ..good.clone() }).starts_with("NOT RECORDING"));
        let stopped = View { is_recording: false, is_stopped: true, ..good.clone() };
        assert!(text(&stopped).contains("is stopped"));
        let no_recorder = View { is_recording: false, has_recorder: false, ..good.clone() };
        assert!(text(&no_recorder).starts_with("The recorder") && no_recorder.is_stale());
        let lost = View { is_connected: false, lost_since: Some(0.0), ..no_recorder.clone() };
        assert!(text(&lost).contains("since 00:00:00") && lost.is_stale());
        let with = |trouble| View { trouble: Some(trouble), ..good.clone() };
        let old = with(Trouble::Late(9, Cause::Volume));
        assert!(text(&old).contains("no commands") && old.is_stale() && age(&old).unwrap() == "9 s late");
        let late = with(Trouble::Late(3, Cause::Delay));
        assert!(text(&late).contains("a little late") && !late.is_stale());
        assert!(text(&with(Trouble::Slow(23))).contains("about 2 s"));
        assert!(text(&with(Trouble::Unsteady(4))).contains("4 times"));
        let both = View { loaded: Some(40), ..with(Trouble::Slow(23)) };
        assert!(text(&both).contains("usual. Loading earlier data, 40 %"));
        assert!(text(&View { loaded: Some(40), ..good.clone() }).contains("40 %"));
        let offline = View { is_connected: false, lost_since: Some(0.0), ..with(Trouble::NoNetwork) };
        assert!(text(&offline).starts_with("This device has no network"));
    }
}
