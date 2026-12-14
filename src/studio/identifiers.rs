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

    #[cfg(not(feature = "studio-live-client"))]
    pub fn snapshot_key(self) -> String {
        if self.format == ImageFormat::Png {
            self.id.to_owned()
        } else {
            self.filename()
        }
    }

    #[cfg(not(feature = "studio-live-client"))]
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

    #[cfg(not(feature = "studio-live-client"))]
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

#[cfg(not(feature = "studio-live-client"))]
pub(crate) fn private_image_id(path: &str) -> Option<&str> {
    let id = path.strip_prefix("/studio/media/")?.strip_suffix(".png")?;
    valid_id(id).then_some(id)
}
