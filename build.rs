use std::{fs, io, path::Path};

fn main() -> io::Result<()> {
    println!("cargo::rustc-check-cfg=cfg(studio_live_assets)");
    println!("cargo::rustc-check-cfg=cfg(reader_shell_assets)");
    if std::env::var_os("CARGO_FEATURE_STUDIO_LIVE_CLIENT").is_some()
        && std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32")
    {
        return Ok(());
    }

    let inputs = [
        "Cargo.toml",
        "Cargo.lock",
        "src/content.rs",
        "src/markdown.rs",
        "src/studio/identifiers.rs",
        "src/studio/live_assets.rs",
        "src/studio/live_client.rs",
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
    read_only_shell()?;
    Ok(())
}

fn read_only_shell() -> io::Result<()> {
    let inputs = [
        "Cargo.toml",
        "Cargo.lock",
        "src/main.rs",
        "reader/shell/Cargo.toml",
        "reader/shell/src/lib.rs",
        "reader/shell/src/browser.rs",
        "reader/shell/src/cloudink.rs",
        "reader/shell/src/cloudink_view.rs",
    ];
    let mut latest_input = std::time::SystemTime::UNIX_EPOCH;
    for path in inputs {
        println!("cargo::rerun-if-changed={path}");
        latest_input = latest_input.max(fs::metadata(path)?.modified()?);
    }
    let directory = Path::new("target/reader-assets/reader/shell");
    println!("cargo::rerun-if-changed={}", directory.display());
    if ["start.js", "shell.js", "shell_bg.wasm"]
        .iter()
        .all(|name| {
            fs::metadata(directory.join(name)).is_ok_and(|file| {
                file.is_file()
                    && file.len() > 0
                    && file.modified().is_ok_and(|built| built >= latest_input)
            })
        })
    {
        println!("cargo::rustc-cfg=reader_shell_assets");
    }
    Ok(())
}
