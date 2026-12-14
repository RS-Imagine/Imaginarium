use imaginarium::theme;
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

fn reader_assets() -> io::Result<()> {
    let root = Path::new("target/reader-assets");
    if root.exists() {
        fs::remove_dir_all(root)?;
    }
    fs::create_dir_all(root)?;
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
