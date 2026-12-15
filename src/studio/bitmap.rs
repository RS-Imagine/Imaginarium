//! Common Windows icons: a directory of independent PNGs and/or uncompressed
//! DIBs. Never hand an unrestricted directory offset or claimed size to a decoder.
use std::io::Cursor;

fn le16(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        data.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn le32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

pub(super) fn ico(data: &[u8]) -> Option<((u32, u32), Vec<u8>)> {
    let count = le16(data, 4)? as usize;
    if !(1..=32).contains(&count) {
        return None;
    }
    let mut end = 6 + 16 * count;
    let entries = data.get(6..end)?.chunks_exact(16);
    let mut ordered = Vec::with_capacity(count);
    for item in entries {
        let offset = le32(item, 12)? as usize;
        let len = le32(item, 8)? as usize;
        let dim = |byte: u8| if byte == 0 { 256 } else { u32::from(byte) };
        let size = (dim(item[0]), dim(item[1]));
        let bits = le16(item, 6)?;
        if !matches!(item[3], 0 | 255) || le16(item, 4)? > 1 || bits > 64 || len == 0 {
            return None;
        }
        ordered.push((offset, len, size, bits));
    }
    ordered.sort_unstable();
    let mut best = None;
    let mut score = (0, 0);
    for (start, len, (w, h), bits) in ordered {
        // No shared/overlapping extents, hidden payloads or unbounded gaps.
        let gap = data.get(end..start)?;
        if gap.len() > 3 || gap.iter().any(|&n| n != 0) {
            return None;
        }
        end = start.checked_add(len)?;
        let part = data.get(start..end)?;
        let pixels = if part.starts_with(b"\x89PNG\r\n\x1a\n") {
            if super::png(part)? != (w, h) {
                return None;
            }
            decode_png(part)?
        } else {
            let dib = parse(part, true)?;
            if dib.size != (w, h) {
                return None;
            }
            dib.rgba()?
        };
        if (w * h, bits) > score {
            score = (w * h, bits);
            best = Some(((w, h), pixels));
        }
    }
    if end == data.len() { best } else { None }
}

// The BMP file header wraps the same DIB, without a separate 1-bit AND mask.
pub(crate) fn bmp(data: &[u8]) -> Option<Dib<'_>> {
    let body = data.get(14..)?;
    let dib = parse(body, false)?;
    if le32(data, 2)? as usize != data.len() || le32(data, 10)? as usize != 54 + dib.palette.len() {
        return None;
    }
    Some(dib)
}

pub(crate) struct Dib<'a> {
    pub size: (u32, u32),
    bits: usize,
    palette: &'a [u8],
    color: &'a [u8],
    mask: &'a [u8],
    icon: bool,
    top_down: bool,
}

fn stride(width: usize, bits: usize) -> usize {
    (width * bits).div_ceil(32) * 4
}

fn parse(data: &[u8], icon: bool) -> Option<Dib<'_>> {
    let w = le32(data, 4)?;
    let rows = le32(data, 8)? as i32;
    let h = if icon {
        rows.unsigned_abs() / 2
    } else {
        rows.unsigned_abs()
    };
    let bits = le16(data, 14)? as usize;
    if le32(data, 0)? != 40
        || le16(data, 12)? != 1
        || le32(data, 16)? != 0
        || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32)
        || !super::bounded((w, h))
        || (icon && (rows <= 0 || rows % 2 != 0 || w > 256 || h > 256))
    {
        return None;
    }
    let used = le32(data, 32)? as usize;
    let max = if bits <= 8 { 1 << bits } else { 0 };
    if used > max {
        return None;
    }
    let offset = 40 + 4 * if used == 0 { max } else { used };
    let end = offset + stride(w as usize, bits) * h as usize;
    let mask = data.get(end..)?;
    let expected = if icon {
        stride(w as usize, 1) * h as usize
    } else {
        0
    };
    if mask.len() != expected && !(bits == 32 && mask.is_empty()) {
        return None;
    }
    Some(Dib {
        size: (w, h),
        bits,
        palette: data.get(40..offset)?,
        color: data.get(offset..end)?,
        mask,
        icon,
        top_down: rows < 0,
    })
}

impl Dib<'_> {
    // The caller has already checked icon dimensions. Gallery-only BMP uploads
    // need not allocate a second, potentially large, pixel buffer.
    pub(crate) fn rgba(&self) -> Option<Vec<u8>> {
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let alpha = self.icon && self.bits == 32 && self.color.chunks_exact(4).any(|p| p[3] != 0);
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let sy = if self.top_down { y } else { h - 1 - y };
            let row = self.color.get(sy * stride(w, self.bits)..)?;
            for x in 0..w {
                let [b, g, r, a] = match self.bits {
                    32 => row.get(4 * x..4 * x + 4)?.try_into().ok()?,
                    24 => [row[3 * x], row[3 * x + 1], row[3 * x + 2], 255],
                    16 => {
                        let rgb = le16(row, 2 * x)?;
                        let channel = |v: u32| ((v & 31) * 255 / 31) as u8;
                        [channel(rgb), channel(rgb >> 5), channel(rgb >> 10), 255]
                    }
                    n => {
                        let index =
                            (usize::from(row[x * n / 8]) >> (8 - n - (x * n) % 8)) & ((1 << n) - 1);
                        self.palette
                            .get(index * 4..index * 4 + 4)?
                            .try_into()
                            .ok()?
                    }
                };
                let a = if alpha {
                    a
                } else if !self.mask.is_empty()
                    && self.mask[sy * stride(w, 1) + x / 8] & (0x80 >> (x % 8)) != 0
                {
                    0
                } else {
                    255
                };
                pixels.extend([r, g, b, a]);
            }
        }
        Some(pixels)
    }
}

pub(crate) fn decode_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 8 << 20 });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.ignore_checksums(false);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if !super::icon_size((width, height)) || reader.info().animation_control.is_some() {
        return None;
    }
    let mut output = vec![0; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut output).ok()?;
    reader.finish().ok()?;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    let raw = &output[..frame.buffer_size()];
    match frame.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(raw),
        png::ColorType::Rgb => raw
            .chunks_exact(3)
            .for_each(|p| rgba.extend([p[0], p[1], p[2], 255])),
        png::ColorType::GrayscaleAlpha => raw
            .chunks_exact(2)
            .for_each(|p| rgba.extend([p[0], p[0], p[0], p[1]])),
        png::ColorType::Grayscale => raw.iter().for_each(|p| rgba.extend([*p, *p, *p, 255])),
        png::ColorType::Indexed => return None,
    }
    (rgba.len() == (width * height * 4) as usize).then_some(rgba)
}
