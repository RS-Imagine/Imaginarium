#[cfg(target_arch = "wasm32")]
pub(super) const AVAILABLE: bool = cfg!(studio_live_assets);
#[cfg(target_arch = "wasm32")]
pub(super) const PREFIX: &str = "/studio/live/";
#[cfg(target_arch = "wasm32")]
pub(super) const SCRIPT: &str = "/studio/live/start.js";
#[cfg(target_arch = "wasm32")]
pub(super) const EDITOR_CSP: &str = concat!(
    "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; form-action 'self'; ",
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
            "markdown.js" => embedded!("markdown.js", JS),
            "markdown_bg.wasm" => embedded!("markdown_bg.wasm", "application/wasm"),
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
    use sha2::{Digest, Sha256};
    use std::{env, fs, io, path::Path, process::Command};

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target");
    crate::stage_assets("studio-live", |stage| {
        for (feature, module) in [
            ("studio-live-client", "preview"),
            ("studio-markdown-client", "markdown"),
        ] {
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
                    feature,
                    "--target",
                    "wasm32-unknown-unknown",
                    "--target-dir",
                ])
                .arg(&target)
                .status()?;
            if !build.success() {
                return Err(io::Error::other(format!("{module} 的 Rust 构建失败。")));
            }
            let bindings = Command::new("wasm-bindgen")
                .arg(target.join("wasm32-unknown-unknown/browser/imaginarium.wasm"))
                .args([
                    "--remove-name-section",
                    "--remove-producers-section",
                    "--target",
                    "web",
                    "--no-typescript",
                    "--out-name",
                    module,
                    "--out-dir",
                ])
                .arg(stage)
                .status()
                .map_err(|error| {
                    io::Error::new(error.kind(), format!("无法运行 wasm-bindgen：{error}"))
                })?;
            if !bindings.success() {
                return Err(io::Error::other(format!("{module} 的浏览器绑定生成失败。")));
            }
        }

        // Only the loader is JavaScript. The private, revalidated code URLs and
        // their query strings keep the lazy binding's requests content-versioned.
        let mut digest = Sha256::new();
        for name in ["markdown.js", "markdown_bg.wasm"] {
            digest.update(Sha256::digest(fs::read(stage.join(name))?));
        }
        let version = format!("{:x}", digest.finalize());
        fs::write(
            stage.join("start.js"),
            r#"const shell = import('./preview.js');
let renderer;
const markdown = () => renderer ??= Promise.all([
    import('./markdown.js?v=VERSION'),
    fetch(new URL('./markdown_bg.wasm?v=VERSION', import.meta.url), {redirect:'error'}),
]).then(async ([m, wasm]) => {
    if (!wasm.ok) throw new Error('Markdown module unavailable');
    await m.default({module_or_path:wasm});
    return m.analyze_markdown;
});
const editor = document.getElementById('draft-markdown');
if (editor && !editor.closest('#studio-short-workbench')) void markdown().catch(() => {});
const { default:init, start_studio } = await shell;
await init();
start_studio(markdown);
"#
            .replace("VERSION", &version),
        )?;
        Ok(())
    })?;
    println!("已生成 Studio 常驻模块和按需 Markdown 模块（target/studio-live/）");
    Ok(())
}
