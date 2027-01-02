//! Moving things by dragging, with the mouse and with a finger alike.
//!
//! The browser's own dragging does not work with fingers. A mouse can take a thing
//! anywhere. A finger takes it by its grip, because elsewhere it scrolls the page.
//! Nothing moves before it is let go: only the place it would get is marked.

use leptos::ev::PointerEvent;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::Element;

use crate::browser;

/// Pixels that a press may move and still be a click.
const CLICK_MOVES: f64 = 6.0;
/// So near to an edge, in pixels, the page scrolls by itself.
const EDGE: f64 = 90.0;
/// Pixels it scrolls in a frame, right at the edge.
const FASTEST: f64 = 14.0;

#[derive(Clone, Copy)]
struct Press<K> {
    key: K,
    pointer: i32,
    from: (f64, f64),
    now: (f64, f64),
}

/// Things that change places with each other. `K` tells them apart.
#[derive(Clone, Copy)]
pub struct Drag<K: 'static> {
    /// What is being moved.
    dragged: RwSignal<Option<K>>,
    /// Whose place it would get.
    over: RwSignal<Option<K>>,
    press: StoredValue<Option<Press<K>>>,
    /// A drag just ended, and the click that follows it means nothing.
    has_moved: StoredValue<bool>,
    /// Finds a thing by an element inside it.
    find: fn(&Element) -> Option<K>,
    /// What scrolls. The page, if there is no such element.
    scroller: &'static str,
    /// Called with what was moved, and whose place it gets.
    on_drop: Callback<(K, K)>,
}

impl<K: Copy + PartialEq + Send + Sync + 'static> Drag<K> {
    pub fn new(
        find: fn(&Element) -> Option<K>,
        scroller: &'static str,
        on_drop: impl Fn(K, K) + Send + Sync + 'static,
    ) -> Self {
        Drag {
            dragged: RwSignal::new(None),
            over: RwSignal::new(None),
            press: StoredValue::new(None),
            has_moved: StoredValue::new(false),
            find,
            scroller,
            on_drop: Callback::new(move |(moved, to)| on_drop(moved, to)),
        }
    }

    /// Begins to follow the pointer, until the component that calls this is gone. It
    /// listens on the window, because the pointer leaves the thing that it drags.
    pub fn listen(self) {
        let moved = window_event_listener(leptos::ev::pointermove, move |e| self.moved(&e));
        let up = window_event_listener(leptos::ev::pointerup, move |e| self.up(&e));
        let cancel = window_event_listener(leptos::ev::pointercancel, move |_| self.end());
        let escape = window_event_listener(leptos::ev::keydown, move |e| {
            if e.key() == "Escape" {
                self.end();
            }
        });
        on_cleanup(move || {
            moved.remove();
            up.remove();
            cancel.remove();
            escape.remove();
        });
    }

    /// What is being moved.
    pub fn dragged(self) -> Option<K> {
        self.dragged.get()
    }

    pub fn is_dragged(self, key: K) -> bool {
        self.dragged.get() == Some(key)
    }

    pub fn is_over(self, key: K) -> bool {
        self.over.get() == Some(key)
    }

    /// For the whole thing: only a mouse drags it there.
    pub fn press(self, key: K, e: &PointerEvent) {
        if e.pointer_type() == "mouse" {
            self.take(key, e);
        }
    }

    /// For its grip, where a finger drags it too.
    pub fn grip(self, key: K, e: &PointerEvent) {
        e.stop_propagation();
        self.take(key, e);
    }

    fn take(self, key: K, e: &PointerEvent) {
        self.has_moved.set_value(false);
        if e.button() == 0 && self.press.with_value(Option::is_none) {
            let at = (f64::from(e.client_x()), f64::from(e.client_y()));
            self.press.set_value(Some(Press { key, pointer: e.pointer_id(), from: at, now: at }));
        }
    }

    /// Whether a click is only the end of a drag. Asked once for each click.
    pub fn was_drag(self) -> bool {
        let was = self.has_moved.get_value();
        self.has_moved.set_value(false);
        was
    }

    fn moved(self, e: &PointerEvent) {
        let Some(mut press) = self.press.get_value().filter(|press| press.pointer == e.pointer_id()) else { return };
        press.now = (f64::from(e.client_x()), f64::from(e.client_y()));
        self.press.set_value(Some(press));
        let far = (press.now.0 - press.from.0).abs().max((press.now.1 - press.from.1).abs()) > CLICK_MOVES;
        if self.dragged.get_untracked().is_none() && far {
            self.dragged.set(Some(press.key));
            self.scroll_while_dragged();
        }
        self.look();
    }

    /// Finds out what is under the pointer.
    fn look(self) {
        let Some(press) = self.press.get_value().filter(|_| self.dragged.get_untracked().is_some()) else { return };
        let (x, y) = press.now;
        let under = document().element_from_point(x as f32, y as f32);
        let over = under.and_then(|element| (self.find)(&element)).filter(|key| *key != press.key);
        if self.over.get_untracked() != over {
            self.over.set(over);
        }
    }

    fn up(self, e: &PointerEvent) {
        if self.press.get_value().is_none_or(|press| press.pointer != e.pointer_id()) {
            return;
        }
        self.look();
        let (dragged, over) = (self.dragged.get_untracked(), self.over.get_untracked());
        self.has_moved.set_value(dragged.is_some());
        self.end();
        if let (Some(dragged), Some(over)) = (dragged, over) {
            self.on_drop.run((dragged, over));
        }
    }

    fn end(self) {
        self.press.set_value(None);
        if self.dragged.get_untracked().is_some() {
            self.dragged.set(None);
            self.over.set(None);
        }
    }

    /// Near the upper or lower edge, goes on scrolling for as long as something is
    /// held there.
    fn scroll_while_dragged(self) {
        request_animation_frame(move || {
            let is_dragged = self.dragged.try_get_untracked().flatten().is_some();
            let Some(press) = self.press.try_get_value().flatten().filter(|_| is_dragged) else { return };
            let place = browser::find(self.scroller);
            let (top, bottom) = match &place {
                Some(place) => {
                    let place = place.get_bounding_client_rect();
                    (place.top(), place.bottom())
                }
                None => (0.0, browser::window_size().1),
            };
            let by = scroll_speed(press.now.1, top, bottom);
            if by != 0.0 {
                match place {
                    Some(place) => place.set_scroll_top(place.scroll_top() + by as i32),
                    None => window().scroll_by_with_x_and_y(0.0, by),
                }
                // Something else is under the pointer now.
                self.look();
            }
            self.scroll_while_dragged();
        });
    }
}

/// Pixels to scroll in a frame: none in the middle, more the nearer to an edge.
fn scroll_speed(y: f64, top: f64, bottom: f64) -> f64 {
    let edge = EDGE.min((bottom - top) / 4.0).max(1.0);
    let up = ((top + edge - y) / edge).clamp(0.0, 1.0);
    let down = ((y - bottom + edge) / edge).clamp(0.0, 1.0);
    ((down - up) * FASTEST).round()
}

/// The value of an attribute of an element, or of what it is in.
pub fn attribute(element: &Element, name: &str) -> Option<String> {
    element.closest(&format!("[{name}]")).ok().flatten()?.get_attribute(name)
}

/// Whether a press is on something that has a use of its own.
pub fn is_on_control(e: &PointerEvent) -> bool {
    let target = e.target().and_then(|target| target.dyn_into::<Element>().ok());
    target.is_some_and(|target| target.closest("button, select, input, .help-pop").ok().flatten().is_some())
}

#[cfg(test)]
mod tests {
    use super::scroll_speed;

    #[test]
    fn it_scrolls_only_near_the_edges() {
        let at = |y| scroll_speed(y, 0.0, 800.0);
        assert_eq!((at(400.0), at(0.0), at(800.0), at(-50.0)), (0.0, -14.0, 14.0, -14.0));
        assert!(at(60.0) > -14.0 && at(60.0) < 0.0 && at(740.0) > 0.0);
    }
}
