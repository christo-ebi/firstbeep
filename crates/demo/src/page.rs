//! What JavaScript calls. `web/worker.js` is on the other side.

use firstbeep_core::mission::use_standard;
use firstbeep_core::proto::Standard;
use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::scenarios::GROUPS;
use crate::server::Server;

#[wasm_bindgen]
pub struct Demo(Server);

/// An object for JavaScript.
fn object<const N: usize>(entries: [(&str, JsValue); N]) -> JsValue {
    let object = Object::new();
    for (name, value) in entries {
        // Cannot fail for a new object.
        let _ = Reflect::set(&object, &name.into(), &value);
    }
    object.into()
}

fn list(items: impl Iterator<Item = JsValue>) -> JsValue {
    items.collect::<Array>().into()
}

#[wasm_bindgen]
impl Demo {
    /// `standard` is `pus`, `cfs` or `fprime`. Times are seconds since 1970.
    #[wasm_bindgen(constructor)]
    pub fn new(now: f64, standard: &str, files: &str, tests: &str) -> Demo {
        console_error_panic_hook::set_once();
        use_standard(Standard::from_key(standard).unwrap_or(Standard::Pus));
        Demo(Server::new(now, files, tests.into()))
    }

    /// Returns false if the file makes no sense.
    pub fn add_recording(&mut self, packed: &[u8]) -> bool {
        self.0.add_recording(packed).is_ok()
    }

    pub fn tick(&mut self, now: f64) {
        self.0.tick(now);
    }

    pub fn is_reachable(&self) -> bool {
        self.0.is_reachable()
    }

    pub fn take(&mut self, number: u32, bytes: &[u8], now: f64) {
        self.0.take(number, bytes, now);
    }

    pub fn close(&mut self, number: u32) {
        self.0.close(number);
    }

    /// Messages to deliver: `{to, bytes, delay}`.
    pub fn outbox(&mut self) -> JsValue {
        list(self.0.take_outbox().into_iter().map(|post| {
            let bytes = Uint8Array::from(post.bytes.as_slice());
            object([("to", post.to.into()), ("bytes", bytes.into()), ("delay", post.delay.into())])
        }))
    }

    /// What the browser should keep for the next visit, if it has changed.
    pub fn files(&mut self) -> Option<String> {
        self.0.take_files()
    }

    /// `{status, text}`
    pub fn request(&mut self, method: &str, path: &str, body: &str) -> JsValue {
        let reply = self.0.request(method, path, body);
        object([("status", reply.status.into()), ("text", reply.text.into())])
    }

    pub fn say(&mut self, text: &str) {
        self.0.say(text);
    }

    pub fn play(&mut self, id: &str) -> bool {
        self.0.play(id)
    }

    pub fn stop(&mut self) {
        self.0.stop_playing();
    }

    /// `{id, left}`, or undefined.
    pub fn playing(&self) -> JsValue {
        let describe = |(id, left): (&str, f64)| object([("id", id.into()), ("left", left.into())]);
        self.0.playing().map_or(JsValue::UNDEFINED, describe)
    }

    /// All scenarios: `[{title, scenarios: [{id, title, about, look: [{page, text}]}]}]`.
    pub fn scenarios() -> JsValue {
        list(GROUPS.iter().map(|group| {
            let scenarios = group.scenarios.iter().map(|scenario| {
                let look = scenario.look.iter().map(|l| object([("page", l.page.into()), ("text", l.text.into())]));
                object([
                    ("id", scenario.id.into()),
                    ("title", scenario.title.into()),
                    ("about", scenario.about.into()),
                    ("look", list(look)),
                ])
            });
            object([("title", group.title.into()), ("scenarios", list(scenarios))])
        }))
    }
}
