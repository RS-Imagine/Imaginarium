use imaginarium::{content, theme};
use std::{env, fs, io, path::Path, process::Command};

#[path = "studio/live_assets.rs"]
mod live_assets;

fn main() -> io::Result<()> {
    match env::args().nth(1).as_deref() {
        Some("reader-assets") => reader_assets(),
        Some("studio") if env::args().nth(2).as_deref() == Some("build-preview") => {
            live_assets::build()
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "reader-assets | studio build-preview",
        )),
    }
}

fn reader_assets() -> io::Result<()> {
    let root = Path::new("target/reader-assets");
    if root.exists() {
        fs::remove_dir_all(root)?;
    }
    fs::create_dir_all(root.join("media"))?;
    build_reader_module(root)?;
    let mut css = theme::stylesheet();
    theme::article_link_title(&mut css, "h2");
    fs::write(root.join("theme.css"), css)?;
    fs::write(
        root.join(theme::LIST_MARKER_PATH.trim_start_matches('/')),
        theme::list_marker_stylesheet(),
    )?;
    for (path, bytes) in content::PUBLIC_IMAGES {
        fs::write(root.join(path.trim_start_matches('/')), bytes)?;
    }
    Ok(())
}

fn build_reader_module(output: &Path) -> io::Result<()> {
    let package = "shell";
    let module = "shell";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target");
    let assets = output.join("reader").join(package);
    let name = format!("imaginarium-{package}");
    let profile = "reader-shell";
    let binary = name.replace('-', "_");
    let compile = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args([
            "build",
            "--locked",
            "--profile",
            profile,
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            &name,
            "--target-dir",
        ])
        .arg(&target)
        .status()?;
    if !compile.success() {
        return Err(io::Error::other(format!("{package} 无法编译。")));
    }
    let mut generator = Command::new("wasm-bindgen");
    generator.args(["--remove-name-section", "--remove-producers-section"]);
    let bindings = generator
        .arg(target.join(format!("wasm32-unknown-unknown/{profile}/{binary}.wasm")))
        .args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            module,
            "--out-dir",
        ])
        .arg(&assets)
        .status()?;
    if !bindings.success() {
        return Err(io::Error::other(format!("{package} 无法生成浏览器绑定。")));
    }
    // wasm-bindgen generates the initializer that this module loads.
    fs::write(
        assets.join("start.js"),
        format!("import init from './{module}.js';\nawait init();\n"),
    )
}
