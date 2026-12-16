//! Stage Fontsource's unmodified WOFF2 slices and licenses, never in the Worker.
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};

pub fn stage(root: &Path, bundle: &Path) -> io::Result<()> {
    let fonts = root.join("fonts");
    fs::create_dir_all(&fonts)?;
    for style in ["serif", "sans"] {
        let name = format!("noto-{style}-sc");
        let source = Path::new("node_modules/@fontsource").join(&name);
        fs::copy(
            source.join("LICENSE"),
            fonts.join(format!("{name}-LICENSE.txt")),
        )?;
        let subsets: BTreeMap<String, String> =
            serde_json::from_slice(&fs::read(source.join("unicode.json"))?)?;
        let mut css = String::new();
        for (subset, ranges) in subsets {
            let (id, ranges) = if subset == "latin" {
                (subset, ranges)
            } else if let Some(id) = subset.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                let id = id.parse::<u16>().map_err(io::Error::other)?;
                (id.to_string(), cjk_ranges(&ranges)?)
            } else {
                continue;
            };
            if ranges.is_empty() {
                continue;
            }
            for weight in [400, 600] {
                let file = format!("{name}-{id}-{weight}-normal.woff2");
                let bytes = fs::read(source.join("files").join(file))?;
                // A theme or Wasm update must not invalidate already cached glyphs.
                let filename = format!("{:x}.woff2", Sha256::digest(&bytes));
                fs::write(fonts.join(&filename), bytes)?;
                css.push_str(&format!(
                    "@font-face{{font-family:IM-{style};font-weight:{weight};font-display:swap;\
                     src:url(/fonts/{filename}) format('woff2');unicode-range:{ranges}}}\n"
                ));
            }
        }
        fs::write(bundle.join(format!("reading-{style}.css")), css)?;
    }
    Ok(())
}

// As in CloudInk, leave emoji and symbols in the numbered slices to the OS.
fn cjk_ranges(ranges: &str) -> io::Result<String> {
    let mut kept = Vec::new();
    for range in ranges.split(',') {
        let interval = range.trim_start_matches("U+");
        let (lo, hi) = interval.split_once('-').unwrap_or((interval, interval));
        let lo = u32::from_str_radix(lo, 16).map_err(io::Error::other)?;
        let hi = u32::from_str_radix(hi, 16).map_err(io::Error::other)?;
        for (first, last) in [
            (0x2e80, 0x9fff),
            (0xf900, 0xfaff),
            (0xff00, 0xffef),
            (0x20000, 0x323af),
        ] {
            let (a, b) = (first.max(lo), last.min(hi));
            if a == b {
                kept.push(format!("U+{a:x}"));
            } else if a < b {
                kept.push(format!("U+{a:x}-{b:x}"));
            }
        }
    }
    Ok(kept.join(","))
}
