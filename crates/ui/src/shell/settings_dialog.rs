use firstbeep_core::mission::standard;
use leptos::html::Button;
use leptos::prelude::*;

use crate::components::{Choice, icon};
use crate::state::settings::{SCALES, TEXT_SIZES};
use crate::state::{Theme, use_ctx};

#[component]
pub fn SettingsDialog() -> impl IntoView {
    let ctx = use_ctx();
    let close = NodeRef::<Button>::new();
    Effect::new(move |_| {
        if ctx.shows_settings.get() {
            request_animation_frame(move || {
                if let Some(button) = close.get_untracked() {
                    let _ = button.focus();
                }
            });
        }
    });
    view! {
        <Show when=move || ctx.shows_settings.get()>
            <div class="scrim" on:click=move |_| ctx.shows_settings.set(false)></div>
            <div class="dialog" role="dialog" aria-modal="true" aria-label="Settings">
                <header>
                    <h1>"Settings"</h1>
                    <button
                        node_ref=close
                        type="button"
                        class="icon-btn"
                        aria-label="Close"
                        on:click=move |_| ctx.shows_settings.set(false)
                    >
                        {icon("close")}
                    </button>
                </header>
                <div class="card facts"><StandardSetting/></div>
                <div class="card facts"><LookSettings/></div>
                <div class="card facts">
                    <Shortcut action="Search" keys="Ctrl K"/>
                    <Shortcut action="Type a command" keys="/"/>
                    <Shortcut action="Keep sidebar open" keys="Ctrl B"/>
                </div>
            </div>
        </Show>
    }
}

#[component]
fn Setting(title: &'static str, #[prop(into)] help: String, children: Children) -> impl IntoView {
    view! { <div class="setting"><div><b>{title}</b><small>{help}</small></div>{children()}</div> }
}

#[component]
fn Shortcut(action: &'static str, keys: &'static str) -> impl IntoView {
    view! { <div class="kv"><span>{action}</span><kbd>{keys}</kbd></div> }
}

/// The mission file decides, so it cannot be changed here.
#[component]
fn StandardSetting() -> impl IntoView {
    let text = format!("{}, as the mission file says.", standard().label());
    view! { <Setting title="Packet standard" help=text>""</Setting> }
}

#[component]
fn LookSettings() -> impl IntoView {
    let settings = use_ctx().settings;
    let theme = move |(theme, label, symbol): (Theme, &'static str, &'static str)| {
        let is_on = Signal::derive(move || settings.theme.get() == theme);
        view! { <Choice is_on=is_on on_choose=move || settings.theme.set(theme)>{icon(symbol)}{label}</Choice> }
    };
    let themes = [(Theme::Light, "Light", "sun"), (Theme::Dark, "Dark", "moon"), (Theme::System, "System", "screen")];
    let sidebar = move |(keep, label): (bool, &'static str)| {
        let is_on = Signal::derive(move || settings.keeps_sidebar.get() == keep);
        view! { <Choice is_on=is_on on_choose=move || settings.keeps_sidebar.set(keep)>{label}</Choice> }
    };
    let text_size = move |(size, label): (u32, &'static str)| {
        let is_on = Signal::derive(move || settings.text_size.get() == size);
        view! { <Choice is_on=is_on on_choose=move || settings.text_size.set(size)>{label}</Choice> }
    };
    let scale = settings.scale;
    view! {
        <Setting title="Appearance" help="System follows your device.">
            <div class="seg">{themes.map(theme).into_iter().collect_view()}</div>
        </Setting>
        <Setting title="Sidebar" help="Automatic opens it while you point at it.">
            <div class="seg">
                {[(false, "Automatic"), (true, "Always open")].map(sidebar).into_iter().collect_view()}
            </div>
        </Setting>
        <Setting title="Interface scale" help="Makes everything larger or smaller. Try 150% on a wall TV.">
            <div class="stepper">
                <button
                    type="button"
                    class="btn icon-only"
                    aria-label="Smaller"
                    disabled=move || SCALES.first() == Some(&scale.get())
                    on:click=move |_| settings.step_scale(false)
                >
                    {icon("minus")}
                </button>
                <output class="num">{move || scale.get()}"%"</output>
                <button
                    type="button"
                    class="btn icon-only"
                    aria-label="Larger"
                    disabled=move || SCALES.last() == Some(&scale.get())
                    on:click=move |_| settings.step_scale(true)
                >
                    {icon("plus")}
                </button>
                <button
                    type="button"
                    class="link"
                    disabled=move || scale.get() == 100
                    on:click=move |_| scale.set(100)
                >
                    "Reset"
                </button>
            </div>
        </Setting>
        <Setting title="Text size" help="Changes only the text.">
            <div class="seg">{TEXT_SIZES.map(text_size).into_iter().collect_view()}</div>
        </Setting>
    }
}
