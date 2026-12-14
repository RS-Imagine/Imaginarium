//! Render bounded, metadata-free square PNG icons; never serve uploaded bytes as icons.
use std::io::Cursor;

pub(crate) const MAX_UPLOAD: usize = 256 * 1024;
pub(crate) const MAX_ASSET: usize = 2 * 1024 * 1024;
pub(crate) const SIZES: [u32; 4] = [32, 180, 192, 512];

pub(crate) fn variants(bytes: &[u8]) -> Option<Vec<(u32, Vec<u8>)>> {
    let (width, height, rgba) = decode(bytes)?;
    let side = width.min(height);
    let (left, top) = ((width - side) / 2, (height - side) / 2);
    SIZES
        .into_iter()
        .map(|size| {
            let mut square = Vec::with_capacity((size * size * 4) as usize);
            for y in 0..size {
                for x in 0..size {
                    if side <= size {
                        let sx = left + ((2 * x + 1) * side / (2 * size));
                        let sy = top + ((2 * y + 1) * side / (2 * size));
                        let i = ((sy * width + sx) * 4) as usize;
                        square.extend_from_slice(&rgba[i..i + 4]);
                    } else {
                        // Box-filter in premultiplied space so transparent borders
                        // do not darken the favicon as it shrinks.
                        let x0 = left + x * side / size;
                        let y0 = top + y * side / size;
                        let x1 = left + (x + 1) * side / size;
                        let y1 = top + (y + 1) * side / size;
                        let (mut rgb, mut alpha) = ([0u32; 3], 0);
                        for sy in y0..y1 {
                            for sx in x0..x1 {
                                let i = ((sy * width + sx) * 4) as usize;
                                let a = u32::from(rgba[i + 3]);
                                alpha += a;
                                for (sum, value) in rgb.iter_mut().zip(&rgba[i..i + 3]) {
                                    *sum += a * u32::from(*value);
                                }
                            }
                        }
                        if alpha > 0 {
                            square.extend(rgb.map(|channel| ((channel + alpha / 2) / alpha) as u8));
                            let pixels = (x1 - x0) * (y1 - y0);
                            square.push(((alpha + pixels / 2) / pixels) as u8);
                        } else {
                            square.extend([0; 4]);
                        }
                    }
                }
            }
            let png = encode(size, size, &square)?;
            (png.len() <= MAX_ASSET).then_some((size, png))
        })
        .collect()
}

fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() > MAX_UPLOAD {
        return None;
    }
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: 8 << 20 });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if !(1..=1024).contains(&width)
        || !(1..=1024).contains(&height)
        || width * height > 512 * 512
        || reader.info().animation_control.is_some()
    {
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
    (rgba.len() == (width * height * 4) as usize).then_some((width, height, rgba))
}

fn encode(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fastest);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
        writer.finish().ok()?;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_center_cropped_and_transparency_is_preserved() {
        let row = [0, 0, 0, 255, 255, 0, 0, 127, 0, 255, 0, 255, 0, 0, 0, 255];
        let original = encode(4, 2, &row.repeat(2)).unwrap();
        let icons = variants(&original).unwrap();
        assert_eq!(
            icons.iter().map(|(size, _)| *size).collect::<Vec<_>>(),
            SIZES
        );
        for (size, bytes) in icons {
            let (w, h, pixels) = decode(&bytes).unwrap();
            assert_eq!((w, h), (size, size));
            assert_eq!(&pixels[..4], &[255, 0, 0, 127]);
            assert_eq!(&pixels[pixels.len() - 4..], &[0, 255, 0, 255]);
        }
    }

    #[test]
    fn thumbnail_downsampling_keeps_color_in_semitransparent_pixels() {
        let row: Vec<_> = [255, 0, 0, 255, 0, 0, 0, 0].repeat(32);
        let original = encode(64, 64, &row.repeat(64)).unwrap();
        let icons = variants(&original).unwrap();
        let (_, _, image) = decode(&icons[0].1).unwrap();
        assert!(image.chunks_exact(4).all(|p| p == [255, 0, 0, 128]));
    }

    #[test]
    fn truncated_non_png_and_oversized_dimensions_are_rejected() {
        assert!(variants(b"<svg/>").is_none());
        let original = encode(1, 1, &[0, 0, 0, 0]).unwrap();
        assert!(variants(&original[..original.len() - 13]).is_none());
        assert!(variants(&encode(1025, 1, &vec![0; 1025 * 4]).unwrap()).is_none());
    }
}
