use std::{fs, io, path::Path};

// Reuse the Rust design system on the build host. A Worker only serves the compiled bytes.
#[path = "src/studio/styles.rs"]
mod studio_styles;
#[allow(dead_code, unused_imports)]
#[path = "src/theme/mod.rs"]
mod theme;

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(studio_live_assets)");
    if std::env::var_os("CARGO_FEATURE_STUDIO_WORKER").is_none()
        || std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32")
    {
        return Ok(());
    }

    println!("cargo::rerun-if-changed=src/theme");
    println!("cargo::rerun-if-changed=src/studio/styles.rs");
    let out = std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR");
    fs::write(
        Path::new(&out).join("studio.css"),
        studio_styles::studio_stylesheet(),
    )?;

    // The host generator stages one immutable reader bundle before the
    // Worker build. A bare cargo check can run without generated assets.
    let assets = Path::new("target/reader-assets/assets");
    println!("cargo::rerun-if-changed={}", assets.display());
    let mut base = String::new();
    if assets.try_exists()? {
        let mut dirs = fs::read_dir(assets)?;
        let hash = dirs
            .next()
            .ok_or_else(|| io::Error::other("读者资源目录为空"))??
            .file_name()
            .to_string_lossy()
            .into_owned();
        if dirs.next().is_some() || hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(io::Error::other(
                "读者资源版本无效，请重新生成 reader-assets",
            ));
        }
        base = format!("/assets/{hash}");
    }
    println!("cargo::rustc-env=READER_ASSET_BASE={base}");

    let inputs = [
        "Cargo.toml",
        "Cargo.lock",
        "src/appearance.rs",
        "src/content.rs",
        "src/content_switch.rs",
        "src/markdown.rs",
        "src/markdown_limits.rs",
        "src/word_count.rs",
        "src/studio/markdown_client.rs",
        "src/studio/editor_client.rs",
        "src/studio/editor_tools.rs",
        "src/studio/identifiers.rs",
        "src/studio/image_format.rs",
        "src/studio/live_assets.rs",
        "src/studio/live_client.rs",
        "src/studio/media_client.rs",
        "src/studio/publish_client.rs",
        "src/studio/short_client.rs",
        "src/studio/split_scroll.rs",
    ];
    for path in inputs {
        println!("cargo::rerun-if-changed={path}");
    }
    let directory = Path::new("target/studio-live");
    println!("cargo::rerun-if-changed={}", directory.display());
    let mut latest_input = std::time::SystemTime::UNIX_EPOCH;
    for path in inputs {
        latest_input = latest_input.max(fs::metadata(path)?.modified()?);
    }
    if [
        "start.js",
        "preview.js",
        "preview_bg.wasm",
        "markdown.js",
        "markdown_bg.wasm",
    ]
    .iter()
    .all(|name| {
        fs::metadata(directory.join(name)).is_ok_and(|metadata| {
            metadata.is_file()
                && metadata.len() > 0
                && metadata.modified().is_ok_and(|built| built >= latest_input)
        })
    }) {
        println!("cargo::rustc-cfg=studio_live_assets");
    }
    Ok(())
}
