use std::{fs, io, path::Path};

fn main() -> io::Result<()> {
    println!("cargo::rustc-check-cfg=cfg(studio_live_assets)");
    if std::env::var_os("CARGO_FEATURE_STUDIO_LIVE_CLIENT").is_some()
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32")
    {
        return Ok(());
    }

    let inputs = [
        "Cargo.toml",
        "Cargo.lock",
        "src/appearance.rs",
        "src/content.rs",
        "src/content_switch.rs",
        "src/markdown.rs",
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
    if ["start.js", "preview.js", "preview_bg.wasm"]
        .iter()
        .all(|name| {
            fs::metadata(directory.join(name)).is_ok_and(|metadata| {
                metadata.is_file()
                    && metadata.len() > 0
                    && metadata.modified().is_ok_and(|built| built >= latest_input)
            })
        })
    {
        println!("cargo::rustc-cfg=studio_live_assets");
    }
    Ok(())
}
