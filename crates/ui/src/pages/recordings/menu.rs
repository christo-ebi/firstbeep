//! The menu of a recording. There is one for the whole page, so that rows can
//! change while it is open.

use leptos::html::Div;
use leptos::prelude::*;

use super::ask::Wish;
use super::shelf::{Recording, ShelfState, minute};
use crate::components::{icon, place_popover};
use crate::folder::in_folder;
use crate::link::open_recording;

const DOWNLOADS: [(&str, &str); 5] = [
    ("", "Whole recording, .db"),
    ("/values.csv", "Values, .csv"),
    ("/events.csv", "Events, .csv"),
    ("/commands.csv", "Commands, .csv"),
    ("/tests.csv", "Test steps, .csv"),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Shows {
    /// Where to begin, for a long recording.
    Parts,
    Everything,
}

#[derive(Clone, Copy)]
pub struct Menu {
    popover: NodeRef<Div>,
    of: RwSignal<Option<(Recording, Shows)>>,
}

impl Menu {
    pub fn new() -> Menu {
        Menu { popover: NodeRef::new(), of: RwSignal::new(None) }
    }

    pub fn open(self, event: &leptos::ev::MouseEvent, recording: &Recording, shows: Shows) {
        self.of.set(Some((recording.clone(), shows)));
        place_popover(event, &self.popover);
    }

    fn close(self) {
        if let Some(popover) = self.popover.get_untracked() {
            // It fails if it is closed already.
            let _ = popover.hide_popover();
        }
    }
}

/// The button with three dots.
#[component]
pub fn RowMenu(recording: Recording, menu: Menu) -> impl IntoView {
    view! {
        <button
            type="button"
            class="btn icon-only"
            aria-label=format!("More for {}", recording.label())
            title="Download, rename and more"
            popovertarget="recording-menu"
            on:click=move |e| menu.open(&e, &recording, Shows::Everything)
        >
            {icon("more")}
        </button>
    }
}

#[component]
pub fn MenuPopover(state: ShelfState, wish: RwSignal<Option<Wish>>, menu: Menu) -> impl IntoView {
    let present = state.part(|shelf| shelf.present.as_ref().map(|recording| recording.name.clone()));
    let can_change = state.part(|shelf| shelf.can_change);
    let ask = move |new: Wish| {
        menu.close();
        wish.set(Some(new));
    };
    let content = move || {
        let (recording, shows) = menu.of.get()?;
        let is_present = present.get().flatten().as_ref() == Some(&recording.name);
        // The present one has no button to open it, because it is on every page.
        let parts = (shows == Shows::Parts || is_present && recording.records > 0).then(|| parts_of(&recording));
        let rest = (shows == Shows::Everything).then(|| {
            let (renamed, deleted) = (recording.clone(), recording.clone());
            let changes = (can_change.get() == Some(true)).then(|| {
                view! {
                    <hr/>
                    <button type="button" class="menu-row" on:click=move |_| ask(Wish::Rename(renamed.clone()))>
                        {icon("note")}"Rename"
                    </button>
                    {(!is_present)
                        .then(|| {
                            view! {
                                <button
                                    type="button"
                                    class="menu-row danger"
                                    on:click=move |_| ask(Wish::Delete(deleted.clone()))
                                >
                                    {icon("trash")}"Delete"
                                </button>
                            }
                        })}
                }
            });
            view! { <p class="nav-label">"Download"</p> {downloads_of(&recording, menu)} {changes} }
        });
        Some(view! { {parts} {rest} })
    };
    view! {
        <div node_ref=menu.popover id="recording-menu" popover="auto" class="pop menu recording-menu">{content}</div>
    }
}

fn parts_of(recording: &Recording) -> impl IntoView + use<> {
    let (name, begin) = (recording.name.clone(), recording.from);
    let part = move |skip: u64| {
        let name = name.clone();
        view! {
            <button type="button" class="menu-row num" on:click=move |_| open_recording(&name, skip)>
                {icon("clock")}{minute(begin + skip as f64)}
            </button>
        }
    };
    view! {
        <p class="nav-label">"Look back from"</p>
        <div class="parts">{recording.parts().map(part).collect_view()}</div>
    }
}

fn downloads_of(recording: &Recording, menu: Menu) -> impl IntoView + use<> {
    let name = recording.name.clone();
    let row = move |(end, label): (&str, &'static str)| {
        view! {
            <a href=in_folder(&format!("/recordings/{name}{end}")) download="" class="menu-row" on:click=move |_| menu.close()>
                {icon("download")}{label}
            </a>
        }
    };
    let report = view! {
        <a
            href=in_folder(&format!("/recordings/{}/report.html", recording.name))
            target="_blank"
            rel="external noopener"
            class="menu-row"
            on:click=move |_| menu.close()
        >
            {icon("tests")}"Test report, .html"
        </a>
    };
    view! { {report} {DOWNLOADS.map(row).into_iter().collect_view()} }
}
