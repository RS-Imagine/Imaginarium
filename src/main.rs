use imaginarium::{content, theme};
use std::{env, fs, io, path::Path, process::Command};

#[path = "studio/live_assets.rs"]
mod live_assets;

fn main() -> io::Result<()> {
    match env::args().nth(1).as_deref() {
        Some("deploy-config") => deploy_config(),
        Some("reader-assets") => reader_assets(),
        #[cfg(not(target_arch = "wasm32"))]
        Some("cloudink-check") => {
            let mut args = env::args_os().skip(2);
            let usage = || {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "cloudink-check <备份.zip> [--source-origin https://旧站域名]",
                )
            };
            let path = args.next().ok_or_else(usage)?;
            let origin = match args.next() {
                None => None,
                Some(flag) if flag == "--source-origin" => {
                    let origin = args
                        .next()
                        .and_then(|v| v.into_string().ok())
                        .ok_or_else(usage)?;
                    if args.next().is_some() {
                        return Err(usage());
                    }
                    Some(origin)
                }
                Some(_) => return Err(usage()),
            };
            let input = fs::File::open(path)?;
            let report = imaginarium::cloudink_backup::inspect(input, origin.as_deref())?;
            serde_json::to_writer_pretty(io::stdout().lock(), &report)?;
            println!();
            Ok(())
        }
        #[cfg(not(target_arch = "wasm32"))]
        Some("cloudink-convert") => cloudink_convert(),
        #[cfg(not(target_arch = "wasm32"))]
        Some("cloudink-media-preflight") => cloudink_media_preflight(),
        #[cfg(not(target_arch = "wasm32"))]
        Some("imaginarium-backup-check") => {
            let mut args = env::args_os().skip(2);
            let path = args
                .next()
                .filter(|_| args.next().is_none())
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "imaginarium-backup-check <备份.zip>",
                    )
                })?;
            let input = fs::File::open(path)?;
            let report = imaginarium::imaginarium_backup::verify(input)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            serde_json::to_writer_pretty(io::stdout().lock(), &report)?;
            println!();
            Ok(())
        }
        Some("studio") if env::args().nth(2).as_deref() == Some("build-preview") => {
            live_assets::build()
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "reader-assets | studio build-preview | deploy-config | cloudink-check <备份.zip> [--source-origin https://旧站域名] | cloudink-convert <CloudInk.zip> <输出.zip> | cloudink-media-preflight <受信本地夹具目录> <新报告.json> | imaginarium-backup-check <备份.zip>",
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn cloudink_media_preflight() -> io::Result<()> {
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "cloudink-media-preflight <受信本地夹具目录> <新报告.json>",
        )
    };
    let mut args = env::args_os().skip(2);
    let fixture = args.next().ok_or_else(usage)?;
    let output = args
        .next()
        .filter(|_| args.next().is_none())
        .ok_or_else(usage)?;
    let report = imaginarium::cloudink_media_preflight::report(Path::new(&fixture))?;
    write_new_private_file(Path::new(&output), &report)?;
    println!("已写出本地媒体预检报告。未联系 R2，报告不授权在线图片读取。");
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn cloudink_convert() -> io::Result<()> {
    use imaginarium::{cloudink_convert, imaginarium_backup};
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "cloudink-convert <CloudInk.zip> <输出.zip> [--published-default-author 作者] [--allow-omit-site-settings] [--include-png-media] [--source-origin https://旧站域名]",
        )
    };
    let mut args = env::args_os().skip(2);
    let input = args.next().ok_or_else(usage)?;
    let output = args.next().ok_or_else(usage)?;
    let mut options = cloudink_convert::Options::default();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--published-default-author") if options.published_default_author.is_none() => {
                options.published_default_author = Some(
                    args.next()
                        .and_then(|arg| arg.into_string().ok())
                        .filter(|arg| !arg.trim().is_empty() && !arg.starts_with("--"))
                        .ok_or_else(usage)?,
                );
            }
            Some("--allow-omit-site-settings") if !options.allow_omit_site_settings => {
                options.allow_omit_site_settings = true;
            }
            Some("--include-png-media") if !options.include_png_media => {
                options.include_png_media = true;
            }
            Some("--source-origin") if options.source_origin.is_none() => {
                options.source_origin = Some(
                    args.next()
                        .and_then(|arg| arg.into_string().ok())
                        .ok_or_else(usage)?,
                );
            }
            _ => return Err(usage()),
        }
    }
    if options.source_origin.is_some() && !options.include_png_media {
        return Err(usage());
    }
    let bytes = cloudink_convert::convert(fs::File::open(input)?, &options)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let verified = imaginarium_backup::preview(io::Cursor::new(bytes.as_slice()))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let Some(graph) = verified.graph.filter(|graph| graph.ready) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "转换包未通过恢复预演关系校验；未写出文件。",
        ));
    };
    write_new_private_file(Path::new(&output), &bytes)?;
    println!(
        "已生成并验证离线预演包：{} 条记录，{} 条提示。未写入 Studio 或 R2。",
        verified.records.len(),
        graph.notices.len()
    );
    if options.allow_omit_site_settings {
        println!("按所选选项，未转换旧站网站设置。");
    }
    if options.include_png_media {
        println!("PNG 原图按原字节保存；未迁移同组 WebP 派生图。");
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn write_new_private_file(output: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::{io::Write, time::SystemTime};

    let dir = output.parent().unwrap_or_else(|| Path::new("."));
    let nonce = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let staging = dir.join(format!(
        ".imaginarium-convert-{}-{nonce}.tmp",
        std::process::id()
    ));
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&staging)?;
    let result = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    // Publish a complete file without ever overwriting another backup.
    let result = result.and_then(|()| fs::hard_link(&staging, output));
    let cleanup = fs::remove_file(&staging);
    result.and(cleanup)
}

#[cfg(all(test, unix))]
#[test]
fn converter_output_never_overwrites_and_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = env::temp_dir().join(format!(
        "imaginarium-convert-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let output = dir.join("backup.zip");
    write_new_private_file(&output, b"original snapshot").unwrap();
    assert_eq!(
        fs::metadata(&output).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        write_new_private_file(&output, b"new snapshot")
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&output).unwrap(), b"original snapshot");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_file(output).unwrap();
    fs::remove_dir(dir).unwrap();
}

// Generate beside the checked-in config so module and asset paths stay relative
// to the repository root. Preserve the name and bindings chosen at import.
fn deploy_config() -> io::Result<()> {
    const DOMAIN_VAR: &str = "IMAGINARIUM_CUSTOM_DOMAIN";
    const SOURCE_VAR: &str = "IMAGINARIUM_CLOUDINK_SOURCE_BUCKET";
    const EVIDENCE_VAR: &str = "IMAGINARIUM_CLOUDINK_ATTESTATION_BUCKET";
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
    let source = match env::var(SOURCE_VAR) {
        Ok(name) => name,
        Err(env::VarError::NotPresent) => String::new(),
        Err(env::VarError::NotUnicode(_)) => {
            return Err(io::Error::other("CloudInk 来源桶名称必须使用 ASCII。"));
        }
    };
    let evidence = match env::var(EVIDENCE_VAR) {
        Ok(name) => name,
        Err(env::VarError::NotPresent) => String::new(),
        Err(env::VarError::NotUnicode(_)) => {
            return Err(io::Error::other("CloudInk 校验报告桶名称必须使用 ASCII。"));
        }
    };
    configure_cloudink_buckets(&mut config, &source, &evidence)?;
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

#[cfg(test)]
#[test]
fn fresh_deployment_omits_custom_domain_var_but_keeps_explicit_opt_in_and_clear() {
    const DOMAIN: &str = "IMAGINARIUM_CUSTOM_DOMAIN";
    let base = serde_json::json!({"keep_vars":true});
    let mut fresh = base.clone();
    configure_deploy_origin(&mut fresh, None).unwrap();
    assert!(fresh.get("vars").is_none());
    assert!(fresh.get("routes").is_none());
    assert_eq!(fresh["workers_dev"], true);
    assert_eq!(fresh["preview_urls"], false);
    assert_eq!(fresh["keep_vars"], true);
    let declared = serde_json::json!({"vars":{DOMAIN:"Stored.Example.org","OTHER":"preserved"}});
    for (value, effective) in [
        (None, "stored.example.org"),
        (Some("New.Example.org"), "new.example.org"),
        (Some(""), ""),
    ] {
        let mut config = declared.clone();
        configure_deploy_origin(&mut config, value).unwrap();
        assert_eq!(config["vars"][DOMAIN], effective);
        assert_eq!(config["vars"]["OTHER"], "preserved");
        assert_eq!(config["workers_dev"], effective.is_empty());
        if effective.is_empty() {
            assert!(config.get("routes").is_none());
        } else {
            assert_eq!(
                config["routes"],
                serde_json::json!([{"pattern":effective,"custom_domain":true}])
            );
        }
    }
    let mut rejected = base.clone();
    assert!(configure_deploy_origin(&mut rejected, Some("https://not-a-host.example/")).is_err());
    assert_eq!(rejected, base);
}

fn valid_r2_bucket_name(name: &str) -> bool {
    (3..=63).contains(&name.len())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// The normal application needs one private Studio bucket. For an optional
// source binding, choose exactly one declaration: build input OR Wrangler.
// Evidence remains a separate deployment concern and never enables a route.
fn configure_cloudink_buckets(
    config: &mut serde_json::Value,
    source: &str,
    evidence: &str,
) -> io::Result<()> {
    const STUDIO: &str = "STUDIO_BUCKET";
    const SOURCE: &str = "CLOUDINK_SOURCE";
    const EVIDENCE: &str = "CLOUDINK_ATTESTATIONS";
    let mut buckets = config
        .get("r2_buckets")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .ok_or_else(|| io::Error::other("部署配置需要独立的 STUDIO_BUCKET 私有 R2 绑定。"))?;

    for (binding, input) in [(SOURCE, source), (EVIDENCE, evidence)] {
        if !input.is_empty() {
            if buckets
                .iter()
                .any(|bucket| r2_binding(bucket) == Some(binding))
            {
                return Err(io::Error::other(format!(
                    "{binding} 已在 wrangler.json 中声明；请只保留一种配置方式。"
                )));
            }
            buckets
                .push(serde_json::json!({"binding":binding, "bucket_name":input, "remote":false}));
        }
    }

    let studio = buckets
        .iter()
        .filter(|bucket| r2_binding(bucket) == Some(STUDIO))
        .collect::<Vec<_>>();
    if studio.len() != 1 || !r2_name(studio[0]).is_some_and(valid_r2_bucket_name) {
        return Err(io::Error::other(
            "部署配置需要一个有效的 STUDIO_BUCKET 私有 R2 绑定。",
        ));
    }
    let has_source = buckets
        .iter()
        .any(|bucket| r2_binding(bucket) == Some(SOURCE));
    for (index, bucket) in buckets.iter().enumerate() {
        let Some(binding @ (SOURCE | EVIDENCE)) = r2_binding(bucket) else {
            continue;
        };
        let name = r2_name(bucket)
            .filter(|name| valid_r2_bucket_name(name))
            .ok_or_else(|| io::Error::other(format!("{binding} 必须填写实际私有 R2 桶名。")))?;
        if (binding == EVIDENCE && !has_source)
            || buckets.iter().enumerate().any(|(i, other)| {
                i != index
                    && (r2_binding(other) == Some(binding)
                        || r2_name(other) == Some(name)
                        || other
                            .get("preview_bucket_name")
                            .and_then(serde_json::Value::as_str)
                            == Some(name))
            })
        {
            return Err(io::Error::other(format!(
                "{binding} 必须唯一，且不得复用 Studio、来源或其他 R2 桶。校验报告需要独立的 CloudInk 来源绑定。"
            )));
        }
        if bucket
            .get("remote")
            .is_some_and(|value| value.as_bool() != Some(false))
            || bucket.get("preview_bucket_name").is_some()
            || bucket.get("local_dev").is_some()
        {
            return Err(io::Error::other(format!(
                "{binding} 不支持远程本地调试、单独的预览桶或额外本地访问配置。"
            )));
        }
    }
    for bucket in &mut buckets {
        if matches!(r2_binding(bucket), Some(SOURCE | EVIDENCE)) {
            bucket["remote"] = false.into();
        }
    }
    config["r2_buckets"] = buckets.into();
    Ok(())
}

fn r2_binding(bucket: &serde_json::Value) -> Option<&str> {
    bucket.get("binding")?.as_str()
}

fn r2_name(bucket: &serde_json::Value) -> Option<&str> {
    bucket.get("bucket_name")?.as_str()
}

#[cfg(test)]
#[test]
fn optional_cloudink_source_keeps_studio_bucket_and_domain() {
    let mut config = serde_json::json!({
        "workers_dev": true,
        "r2_buckets":[{"binding":"STUDIO_BUCKET","bucket_name":"studio-private"}],
    });
    let original = config.clone();
    configure_cloudink_buckets(&mut config, "", "").unwrap();
    assert!(configure_cloudink_buckets(&mut config, "studio-private", "").is_err());
    assert!(configure_cloudink_buckets(&mut config, "https://bucket.example", "").is_err());
    assert_eq!(config, original);
    configure_cloudink_buckets(&mut config, "example-cloudink-storage", "").unwrap();
    assert_eq!(config["r2_buckets"][0], original["r2_buckets"][0]);
    assert_eq!(config["r2_buckets"][1]["binding"], "CLOUDINK_SOURCE");
    assert_eq!(config["r2_buckets"][1]["remote"], false);
    assert_eq!(config["workers_dev"], true);
    assert!(configure_cloudink_buckets(&mut config, "example-cloudink-storage", "").is_err());
}

#[cfg(test)]
#[test]
fn checked_in_binding_has_the_same_contract_as_the_build_input() {
    let mut config = serde_json::json!({
        "vars": {},
        "r2_buckets": [
            {"binding":"STUDIO_BUCKET","bucket_name":"studio-private"},
            {"binding":"CLOUDINK_SOURCE","bucket_name":"original-cloudink-storage"}
        ]
    });
    configure_cloudink_buckets(&mut config, "", "").unwrap();
    assert_eq!(config["r2_buckets"][1]["remote"], false);
    assert_eq!(config["vars"], serde_json::json!({}));
    for patch in [
        serde_json::json!({"remote":true}),
        serde_json::json!({"preview_bucket_name":"other-bucket"}),
        serde_json::json!({"local_dev":{}}),
        serde_json::json!({"bucket_name":"studio-private"}),
        serde_json::json!({"bucket_name":null}),
    ] {
        let mut bad = config.clone();
        bad["r2_buckets"][1]
            .as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        assert!(configure_cloudink_buckets(&mut bad, "", "").is_err());
    }
    for extra in [
        serde_json::json!({"binding":"CLOUDINK_SOURCE", "bucket_name":"other-bucket"}),
        serde_json::json!({"binding":"CUSTOM_ALIAS", "bucket_name":"original-cloudink-storage"}),
        serde_json::json!({"binding":"CUSTOM_ALIAS", "bucket_name":"other-bucket",
            "preview_bucket_name":"original-cloudink-storage"}),
        serde_json::json!({"binding":"STUDIO_BUCKET", "bucket_name":"other-bucket"}),
    ] {
        let mut bad = config.clone();
        bad["r2_buckets"].as_array_mut().unwrap().push(extra);
        assert!(configure_cloudink_buckets(&mut bad, "", "").is_err());
    }
}

#[cfg(test)]
#[test]
fn optional_attestation_storage_remains_separate_and_does_not_enable_rehearsal() {
    let mut config = serde_json::json!({
        "workers_dev": true,
        "vars": {},
        "r2_buckets":[{"binding":"STUDIO_BUCKET","bucket_name":"studio-private"}],
    });
    assert!(configure_cloudink_buckets(&mut config, "", "evidence-private").is_err());
    configure_cloudink_buckets(&mut config, "original-cloudink-storage", "").unwrap();
    let prior = config.clone();
    assert!(configure_cloudink_buckets(&mut config, "", "original-cloudink-storage").is_err());
    assert!(configure_cloudink_buckets(&mut config, "", "studio-private").is_err());
    assert!(configure_cloudink_buckets(&mut config, "", "../bad").is_err());
    assert_eq!(config, prior);
    configure_cloudink_buckets(&mut config, "", "evidence-private").unwrap();
    assert_eq!(
        config["r2_buckets"][2],
        serde_json::json!({
            "binding":"CLOUDINK_ATTESTATIONS", "bucket_name":"evidence-private", "remote":false
        })
    );
    assert_eq!(config["vars"], prior["vars"]);
    assert!(configure_cloudink_buckets(&mut config, "", "other-evidence").is_err());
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
