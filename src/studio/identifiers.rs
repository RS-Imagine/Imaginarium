use crate::image_format::ImageFormat;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MediaRef<'a> {
    pub id: &'a str,
    pub format: ImageFormat,
}

impl<'a> MediaRef<'a> {
    pub fn parse(file: &'a str) -> Option<Self> {
        let (id, ext) = file.rsplit_once('.')?;
        Some(Self {
            id: valid_id(id).then_some(id)?,
            format: ImageFormat::from_ext(ext)?,
        })
    }

    #[cfg(feature = "studio-worker")]
    pub fn snapshot_key(self) -> String {
        if self.format == ImageFormat::Png {
            self.id.to_owned()
        } else {
            self.filename()
        }
    }

    #[cfg(feature = "studio-worker")]
    pub fn from_snapshot_key(key: &'a str) -> Option<Self> {
        if valid_id(key) {
            Some(Self {
                id: key,
                format: ImageFormat::Png,
            })
        } else {
            Self::parse(key).filter(|media| media.format != ImageFormat::Png)
        }
    }

    #[cfg(feature = "studio-worker")]
    pub fn filename(self) -> String {
        format!("{}.{}", self.id, self.format.ext())
    }
}

pub(crate) fn private_media(path: &str) -> Option<MediaRef<'_>> {
    MediaRef::parse(path.strip_prefix("/studio/media/")?)
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

#[cfg(feature = "studio-worker")]
pub(crate) fn private_image_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix("/studio/media/")?.strip_suffix(".png")?;
    valid_id(id).then_some(id)
}

#[cfg(any(feature = "studio-worker", feature = "studio-live-client"))]
pub(crate) fn filename(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect()
}

// Use the visible name, not the private object ID. Preserve dots in titles
// such as "Fig. 2" and escape inline Markdown, raw HTML and entities.
#[cfg(any(feature = "studio-worker", feature = "studio-live-client"))]
pub(crate) fn media_markdown(path: &str, name: &str) -> String {
    let stem = name
        .rsplit_once('.')
        .filter(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "ico" | "bmp"
            )
        })
        .map_or(name, |(stem, _)| stem)
        .trim();
    let mut alt = String::new();
    for c in stem.chars().filter(|c| {
        !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }) {
        if r"\[]!*_~`|<>&()".contains(c) {
            alt.push('\\');
        }
        alt.push(c);
    }
    if alt.trim().is_empty() {
        alt.push_str("图片");
    }
    format!("![{alt}]({path})")
}
