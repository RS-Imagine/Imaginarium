//! The read-only preview may not have an ASSETS binding. Embed only the
//! exact generated shell files when this Worker was built after them.
use worker::{Method, Response, Result};

pub(super) const AVAILABLE: bool = cfg!(reader_shell_assets);
pub(super) const PREFIX: &str = "/reader/shell/";
pub(super) const SCRIPT: &str = "/reader/shell/start.js";

pub(super) fn response(path: &str, method: Method) -> Result<Response> {
    let Some(asset) = path.strip_prefix(PREFIX).and_then(file) else {
        return Response::empty().map(|response| response.with_status(404));
    };
    let mut response = if method == Method::Head {
        Response::empty()?
    } else {
        Response::from_bytes(asset.0.to_vec())?
    };
    response.headers_mut().set("content-type", asset.1)?;
    response
        .headers_mut()
        .set("content-length", &asset.0.len().to_string())?;
    Ok(response)
}

#[cfg(reader_shell_assets)]
fn file(name: &str) -> Option<(&'static [u8], &'static str)> {
    const JS: &str = "text/javascript; charset=utf-8";
    match name {
        "start.js" => Some((
            include_bytes!("../../../target/reader-assets/reader/shell/start.js"),
            JS,
        )),
        "shell.js" => Some((
            include_bytes!("../../../target/reader-assets/reader/shell/shell.js"),
            JS,
        )),
        "shell_bg.wasm" => Some((
            include_bytes!("../../../target/reader-assets/reader/shell/shell_bg.wasm"),
            "application/wasm",
        )),
        _ => None,
    }
}

#[cfg(not(reader_shell_assets))]
fn file(_: &str) -> Option<(&'static [u8], &'static str)> {
    None
}
