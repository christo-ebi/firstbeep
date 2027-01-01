//! Questions and requests to the server that are not about live data.

use crate::folder::in_folder;
use leptos::prelude::window;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestInit, Response};

/// Text that the server has at an address.
pub async fn fetch_text(path: &str) -> Option<String> {
    let response = JsFuture::from(window().fetch_with_str(&in_folder(path))).await.ok()?;
    let response: Response = response.dyn_into().ok()?;
    let text = text_of(&response).await?;
    response.ok().then_some(text)
}

/// Asks the server to do something, with a text or a file. An error says why it
/// was not done, in words for the user.
pub async fn request(method: &str, path: &str, body: Option<JsValue>) -> Result<(), String> {
    let init = RequestInit::new();
    init.set_method(method);
    if let Some(body) = body {
        init.set_body(&body);
    }
    let response = JsFuture::from(window().fetch_with_str_and_init(&in_folder(path), &init)).await;
    let response = response.ok().and_then(|response| response.dyn_into::<Response>().ok());
    let response = response.ok_or("The server did not answer")?;
    if response.ok() {
        return Ok(());
    }
    let why = text_of(&response).await.filter(|text| !text.is_empty());
    Err(why.unwrap_or_else(|| format!("The server refused ({})", response.status())))
}

async fn text_of(response: &Response) -> Option<String> {
    JsFuture::from(response.text().ok()?).await.ok()?.as_string()
}
