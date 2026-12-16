//! Bounded container inspection, not a replacement for the browser's pixel decoder.
#[cfg(not(feature = "studio-live-client"))]
#[path = "bitmap.rs"]
pub(crate) mod bitmap;

pub(crate) const MAX_ICON: usize = 50 * 1024;
pub(crate) const MAX_FILE: usize = 10 * 1024 * 1024;
#[cfg(not(feature = "studio-live-client"))]
const MAX_SIDE: u32 = 12_288;
#[cfg(not(feature = "studio-live-client"))]
pub(crate) const JPEG_LAYOUT_PREFIX: u64 = 256 * 1024;
#[cfg(not(feature = "studio-live-client"))]
pub(crate) const ICON_ACCEPT: &str = "image/png,image/jpeg,image/webp,image/gif,image/bmp,image/x-icon,image/vnd.microsoft.icon,.ico";
#[cfg(not(feature = "studio-live-client"))]
pub(crate) const ACCEPT: &str = "image/png,image/jpeg,image/webp,image/gif,image/bmp,image/x-icon,image/vnd.microsoft.icon,.ico,image/avif";
#[cfg(not(feature = "studio-live-client"))]
pub(crate) const RULES: &str = "PNG、JPEG、GIF、WebP、ICO、无压缩 BMP 或静态 AVIF。单张 ≤ 10 MiB，长边 ≤ 12,288 像素且 ≤ 5,000 万像素。动图最多 240 帧，画布累计 ≤ 1 亿像素。原图可能包含拍摄位置。";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
    Avif,
    Ico,
    Bmp,
}

impl ImageFormat {
    #[cfg(not(feature = "studio-live-client"))]
    pub(crate) const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Avif => "avif",
            Self::Ico => "ico",
            Self::Bmp => "bmp",
        }
    }

    #[cfg(not(feature = "studio-live-client"))]
    pub(crate) const fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
            Self::Avif => "image/avif",
            Self::Ico => "image/vnd.microsoft.icon",
            Self::Bmp => "image/bmp",
        }
    }

    pub(crate) fn from_ext(ext: &str) -> Option<Self> {
        match ext {
            "png" => Some(Self::Png),
            "jpg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "gif" => Some(Self::Gif),
            "avif" => Some(Self::Avif),
            "ico" => Some(Self::Ico),
            "bmp" => Some(Self::Bmp),
            _ => None,
        }
    }

    #[cfg(not(feature = "studio-live-client"))]
    pub(crate) fn accepts(self, declared: &str) -> bool {
        declared == self.mime()
            || matches!(declared, "" | "application/octet-stream")
            || (self == Self::Jpeg && declared == "image/jpg")
            || (self == Self::Ico
                && matches!(
                    declared,
                    "image/x-icon" | "image/ico" | "image/icon" | "image/x-ico"
                ))
            || (self == Self::Bmp && matches!(declared, "image/x-bmp" | "image/x-ms-bmp"))
    }
}

#[cfg(not(feature = "studio-live-client"))]
pub(crate) fn icon_size((w, h): (u32, u32)) -> bool {
    (1..=1024).contains(&w) && (1..=1024).contains(&h) && w * h <= 512 * 512
}

#[cfg(not(feature = "studio-live-client"))]
pub(crate) struct Inspection {
    pub format: ImageFormat,
    pub size: (u32, u32),
    // ICO validates every subimage. Reuse the largest decoded entry for the icon.
    pub ico_pixels: Option<Vec<u8>>,
}

#[cfg(not(feature = "studio-live-client"))]
pub(crate) fn inspect(bytes: &[u8]) -> Option<Inspection> {
    if bytes.len() > MAX_FILE {
        return None;
    }
    if bytes.starts_with(b"\0\0\x01\0") {
        let (size, rgba) = bitmap::ico(bytes)?;
        return Some(Inspection {
            format: ImageFormat::Ico,
            size,
            ico_pixels: Some(rgba),
        });
    }
    let (format, dimensions) = if bytes.starts_with(b"BM") {
        (ImageFormat::Bmp, bitmap::bmp(bytes)?.size)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageFormat::Png, png(bytes)?)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        (ImageFormat::Jpeg, jpeg(bytes)?)
    } else if bytes.starts_with(b"RIFF") {
        (ImageFormat::Webp, webp(bytes)?)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        (ImageFormat::Gif, gif(bytes)?)
    } else if bytes.get(4..8) == Some(b"ftyp") {
        (ImageFormat::Avif, avif(bytes)?)
    } else {
        return None;
    };
    bounded(dimensions).then_some(Inspection {
        format,
        size: dimensions,
        ico_pixels: None,
    })
}

#[cfg(not(feature = "studio-live-client"))]
pub(crate) fn bounded((width, height): (u32, u32)) -> bool {
    (1..=MAX_SIDE).contains(&width)
        && (1..=MAX_SIDE).contains(&height)
        && u64::from(width) * u64::from(height) <= 50_000_000
}

// Dimensions written into HTML are display dimensions, not unrotated camera
// dimensions. Skip formats where the browser may select or transform a frame.
#[cfg(not(feature = "studio-live-client"))]
pub(crate) fn layout_size(
    format: ImageFormat,
    size: (u32, u32),
    bytes: &[u8],
) -> Option<(u32, u32)> {
    use image::metadata::Orientation;
    if !bounded(size) {
        return None;
    }
    let exif = match format {
        ImageFormat::Gif | ImageFormat::Bmp => return Some(size),
        ImageFormat::Jpeg => jpeg_exif(&bytes[..bytes.len().min(JPEG_LAYOUT_PREFIX as usize)])?,
        ImageFormat::Png => chunk_exif(bytes.get(8..)?, b"eXIf", false)?,
        ImageFormat::Webp => chunk_exif(bytes.get(12..)?, b"EXIF", true)?,
        ImageFormat::Avif | ImageFormat::Ico => return None,
    };
    let orientation = match exif {
        Some(data) => Orientation::from_exif_chunk(data.strip_prefix(b"Exif\0\0").unwrap_or(data))?,
        None => Orientation::NoTransforms,
    };
    Some(match orientation {
        Orientation::Rotate90
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270
        | Orientation::Rotate270FlipH => (size.1, size.0),
        _ => size,
    })
}

#[cfg(not(feature = "studio-live-client"))]
fn jpeg_exif(mut bytes: &[u8]) -> Option<Option<&[u8]>> {
    bytes = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut exif = None;
    // Only trust complete headers up to the first scan; do not read pixels.
    loop {
        bytes = bytes.strip_prefix(&[0xff])?;
        while let Some(rest) = bytes.strip_prefix(&[0xff]) {
            bytes = rest;
        }
        let (&tag, rest) = bytes.split_first()?;
        let len = u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) as usize;
        let data = rest.get(2..len)?;
        if tag == 0xda {
            return Some(exif);
        }
        if tag == 0xe1 && data.starts_with(b"Exif\0\0") && exif.replace(data).is_some() {
            return None;
        }
        bytes = rest.get(len..)?;
    }
}

#[cfg(not(feature = "studio-live-client"))]
fn chunk_exif<'a>(mut bytes: &'a [u8], name: &[u8; 4], webp: bool) -> Option<Option<&'a [u8]>> {
    let mut exif = None;
    // PNG appends a CRC; RIFF pads odd chunk lengths to an even boundary.
    while !bytes.is_empty() {
        let (tag, count) = if webp {
            (
                bytes.get(..4)?,
                u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?),
            )
        } else {
            (
                bytes.get(4..8)?,
                u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?),
            )
        };
        let end = 8usize.checked_add(count as usize)?;
        if tag == name && exif.replace(bytes.get(8..end)?).is_some() {
            return None;
        }
        bytes = bytes.get(end.checked_add(if webp { (count % 2) as usize } else { 4 })?..)?;
    }
    Some(exif)
}

#[cfg(not(feature = "studio-live-client"))]
fn animation((w, h): (u32, u32), frames: u32) -> bool {
    bounded((w, h))
        && (1..=240).contains(&frames)
        && u64::from(w) * u64::from(h) * u64::from(frames) <= 100_000_000
}

#[cfg(not(feature = "studio-live-client"))]
fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut chunks = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    if chunks.get(..8)? != b"\0\0\0\x0dIHDR" {
        return None;
    }
    let width = u32::from_be_bytes(chunks.get(8..12)?.try_into().ok()?);
    let height = u32::from_be_bytes(chunks.get(12..16)?.try_into().ok()?);
    let mut data = false;
    let mut animated = None;
    let mut frames = 0;
    for _ in 0..4096 {
        let len = u32::from_be_bytes(chunks.get(..4)?.try_into().ok()?) as usize;
        let tag = chunks.get(4..8)?;
        let span = len.checked_add(12)?;
        let remainder = chunks.get(span..)?;
        if tag == b"IEND" {
            return (data
                && animated.unwrap_or(0) == frames
                && chunks == b"\0\0\0\0IEND\xaeB\x60\x82")
                .then_some((width, height));
        }
        if tag == b"acTL" {
            let count = u32::from_be_bytes(chunks.get(8..12)?.try_into().ok()?);
            if data || len != 8 || animated.is_some() || !animation((width, height), count) {
                return None;
            }
            animated = Some(count);
        } else if tag == b"fcTL" {
            frames += 1;
            if len != 26 || frames > animated? {
                return None;
            }
        }
        data |= tag == b"IDAT" && len > 0;
        chunks = remainder;
    }
    None
}

#[cfg(not(feature = "studio-live-client"))]
fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut input = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut frame = None;
    let (mut scanning, mut had_scan, mut scan_data) = (false, false, false);
    // The cursor always advances, including over stuffed bytes and restart markers.
    for _ in 0..bytes.len() {
        if scanning {
            let start = input.iter().position(|&b| b == 0xff)?;
            scan_data |= start > 0;
            input = &input[start..];
        }
        input = input.strip_prefix(&[0xff])?;
        while let Some(rest) = input.strip_prefix(&[0xff]) {
            input = rest;
        }
        let (&tag, rest) = input.split_first()?;
        input = rest;
        if scanning && (tag == 0 || (0xd0..=0xd7).contains(&tag)) {
            scan_data |= tag == 0;
            continue;
        }
        scanning = false;
        if tag == 0xd9 {
            return (had_scan && scan_data && input.is_empty()).then_some(frame?);
        }
        if matches!(tag, 0 | 0xd0..=0xd8 | 0x01) {
            return None;
        }
        let len = usize::from(u16::from_be_bytes(input.get(..2)?.try_into().ok()?));
        let segment = input.get(2..len)?;
        input = input.get(len..)?;
        if matches!(tag, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            // Keep ordinary 8-bit baseline/extended/progressive photographic JPEG.
            if frame.is_some() || !matches!(tag, 0xc0..=0xc2) || segment.first() != Some(&8) {
                return None;
            }
            let components = usize::from(*segment.get(5)?);
            if !matches!(components, 1 | 3 | 4) || segment.len() != 6 + 3 * components {
                return None;
            }
            let height = u32::from(u16::from_be_bytes(segment.get(1..3)?.try_into().ok()?));
            let width = u32::from(u16::from_be_bytes(segment.get(3..5)?.try_into().ok()?));
            frame = Some((width, height));
        } else if tag == 0xda {
            frame?;
            let components = usize::from(*segment.first()?);
            if !(1..=4).contains(&components) || segment.len() != 4 + 2 * components {
                return None;
            }
            had_scan = true;
            scanning = true;
        }
    }
    None
}

#[cfg(not(feature = "studio-live-client"))]
fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    // RIFF size excludes its own 8-byte header. Reject trailing content.
    let length = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
    if length.checked_add(8)? != bytes.len() || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    webp_frame(bytes.get(12..)?, true)
}

#[cfg(not(feature = "studio-live-client"))]
fn webp_frame(mut chunks: &[u8], outer: bool) -> Option<(u32, u32)> {
    let u24 = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], 0]);
    let mut canvas = None;
    let mut bitstream = None;
    let (mut animated, mut settings, mut frames) = (false, false, 0);
    for index in 0..512 {
        if chunks.is_empty() {
            if animated {
                return (settings && frames != 0).then_some(canvas?);
            }
            let dimensions = bitstream?;
            return canvas
                .is_none_or(|value| value == dimensions)
                .then_some(dimensions);
        }
        let tag = chunks.get(..4)?;
        let len = u32::from_le_bytes(chunks.get(4..8)?.try_into().ok()?) as usize;
        let end = 8usize.checked_add(len)?;
        let body = chunks.get(8..end)?;
        if len % 2 == 1 && chunks.get(end) != Some(&0) {
            return None;
        }
        chunks = chunks.get(end.checked_add(len % 2)?..)?;
        match tag {
            b"ANIM" => {
                if !animated || settings || len != 6 {
                    return None;
                }
                settings = true;
            }
            b"ANMF" => {
                if !settings || len < 16 || body[15] & 0xfc != 0 {
                    return None;
                }
                let (w, h) = canvas?;
                let frame = (1 + u24(&body[6..9]), 1 + u24(&body[9..12]));
                frames += 1;
                if !animation((w, h), frames)
                    || 2 * u24(&body[..3]) + frame.0 > w
                    || 2 * u24(&body[3..6]) + frame.1 > h
                    || webp_frame(&body[16..], false)? != frame
                {
                    return None;
                }
            }
            b"VP8X" => {
                if !outer
                    || index != 0
                    || len != 10
                    || body[0] & 0xc1 != 0
                    || body[1..4] != [0, 0, 0]
                {
                    return None;
                }
                animated = body[0] & 2 != 0;
                canvas = Some((1 + u24(&body[4..7]), 1 + u24(&body[7..10])));
            }
            b"VP8 " | b"VP8L" => {
                if animated || bitstream.is_some() {
                    return None;
                }
                bitstream = Some(if tag == b"VP8 " {
                    if len <= 10 || body[0] & 1 != 0 || body[3..6] != [0x9d, 0x01, 0x2a] {
                        return None;
                    }
                    let width = u16::from_le_bytes(body[6..8].try_into().ok()?) & 0x3fff;
                    let height = u16::from_le_bytes(body[8..10].try_into().ok()?) & 0x3fff;
                    (u32::from(width), u32::from(height))
                } else {
                    if len <= 5 || body[0] != 0x2f {
                        return None;
                    }
                    let value = u32::from_le_bytes(body[1..5].try_into().ok()?);
                    if value >> 29 != 0 {
                        return None;
                    }
                    ((value & 0x3fff) + 1, ((value >> 14) & 0x3fff) + 1)
                });
            }
            _ => {}
        }
    }
    None
}

// Keep GIFs bounded by canvas and total decoded frame area as well as file size.
#[cfg(not(feature = "studio-live-client"))]
fn gif(bytes: &[u8]) -> Option<(u32, u32)> {
    fn le16(input: &[u8], at: usize) -> Option<u32> {
        Some(u32::from(u16::from_le_bytes(
            input.get(at..at + 2)?.try_into().ok()?,
        )))
    }
    fn table(input: &[u8], flags: u8) -> Option<&[u8]> {
        let size = if flags & 0x80 == 0 {
            0
        } else {
            3usize << ((flags & 7) + 1)
        };
        input.get(size..)
    }
    fn sub_blocks(mut input: &[u8]) -> Option<(&[u8], bool)> {
        let mut data = false;
        loop {
            let (&length, tail) = input.split_first()?;
            if length == 0 {
                return Some((tail, data));
            }
            input = tail.get(usize::from(length)..)?;
            data = true;
        }
    }
    let width = le16(bytes, 6)?;
    let height = le16(bytes, 8)?;
    if !bounded((width, height)) {
        return None;
    }
    let global = *bytes.get(10)?;
    let mut input = table(bytes.get(13..)?, global)?;
    let mut frames = 0u32;
    while let Some((&tag, rest)) = input.split_first() {
        input = rest;
        match tag {
            0x3b => return (frames != 0 && input.is_empty()).then_some((width, height)),
            0x21 => {
                // Skip optional extensions using their length-delimited sub-blocks.
                input = sub_blocks(input.get(1..)?)?.0;
            }
            0x2c => {
                let (x, y, w, h) = (
                    le16(input, 0)?,
                    le16(input, 2)?,
                    le16(input, 4)?,
                    le16(input, 6)?,
                );
                if w == 0 || h == 0 || x + w > width || y + h > height {
                    return None;
                }
                let local = *input.get(8)?;
                if (local | global) & 0x80 == 0 {
                    return None;
                }
                let data = table(input.get(9..)?, local)?;
                let (&lzw, rest) = data.split_first()?;
                if !(2..=8).contains(&lzw) {
                    return None;
                }
                let (tail, nonempty) = sub_blocks(rest)?;
                frames += 1;
                if !nonempty || !animation((width, height), frames) {
                    return None;
                }
                input = tail;
            }
            _ => return None,
        }
    }
    None
}

// Static AV1 image items only. Parse bounded ISO BMFF box boundaries instead
// of searching the payload for magic strings or trusting a file extension.
// Sequences, grids, external references and uncommon large-size boxes are not
// accepted. This verifies the container, not the AV1 compressed pixel stream.
#[cfg(not(feature = "studio-live-client"))]
fn avif(bytes: &[u8]) -> Option<(u32, u32)> {
    fn number(input: &[u8]) -> Option<u32> {
        Some(u32::from_be_bytes(input.get(..4)?.try_into().ok()?))
    }
    fn boxes(mut input: &[u8]) -> Option<Vec<(&[u8], &[u8])>> {
        let mut result = Vec::new();
        while !input.is_empty() {
            if result.len() == 128 {
                return None;
            }
            let end = number(input)? as usize;
            result.push((input.get(4..8)?, input.get(8..end)?));
            input = input.get(end..)?;
        }
        Some(result)
    }
    fn one<'a>(items: &[(&[u8], &'a [u8])], name: &[u8]) -> Option<&'a [u8]> {
        let mut values = items.iter().filter(|(tag, _)| *tag == name);
        let value = values.next()?.1;
        values.next().is_none().then_some(value)
    }
    let top = boxes(bytes)?;
    let brand = one(&top, b"ftyp")?;
    if brand.get(..4)? != b"avif"
        || brand.len() < 12
        || !brand.len().is_multiple_of(4)
        || brand[8..].chunks_exact(4).any(|tag| tag == b"avis")
        || top.iter().any(|(tag, _)| *tag == b"moov")
        || one(&top, b"mdat")?.len() < 4
    {
        return None;
    }
    let meta = boxes(one(&top, b"meta")?.get(4..)?)?;
    if one(&meta, b"hdlr")?.get(8..12)? != b"pict"
        || one(&meta, b"iloc")?.len() < 8
        || meta.iter().any(|(tag, _)| *tag == b"dinf")
    {
        return None;
    }
    let primary = one(&meta, b"pitm")?;
    let info = one(&meta, b"iinf")?;
    let entries = boxes(info.get(if *info.first()? == 0 { 6 } else { 8 }..)?)?;
    if !entries.iter().any(|(tag, item)| {
        *tag == b"infe"
            && item.first() == Some(&2)
            && item
                .get(4..6)
                .is_some_and(|id| primary.get(4..6) == Some(id))
            && item.get(8..12) == Some(b"av01")
    }) {
        return None;
    }
    let properties = boxes(one(&meta, b"iprp")?)?;
    one(&properties, b"ipma")?;
    let mut dimensions = None;
    let mut has_config = false;
    for (tag, body) in boxes(one(&properties, b"ipco")?)? {
        if tag == b"ispe" {
            let size = (number(body.get(4..)?)?, number(body.get(8..)?)?);
            if !bounded(size) || dimensions.is_some_and(|s| s != size) {
                return None;
            }
            dimensions = Some(size);
        } else if tag == b"av1C" {
            has_config |= body.len() >= 4 && body[0] == 0x81;
        }
    }
    has_config.then_some(dimensions?)
}
