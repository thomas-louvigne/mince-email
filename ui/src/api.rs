//! The program behind the window: its commands and what it tells.

use mince_core::wire::{Failure, Told};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    fn listen_to(event: &str, then: &Closure<dyn Fn(JsValue)>) -> js_sys::Promise;
}

/// The answer of a command, its arguments given as an object.
pub async fn ask<T: DeserializeOwned>(cmd: &str, args: serde_json::Value) -> Result<T, Failure> {
    let args = args.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| broken(&e))?;
    match invoke(cmd, args).await {
        Ok(answer) => serde_wasm_bindgen::from_value(answer).map_err(|e| broken(&e)),
        Err(e) => Err(serde_wasm_bindgen::from_value(e.clone()).unwrap_or_else(|_| broken(&format!("{e:?}")))),
    }
}

/// The window and the program do not understand each other.
fn broken(e: &impl std::fmt::Display) -> Failure { Failure { key: "error_storage".into(), detail: e.to_string() } }

/// `then` done with all that the program tells, as long as the window lives.
pub fn listen(then: impl Fn(Told) + 'static) {
    let heard = Closure::<dyn Fn(JsValue)>::new(move |event: JsValue| {
        let told = js_sys::Reflect::get(&event, &"payload".into()).ok().and_then(|p| serde_wasm_bindgen::from_value(p).ok());
        if let Some(told) = told { then(told); }
    });
    let _ = listen_to("told", &heard);
    heard.forget();
}
