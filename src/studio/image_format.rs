//! Bounded container inspection, not a replacement for the browser's pixel decoder.
#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
pub(crate) const MAX_FILE: usize = 2 * 1024 * 1024;
#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
const MAX_SIDE: u32 = 2048;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl ImageFormat {
    #[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
    pub(crate) const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }

    #[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
    pub(crate) const fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }

    pub(crate) fn from_ext(ext: &str) -> Option<Self> {
        match ext {
            "png" => Some(Self::Png),
            "jpg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "gif" => Some(Self::Gif),
            _ => None,
        }
    }

    #[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
    pub(crate) fn accepts(self, declared: &str) -> bool {
        declared == self.mime()
            || matches!(declared, "" | "application/octet-stream")
            || (self == Self::Jpeg && declared == "image/jpg")
    }
}

#[cfg(any(test, all(target_arch = "wasm32", not(feature = "studio-live-client"))))]
pub(crate) fn inspect(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.len() > MAX_FILE {
        return None;
    }
    let (format, dimensions) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageFormat::Png, png(bytes, 256, false)?)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        (ImageFormat::Jpeg, jpeg(bytes, usize::MAX)?)
    } else if bytes.starts_with(b"RIFF") {
        (ImageFormat::Webp, webp(bytes)?)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        (ImageFormat::Gif, gif(bytes)?)
    } else {
        return None;
    };
    bounded(dimensions).then_some(format)
}

#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
fn bounded((width, height): (u32, u32)) -> bool {
    (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height)
}

#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
fn png(bytes: &[u8], max_chunks: usize, static_only: bool) -> Option<(u32, u32)> {
    let mut chunks = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    if chunks.get(..8)? != b"\0\0\0\x0dIHDR" {
        return None;
    }
    let width = u32::from_be_bytes(chunks.get(8..12)?.try_into().ok()?);
    let height = u32::from_be_bytes(chunks.get(12..16)?.try_into().ok()?);
    let mut data = false;
    for _ in 0..max_chunks {
        let len = u32::from_be_bytes(chunks.get(..4)?.try_into().ok()?) as usize;
        let tag = chunks.get(4..8)?;
        let span = len.checked_add(12)?;
        let remainder = chunks.get(span..)?;
        if static_only && matches!(tag, b"acTL" | b"fcTL" | b"fdAT") {
            return None;
        }
        if tag == b"IEND" {
            return (data && chunks == b"\0\0\0\0IEND\xaeB\x60\x82").then_some((width, height));
        }
        data |= tag == b"IDAT" && len > 0;
        chunks = remainder;
    }
    None
}

#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
fn jpeg(bytes: &[u8], max_markers: usize) -> Option<(u32, u32)> {
    let mut input = bytes.strip_prefix(&[0xff, 0xd8])?;
    let mut frame = None;
    let (mut scanning, mut had_scan, mut scan_data) = (false, false, false);
    // The cursor always advances, including over stuffed bytes and restart markers.
    for _ in 0..max_markers {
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

#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
fn webp(bytes: &[u8]) -> Option<(u32, u32)> {
    // RIFF size excludes its own 8-byte header. Reject trailing content.
    let length = u32::from_le_bytes(bytes.get(4..8)?.try_into().ok()?) as usize;
    if length.checked_add(8)? != bytes.len() || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let mut chunks = bytes.get(12..)?;
    let mut canvas = None;
    let mut bitstream = None;
    for index in 0..64 {
        if chunks.is_empty() {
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
            b"ANIM" | b"ANMF" => return None,
            b"VP8X" => {
                if index != 0 || len != 10 || body[0] & 0xc3 != 0 || body[1..4] != [0, 0, 0] {
                    return None;
                }
                let size = |s: &[u8]| 1 + u32::from_le_bytes([s[0], s[1], s[2], 0]);
                canvas = Some((size(&body[4..7]), size(&body[7..10])));
            }
            b"VP8 " | b"VP8L" => {
                if bitstream.is_some() {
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
#[cfg(any(test, not(all(target_arch = "wasm32", feature = "studio-live-client"))))]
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
                if !nonempty || frames > 60 || frames * width * height > 32_000_000 {
                    return None;
                }
                input = tail;
            }
            _ => return None,
        }
    }
    None
}

// CloudInk's pinned worker checks exactly 10 MiB when uploading an original.
// This native-only policy does not participate in Studio uploads or any Worker
// image response. Independently bound dimensions/work; keep original GIF
// constraints because its decoded cost is frame count × canvas area.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const MAX_LEGACY_ORIGINAL: usize = 10 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_LEGACY_SIDE: u32 = 8_192;
#[cfg(not(target_arch = "wasm32"))]
const MAX_LEGACY_PIXELS: u32 = 32_000_000;
#[cfg(not(target_arch = "wasm32"))]
const MAX_LEGACY_PNG_ALLOC: usize = 8 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_LEGACY_PNG_SCAN: usize = 128 * 1024 * 1024;

/// JPEG/WebP/GIF checks here attest the bounded container, not full pixel
/// decoding. PNG is additionally decompressed and verified a row at a time.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn inspect_legacy_large(bytes: &[u8]) -> Option<(ImageFormat, (u32, u32))> {
    if bytes.len() > MAX_LEGACY_ORIGINAL {
        return None;
    }
    let (format, dimensions) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageFormat::Png, png(bytes, 4_096, true)?)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        // Include room for thousands of real JPEG restart markers without
        // letting a 10 MiB marker-only stream issue millions of iterations.
        (ImageFormat::Jpeg, jpeg(bytes, 262_144)?)
    } else if bytes.starts_with(b"RIFF") {
        (ImageFormat::Webp, webp(bytes)?)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        if bytes.len() > MAX_FILE {
            return None;
        }
        return Some((ImageFormat::Gif, gif(bytes)?));
    } else {
        return None;
    };
    let (width, height) = dimensions;
    if !(1..=MAX_LEGACY_SIDE).contains(&width)
        || !(1..=MAX_LEGACY_SIDE).contains(&height)
        || width.checked_mul(height)? > MAX_LEGACY_PIXELS
    {
        return None;
    }
    if format == ImageFormat::Png {
        validate_legacy_png_pixels(bytes, dimensions)?;
    }
    Some((format, dimensions))
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_legacy_png_pixels(bytes: &[u8], (width, height): (u32, u32)) -> Option<()> {
    let limits = png::Limits {
        bytes: MAX_LEGACY_PNG_ALLOC,
    };
    let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(bytes), limits);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let mut reader = decoder.read_info().ok()?;
    // Check anticipated scan cost before any full decode. Then meter the
    // real work too, including scanline filters and interlaced rows.
    let nominal = reader
        .output_line_size(width)?
        .checked_add(1)?
        .checked_mul(height as usize)?;
    if nominal > MAX_LEGACY_PNG_SCAN || reader.info().animation_control.is_some() {
        return None;
    }
    let mut scanned = 0usize;
    while let Some(row) = reader.next_row().ok()? {
        scanned = scanned.checked_add(row.data().len().checked_add(1)?)?;
        if scanned > MAX_LEGACY_PNG_SCAN {
            return None;
        }
    }
    reader.finish().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_is_tied_to_canonical_extension() {
        for kind in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Webp,
            ImageFormat::Gif,
        ] {
            assert_eq!(ImageFormat::from_ext(kind.ext()), Some(kind));
            assert!(kind.accepts(kind.mime()));
            assert!(!kind.accepts("text/html"));
        }
        assert_eq!(ImageFormat::from_ext("jpeg"), None);
    }

    #[test]
    fn headers_without_pixels_and_oversized_inputs_are_rejected() {
        assert_eq!(inspect(b"<svg/>"), None);
        assert_eq!(inspect(b"RIFF\x04\0\0\0WEBP"), None);
        assert_eq!(inspect(&[0xff, 0xd8, 0xff, 0xd9]), None);
        assert_eq!(inspect(&vec![0; MAX_FILE + 1]), None);
        assert!(!bounded((2049, 1)));
        assert!(bounded((2048, 2048)));
    }
}
