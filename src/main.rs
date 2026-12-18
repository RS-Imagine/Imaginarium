use imaginarium::theme;
use std::{env, fs, io, path::Path, process::Command};

#[path = "studio/live_assets.rs"]
mod live_assets;
mod reading_fonts;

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
    let domain_override = match env::var(DOMAIN_VAR) {
        Ok(value) => Some(value),
        Err(env::VarError::NotPresent) => None,
        Err(env::VarError::NotUnicode(_)) => {
            return Err(io::Error::other(
                "IMAGINARIUM_CUSTOM_DOMAIN 必须为 ASCII 域名",
            ));
        }
    };
    configure_deploy_origin(&mut config, domain_override.as_deref())?;
    validate_storage(&config)?;
    fs::write("wrangler.deploy.json", serde_json::to_vec_pretty(&config)?)
}

fn configure_deploy_origin(
    config: &mut serde_json::Value,
    domain_override: Option<&str>,
) -> io::Result<()> {
    const DOMAIN: &str = "IMAGINARIUM_CUSTOM_DOMAIN";
    let config = config
        .as_object_mut()
        .ok_or_else(|| io::Error::other("wrangler.json 必须是 JSON 对象。"))?;
    if config.contains_key("route") || config.contains_key("routes") {
        return Err(io::Error::other("检测到已有路由，请先核对部署配置。"));
    }
    let declared = config
        .get("vars")
        .map(|vars| {
            vars.as_object()
                .ok_or_else(|| io::Error::other("wrangler.json 的 vars 必须是对象。"))
        })
        .transpose()?;
    let chosen = match (domain_override, declared.and_then(|vars| vars.get(DOMAIN))) {
        (Some(value), _) => Some(value),
        (None, Some(value)) => Some(value.as_str().ok_or_else(|| {
            io::Error::other("wrangler.json 中的 IMAGINARIUM_CUSTOM_DOMAIN 必须是字符串。")
        })?),
        (None, None) => None,
    }
    .map(str::to_ascii_lowercase);
    let domain = chosen.as_deref().unwrap_or_default();
    if !domain.is_empty() && !imaginarium::deploy_origin::valid_custom_domain(domain) {
        return Err(io::Error::other(
            "IMAGINARIUM_CUSTOM_DOMAIN 只能填写单个 ASCII 域名，不含协议、通配符、端口或路径。",
        ));
    }
    config.insert("preview_urls".into(), false.into());
    config.insert("workers_dev".into(), domain.is_empty().into());
    if !domain.is_empty() {
        config.insert(
            "routes".into(),
            serde_json::json!([{"pattern":domain,"custom_domain":true}]),
        );
    }
    // A fresh Worker gets no empty dashboard row. Explicit "" is different:
    // with keep_vars it intentionally clears a previously declared runtime value.
    if let Some(domain) = chosen {
        let vars = config
            .entry("vars")
            .or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .expect("validated vars");
        vars.insert(DOMAIN.into(), domain.into());
    }
    Ok(())
}

fn valid_r2_bucket_name(name: &str) -> bool {
    (3..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn validate_storage(config: &serde_json::Value) -> io::Result<()> {
    let buckets = config["r2_buckets"].as_array().map(Vec::as_slice);
    if let Some([bucket]) = buckets
        && bucket["binding"] == "STUDIO_BUCKET"
        && bucket["bucket_name"]
            .as_str()
            .is_some_and(valid_r2_bucket_name)
        && bucket.get("remote").is_none_or(|v| v == false)
    {
        return Ok(());
    }
    Err(io::Error::other(
        "请只绑定一个有效的 STUDIO_BUCKET 私有桶，并关闭远程调试。",
    ))
}

// Replace generated assets only after the complete bundle is ready. Both
// browser builds retain the previous output if generation or renaming fails.
fn stage_assets(name: &str, generate: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    let work = target.join(format!("{name}-{}", std::process::id()));
    let stage = work.join("output");
    let backup = work.join("previous");
    let output = target.join(name);
    fs::create_dir_all(&target)?;
    fs::create_dir(&work)?;
    let result = (|| {
        generate(&stage)?;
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
    result
}

fn reader_assets() -> io::Result<()> {
    use sha2::{Digest, Sha256};

    stage_assets("reader-assets", |root| {
        let assets = root.join("assets");
        let bundle = assets.join("pending");
        fs::create_dir_all(&bundle)?;
        reading_fonts::stage(root, &bundle)?;
        build_reader_module(&bundle)?;
        let mut css = theme::stylesheet_for(theme::Surface::Reader);
        theme::article_link_title(&mut css, "h2");
        fs::write(bundle.join("theme.css"), css)?;
        // Fixed-size slots (146×44 or 40×40 plus 7px gap) stay anchored
        // to the bottom left even when the SVG viewport has fractional size.
        for (name, w, h) in [("nook.svg", 153, 51), ("nook-pair.svg", 47, 47)] {
            fs::write(
                bundle.join(name),
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="100%"><svg y="100%" overflow="visible"><path d="M0 -4096H4096V0H{}a20 20 0 0 1 -20 -20V-{}a20 20 0 0 0 -20 -20H20a20 20 0 0 1 -20 -20Z"/></svg></svg>"#,
                    w + 20,
                    h - 20
                ),
            )?;
        }
        let marker = theme::LIST_MARKER_PATH.trim_start_matches('/');
        fs::write(bundle.join(marker), theme::list_marker_stylesheet())?;
        // The filter is shared with the separately served Studio stylesheet.
        fs::write(
            root.join(theme::GLASS_FILTER_PATH.trim_start_matches('/')),
            theme::glass_optics(),
        )?;

        // Relative imports must resolve within the same version as the loader.
        // Only these public program files are immutable, never pages or media.
        let mut digest = Sha256::new();
        let mut redirects = String::new();
        let files = [
            "theme.css",
            "nook.svg",
            "nook-pair.svg",
            marker,
            "reader/shell/start.js",
            "reader/shell/shell.js",
            "reader/shell/shell_bg.wasm",
        ];
        for file in files
            .into_iter()
            .chain(["reading-serif.css", "reading-sans.css"])
        {
            let bytes = fs::read(bundle.join(file))?;
            digest.update(file.as_bytes());
            digest.update(Sha256::digest(bytes));
        }
        let hash = format!("{:x}", digest.finalize());
        fs::rename(&bundle, assets.join(&hash))?;
        let immutable = "public, max-age=31536000, immutable";
        fs::write(
            root.join("_headers"),
            format!(
                "/assets/{hash}/*\n  Cache-Control: {immutable}\n/fonts/*.woff2\n  Cache-Control: {immutable}\n"
            ),
        )?;
        // Allow stale unversioned references during the rollout.
        for file in files {
            redirects.push_str(&format!("/{file} /assets/{hash}/{file} 302\n"));
        }
        fs::write(root.join("_redirects"), redirects)
    })
}

fn build_reader_module(output: &Path) -> io::Result<()> {
    let package = "shell";
    let module = "shell";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target = root.join("target");
    let assets = output.join("reader").join(package);
    let name = format!("imaginarium-{package}");
    let profile = "browser";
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
