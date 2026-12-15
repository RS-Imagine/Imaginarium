#[cfg(target_arch = "wasm32")]
pub(super) const AVAILABLE: bool = cfg!(studio_live_assets);
#[cfg(target_arch = "wasm32")]
pub(super) const PREFIX: &str = "/studio/live/";
#[cfg(target_arch = "wasm32")]
pub(super) const SCRIPT: &str = "/studio/live/start.js";
#[cfg(target_arch = "wasm32")]
pub(super) const EDITOR_CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; ",
    "base-uri 'none'; frame-ancestors 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'"
);

#[cfg(target_arch = "wasm32")]
pub(super) struct Asset {
    pub bytes: &'static [u8],
    pub mime: &'static str,
    pub etag: &'static str,
}

#[cfg(target_arch = "wasm32")]
pub(super) fn asset(path: &str) -> Option<Asset> {
    let name = path.strip_prefix(PREFIX)?;
    #[cfg(studio_live_assets)]
    {
        const JS: &str = "text/javascript; charset=utf-8";
        // Content-derived tags cover rollbacks as well as forward builds.
        // The modules contain only code, never session or site data.
        macro_rules! embedded {
            ($name:literal, $mime:expr) => {{
                const BYTES: &[u8] = include_bytes!(concat!("../../target/studio-live/", $name));
                static ETAG: std::sync::LazyLock<String> =
                    std::sync::LazyLock::new(|| super::edge::static_etag(BYTES));
                Asset {
                    bytes: BYTES,
                    mime: $mime,
                    etag: &ETAG,
                }
            }};
        }
        Some(match name {
            "start.js" => embedded!("start.js", JS),
            "preview.js" => embedded!("preview.js", JS),
            "preview_bg.wasm" => embedded!("preview_bg.wasm", "application/wasm"),
            _ => return None,
        })
    }
    #[cfg(not(studio_live_assets))]
    {
        let _ = name;
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build() -> std::io::Result<()> {
    use std::{env, fs, io, path::Path, process::Command};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target");
    let work = target.join(format!("studio-live-{}", std::process::id()));
    let stage = work.join("output");
    let backup = work.join("previous");
    let output = target.join("studio-live");
    fs::create_dir_all(&target)?;
    fs::create_dir(&work)?;
    let result = (|| {
        let build = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .current_dir(root)
            .args([
                "build",
                "--locked",
                "--profile",
                "browser",
                "--lib",
                "--no-default-features",
                "--features",
                "studio-live-client",
                "--target",
                "wasm32-unknown-unknown",
                "--target-dir",
            ])
            .arg(&target)
            .status()?;
        if !build.success() {
            return Err(io::Error::other("实时预览的 Rust 构建失败。"));
        }
        let bindings = Command::new("wasm-bindgen")
            .arg(target.join("wasm32-unknown-unknown/browser/imaginarium.wasm"))
            .args(["--remove-name-section", "--remove-producers-section"])
            .args([
                "--target",
                "web",
                "--no-typescript",
                "--out-name",
                "preview",
                "--out-dir",
            ])
            .arg(&stage)
            .status()
            .map_err(|error| {
                io::Error::new(error.kind(), format!("无法运行 wasm-bindgen：{error}"))
            })?;
        if !bindings.success() {
            return Err(io::Error::other("wasm-bindgen 无法生成浏览器绑定。"));
        }
        // The binding generator exports the browser initializer. The build invokes it as a module.
        fs::write(
            stage.join("start.js"),
            "import init from './preview.js';\nawait init();\n",
        )?;
        if output.exists() {
            fs::rename(&output, &backup)?;
        }
        if let Err(error) = fs::rename(&stage, &output) {
            if backup.exists() {
                fs::rename(&backup, &output)?;
            }
            return Err(error);
        }
        Ok(())
    })();
    if result.is_ok() || !backup.exists() {
        fs::remove_dir_all(work)?;
    }
    result?;
    println!("已生成 Studio 实时预览模块（target/studio-live/）");
    Ok(())
}
