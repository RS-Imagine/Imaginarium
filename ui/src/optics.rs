//! A generated SVG optical filter for renderers that use it.
use std::{collections::BTreeMap, fmt::Write};

pub fn optics() -> String {
    // The RG channels encode the normal of a rounded rectangle. A shallow
    // center preserves legibility; the bevel gathers the surrounding scene.
    let (width, height, radius) = (96, 52, 8.);
    let mut map = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" preserveAspectRatio=\"none\"><path fill=\"#808080\" d=\"M0 0H{width}V{height}H0z\"/>"
    );
    let mut shapes = BTreeMap::<(u8, u8), String>::new();
    for y in 0..height {
        for x in 0..width {
            let px = f64::from(x) + 0.5 - f64::from(width) / 2.;
            let py = f64::from(y) + 0.5 - f64::from(height) / 2.;
            if let Some(channels) = bend(px, py, f64::from(width), f64::from(height), radius) {
                write!(shapes.entry(channels).or_default(), "M{x} {y}h1v1h-1z").unwrap();
            }
        }
    }
    for ((red, green), path) in shapes {
        write!(
            map,
            r##"<path fill="#{red:02x}{green:02x}80" d="{path}"/>"##
        )
        .unwrap();
    }
    map.push_str("</svg>");
    let encoded = uri(&map);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128"><defs><filter id="panel" x="0%" y="0%" width="100%" height="100%" primitiveUnits="objectBoundingBox" color-interpolation-filters="sRGB"><feImage href="data:image/svg+xml,{encoded}" x="0" y="0" width="1" height="1" preserveAspectRatio="none" result="normals"/><feDisplacementMap in="SourceGraphic" in2="normals" scale="0.054" xChannelSelector="R" yChannelSelector="G"/></filter></defs></svg>"##
    )
}

fn bend(px: f64, py: f64, width: f64, height: f64, radius: f64) -> Option<(u8, u8)> {
    let qx = (px.abs() - (width / 2. - radius)).max(0.);
    let qy = (py.abs() - (height / 2. - radius)).max(0.);
    let length = qx.hypot(qy);
    let edge = radius - length;
    if !(0. ..5.5).contains(&edge) || length == 0. {
        return None;
    }
    let strength = 0.85 * (std::f64::consts::PI * edge / 5.5).sin().powf(0.8);
    let encode = |value: f64| (127.5 - 127.5 * strength * value / length).round() as u8;
    Some((encode(qx * px.signum()), encode(qy * py.signum())))
}

pub(crate) fn uri(svg: &str) -> String {
    svg.bytes().fold(String::new(), |mut escaped, b| {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            escaped.push(b as char);
        } else {
            write!(escaped, "%{b:02X}").unwrap();
        }
        escaped
    })
}
