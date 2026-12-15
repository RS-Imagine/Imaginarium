//! Render bounded, metadata-free square PNG icons; never serve uploaded bytes as icons.
use std::io::Cursor;

use crate::image_format::{self, ImageFormat, bitmap};
pub(crate) const MAX_ASSET: usize = 2 * 1024 * 1024;
pub(crate) const SIZES: [u32; 4] = [32, 180, 192, 512];

pub(crate) struct Icons {
    pub original: Vec<u8>,
    pub resized: Vec<(u32, Vec<u8>)>,
}

pub(crate) fn variants(bytes: &[u8], declared: &str) -> Result<Icons, &'static str> {
    const CORRUPT: &str = "图片损坏或无法解码。请重新导出图片再试。";
    let info = image_format::inspect(bytes)
        .ok_or("无法识别图片或文件不完整。请选择 PNG、ICO、JPEG、GIF、WebP 或无压缩 BMP。")?;
    if !info.format.accepts(declared) {
        return Err("文件类型与实际内容不符，请检查扩展名。");
    }
    let (width, height) = info.size;
    if !image_format::icon_size(info.size) {
        return Err("图标宽高各不能超过 1024 像素，总像素不能超过 262144。");
    }
    let rgba = match info.format {
        ImageFormat::Ico => info.ico_pixels,
        ImageFormat::Png => bitmap::decode_png(bytes),
        ImageFormat::Bmp => bitmap::bmp(bytes).and_then(|dib| dib.rgba()),
        ImageFormat::Avif => return Err("AVIF 可用于正文，网站图标请先转成 PNG。"),
        format => decode(bytes, format, info.size),
    }
    .filter(|pixels| pixels.len() == (width * height * 4) as usize)
    .ok_or(CORRUPT)?;

    // The backup schema expects original.png. Keep an uncropped, normalized
    // PNG for non-PNG sources; never rename another format to .png.
    let original = if info.format == ImageFormat::Png {
        bytes.to_vec()
    } else {
        encode(width, height, &rgba).ok_or(CORRUPT)?
    };
    let resized = resize(width, height, &rgba).ok_or(CORRUPT)?;
    Ok(Icons { original, resized })
}

// Decode a single, bounded canvas (the first frame for GIF and WebP).
fn decode(bytes: &[u8], format: ImageFormat, (width, height): (u32, u32)) -> Option<Vec<u8>> {
    let codec = match format {
        ImageFormat::Jpeg => image::ImageFormat::Jpeg,
        ImageFormat::Gif => image::ImageFormat::Gif,
        ImageFormat::Webp => image::ImageFormat::WebP,
        _ => return None,
    };
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), codec);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(width);
    limits.max_image_height = Some(height);
    limits.max_alloc = Some(8 << 20);
    reader.limits(limits);
    let canvas = reader.decode().ok()?.into_rgba8();
    (canvas.dimensions() == (width, height)).then(|| canvas.into_raw())
}

fn resize(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<(u32, Vec<u8>)>> {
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
