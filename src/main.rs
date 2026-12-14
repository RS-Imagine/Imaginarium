use imaginarium::{content, theme};
use std::{env, fs, io, path::Path, process::Command};

#[path = "studio/live_assets.rs"]
mod live_assets;

fn main() -> io::Result<()> {
    match env::args().nth(1).as_deref() {
        Some("deploy-config") => deploy_config(),
        Some("reader-assets") => reader_assets(),
        Some("studio") if env::args().nth(2).as_deref() == Some("build-preview") => {
            live_assets::build()
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "reader-assets | studio build-preview | deploy-config",
        )),
    }
}

// Generate beside the checked-in config so module and asset paths stay relative
// to the repository root. Preserve the name and bindings chosen at import.
fn deploy_config() -> io::Result<()> {
    const DOMAIN_VAR: &str = "IMAGINARIUM_CUSTOM_DOMAIN";
    let mut config: serde_json::Value = serde_json::from_slice(&fs::read("wrangler.json")?)?;
    let domain = match env::var(DOMAIN_VAR) {
        Ok(value) => value,
        Err(env::VarError::NotPresent) => match config
            .get("vars")
            .and_then(|vars| vars.get(DOMAIN_VAR))
        {
            Some(value) => value
                .as_str()
                .ok_or_else(|| {
                    io::Error::other("wrangler.json 中的 IMAGINARIUM_CUSTOM_DOMAIN 必须是字符串。")
                })?
                .to_owned(),
            None => String::new(),
        },
        Err(env::VarError::NotUnicode(_)) => {
            return Err(io::Error::other(
                "IMAGINARIUM_CUSTOM_DOMAIN 必须为 ASCII 域名",
            ));
        }
    }
    .to_ascii_lowercase();
    if config.get("route").is_some() || config.get("routes").is_some() {
        return Err(io::Error::other("检测到已有路由，请先核对部署配置。"));
    }
    config["preview_urls"] = false.into();
    config["workers_dev"] = domain.is_empty().into();
    if !domain.is_empty() {
        let valid = domain.len() <= 253
            && domain != "workers.dev"
            && !domain.ends_with(".workers.dev")
            && domain.rsplit_once('.').is_some_and(|(_, tld)| {
                tld.len() >= 2
                    && tld.bytes().all(|b| b.is_ascii_alphabetic())
                    && !matches!(tld, "invalid" | "localhost" | "local" | "test" | "example")
            })
            && domain.split('.').all(|label| {
                (1..=63).contains(&label.len())
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        if !valid {
            return Err(io::Error::other(
                "IMAGINARIUM_CUSTOM_DOMAIN 只能填写单个 ASCII 域名，不含协议、通配符、端口或路径。",
            ));
        }
        config["routes"] = serde_json::json!([{"pattern": domain, "custom_domain": true}]);
    }
    fs::write("wrangler.deploy.json", serde_json::to_vec_pretty(&config)?)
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
        root.join(theme::GLASS_FILTER_PATH.trim_start_matches('/')),
        theme::glass_optics(),
    )?;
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
