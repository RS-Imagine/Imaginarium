//! In-memory witness for a bounded offline validation of one legacy original.
//! It is not a signature, an R2 reader, or authorization to expose the object.
use super::{LegacyGrant, icon_digest, legacy_raster_format};
use crate::cloudink_r2::valid_release_id;
use crate::image_format::{ImageFormat, MAX_FILE, MAX_LEGACY_ORIGINAL, inspect_legacy_large};
use sha2::{Digest, Sha256};

pub(crate) const VALIDATION_POLICY: u16 = 1;

/// The caller must resolve the grant from the selected document in a verified
/// active release. Never construct it from a media URL or a browser-supplied
/// key. The pointer ETag binds both the release selection and its generation.
#[derive(Clone, Copy)]
pub(crate) struct ActiveReference<'a> {
    pub(crate) release_id: &'a str,
    pub(crate) pointer_etag: &'a str,
    pub(crate) grant: &'a LegacyGrant,
}

/// Read from R2's authoritative object response (or a synthetic fixture).
/// Use R2's unquoted ETag and opaque object version, not HTTP request headers.
#[derive(Clone, Copy)]
pub(crate) struct Observation<'a> {
    pub(crate) key: &'a str,
    pub(crate) etag: &'a str,
    pub(crate) version: &'a str,
    pub(crate) length: u64,
    pub(crate) declared_mime: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    NotPermitted,
    InvalidVersionIdentity,
    Length,
    DeclaredMimeMismatch,
    InvalidOrOutOfBoundsRaster,
    KeyDigestMismatch,
}

/// No deserializer and no public constructor: only a successful inspection
/// produces an attestation. A future persisted format needs authenticated
/// provenance and explicit validation-policy versioning of its own.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Attestation {
    policy: u16,
    release_id: String,
    pointer_etag: String,
    key: String,
    object_etag: String,
    object_version: String,
    length: u64,
    declared_mime: String,
    format: ImageFormat,
    dimensions: (u32, u32),
    sha256: [u8; 32],
}

impl Attestation {
    /// Metadata replay check only, not a fetch or a current-release proof.
    /// Before any future streaming, use a conditional GET, compare the
    /// actually returned object's identity, and recheck the active pointer.
    /// A HEAD check by itself cannot govern a later, unconditional GET.
    #[allow(dead_code)] // The offline report does not authorize Worker streaming.
    pub(crate) fn matches(
        &self,
        reference: ActiveReference<'_>,
        observed: Observation<'_>,
    ) -> bool {
        self.policy == VALIDATION_POLICY
            && self.release_id == reference.release_id
            && self.pointer_etag == reference.pointer_etag
            && self.key == reference.grant.key
            && self.key == observed.key
            && self.object_etag == observed.etag
            && self.object_version == observed.version
            && self.length == observed.length
            && self.declared_mime == observed.declared_mime
            && self.format == reference.grant.format
    }

    pub(crate) fn mime(&self) -> &'static str {
        self.format.mime()
    }

    pub(crate) fn dimensions(&self) -> (u32, u32) {
        self.dimensions
    }

    pub(crate) fn sha256(&self) -> [u8; 32] {
        self.sha256
    }

    pub(crate) fn length(&self) -> u64 {
        self.length
    }
}

/// Check authority/grammar and the object size before a future caller
/// acquires bytes. Neither this nor `attest` issues R2 reads or writes.
pub(crate) fn validate_observation(
    reference: ActiveReference<'_>,
    observed: Observation<'_>,
) -> Result<(), Refusal> {
    if observed.key != reference.grant.key
        || legacy_raster_format(observed.key) != Some(reference.grant.format)
    {
        return Err(Refusal::NotPermitted);
    }
    if !valid_release_id(reference.release_id)
        || !version_token(reference.pointer_etag)
        || !version_token(observed.etag)
        || !version_token(observed.version)
    {
        return Err(Refusal::InvalidVersionIdentity);
    }
    let limit = if reference.grant.format == ImageFormat::Gif {
        MAX_FILE
    } else {
        MAX_LEGACY_ORIGINAL
    } as u64;
    if !(1..=limit).contains(&observed.length) {
        return Err(Refusal::Length);
    }
    if !reference.grant.format.accepts(observed.declared_mime) {
        return Err(Refusal::DeclaredMimeMismatch);
    }
    Ok(())
}

/// Validate the exact original bytes without copying or transcoding them.
/// JPEG/WebP/GIF receive bounded structural checks, not full pixel decoding.
/// For PNG the native decoder additionally verifies its static scanlines.
pub(crate) fn attest(
    reference: ActiveReference<'_>,
    observed: Observation<'_>,
    bytes: &[u8],
) -> Result<Attestation, Refusal> {
    validate_observation(reference, observed)?;
    if bytes.len() as u64 != observed.length {
        return Err(Refusal::Length);
    }
    let hash = Sha256::digest(bytes);
    if let Some(expected) = content_address(observed.key)
        && format!("{hash:x}") != expected
    {
        return Err(Refusal::KeyDigestMismatch);
    }
    let (format, dimensions) =
        inspect_legacy_large(bytes).ok_or(Refusal::InvalidOrOutOfBoundsRaster)?;
    if format != reference.grant.format {
        return Err(Refusal::InvalidOrOutOfBoundsRaster);
    }
    Ok(Attestation {
        policy: VALIDATION_POLICY,
        release_id: reference.release_id.to_owned(),
        pointer_etag: reference.pointer_etag.to_owned(),
        key: observed.key.to_owned(),
        object_etag: observed.etag.to_owned(),
        object_version: observed.version.to_owned(),
        length: observed.length,
        declared_mime: observed.declared_mime.to_owned(),
        format,
        dimensions,
        sha256: hash.into(),
    })
}

fn content_address(key: &str) -> Option<&str> {
    if let Some(tail) = key.strip_prefix("uploads/sha256/") {
        return tail.split_once('.').map(|(hash, _)| hash);
    }
    icon_digest(key)
}

pub(crate) fn version_token(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'"' | b'\\' | b','))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: &str = "c2ce8a86-a40a-443c-b27f-598a9dac5275";
    const NEXT: &str = "2c227a80-fc25-421f-9d1a-fc6faee8e9f8";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\x3b";

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut output = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut output, width, height);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&vec![0x92; width as usize * height as usize])
                .unwrap();
        }
        output
    }

    fn grant(key: &str, format: ImageFormat) -> LegacyGrant {
        LegacyGrant {
            key: key.to_owned(),
            format,
        }
    }

    fn inputs<'a>(grant: &'a LegacyGrant, bytes: &[u8]) -> (ActiveReference<'a>, Observation<'a>) {
        (
            ActiveReference {
                release_id: ACTIVE,
                pointer_etag: "pointer-A",
                grant,
            },
            Observation {
                key: &grant.key,
                etag: "etag-a",
                version: "opaque-Version-A+=",
                length: bytes.len() as u64,
                declared_mime: grant.format.mime(),
            },
        )
    }

    #[test]
    fn binds_exact_scope_pointer_object_version_metadata_and_verified_bytes() {
        let bytes = png(2_560, 1_280);
        assert!(
            crate::image_format::inspect(&bytes).is_none(),
            "native limit unchanged"
        );
        let hash = Sha256::digest(&bytes);
        let grant = grant(&format!("uploads/sha256/{hash:x}.png"), ImageFormat::Png);
        let (scope, observed) = inputs(&grant, &bytes);
        let attestation = attest(scope, observed, &bytes).unwrap();
        assert_eq!(attestation.mime(), "image/png");
        assert_eq!(attestation.length(), bytes.len() as u64);
        assert_eq!(attestation.dimensions(), (2_560, 1_280));
        assert_eq!(attestation.sha256().as_slice(), hash.as_slice());
        assert!(attestation.matches(scope, observed));
        assert!(!attestation.matches(
            ActiveReference {
                release_id: NEXT,
                ..scope
            },
            observed
        ));
        assert!(!attestation.matches(
            ActiveReference {
                pointer_etag: "pointer-B",
                ..scope
            },
            observed
        ));
        for mismatch in [
            Observation {
                key: "uploads/unreferenced.png",
                ..observed
            },
            Observation {
                etag: "etag-b",
                ..observed
            },
            Observation {
                version: "opaque-Version-B",
                ..observed
            },
            Observation {
                length: observed.length - 1,
                ..observed
            },
            Observation {
                declared_mime: "application/octet-stream",
                ..observed
            },
        ] {
            assert!(!attestation.matches(scope, mismatch));
        }
        assert_eq!(
            attest(scope, observed, &bytes[..bytes.len() - 1]),
            Err(Refusal::Length)
        );
        assert_eq!(
            validate_observation(
                scope,
                Observation {
                    key: "uploads/draft-only/secret.png",
                    ..observed
                }
            ),
            Err(Refusal::NotPermitted)
        );
        assert_eq!(
            validate_observation(
                scope,
                Observation {
                    version: " \r\n",
                    ..observed
                }
            ),
            Err(Refusal::InvalidVersionIdentity)
        );
    }

    #[test]
    fn denies_wrong_hash_wrong_type_corrupt_png_and_excessive_dimensions_or_size() {
        let bytes = png(2_560, 30);
        for key in [
            format!("uploads/sha256/{}.png", "f".repeat(64)),
            format!("uploads/icons/{}.png", "a".repeat(64)),
        ] {
            let wrong_hash = grant(&key, ImageFormat::Png);
            let (scope, observed) = inputs(&wrong_hash, &bytes);
            assert_eq!(
                attest(scope, observed, &bytes),
                Err(Refusal::KeyDigestMismatch)
            );
        }
        let legacy = grant("uploads/legacy/original.png", ImageFormat::Png);
        let (scope, observed) = inputs(&legacy, &bytes);
        assert_eq!(
            attest(
                scope,
                Observation {
                    declared_mime: "image/jpeg",
                    ..observed
                },
                &bytes
            ),
            Err(Refusal::DeclaredMimeMismatch)
        );
        let (_, disguised) = inputs(&legacy, GIF);
        assert_eq!(
            attest(scope, disguised, GIF),
            Err(Refusal::InvalidOrOutOfBoundsRaster)
        );
        assert_eq!(
            validate_observation(
                scope,
                Observation {
                    length: MAX_LEGACY_ORIGINAL as u64 + 1,
                    ..observed
                }
            ),
            Err(Refusal::Length)
        );

        let mut bad = bytes;
        let data = bad.windows(4).position(|window| window == b"IDAT").unwrap() + 4;
        bad[data + 2] ^= 0xff;
        assert_eq!(
            attest(scope, observed, &bad),
            Err(Refusal::InvalidOrOutOfBoundsRaster)
        );
        let wide = png(8_193, 1);
        let (_, observed) = inputs(&legacy, &wide);
        assert_eq!(
            attest(scope, observed, &wide),
            Err(Refusal::InvalidOrOutOfBoundsRaster)
        );

        let gif = grant("uploads/legacy/original.gif", ImageFormat::Gif);
        let (scope, observed) = inputs(&gif, GIF);
        assert_eq!(attest(scope, observed, GIF).unwrap().mime(), "image/gif");
        assert_eq!(
            validate_observation(
                scope,
                Observation {
                    length: MAX_FILE as u64 + 1,
                    ..observed
                }
            ),
            Err(Refusal::Length)
        );
    }

    #[test]
    #[ignore = "run explicitly with locally generated synthetic fixtures; never pass production files"]
    fn offline_synthetic_large_jpeg_webp_png_matrix() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("IMAGINARIUM_TEST_LARGE_RASTER_DIR").unwrap(),
        );
        for (filename, format) in [
            ("large.jpg", ImageFormat::Jpeg),
            ("progressive.jpg", ImageFormat::Jpeg),
            ("large.webp", ImageFormat::Webp),
            ("lossless.webp", ImageFormat::Webp),
            ("large.png", ImageFormat::Png),
        ] {
            let bytes = std::fs::read(dir.join(filename)).unwrap();
            assert!(
                (MAX_FILE + 1..=MAX_LEGACY_ORIGINAL).contains(&bytes.len()),
                "{filename}: {}",
                bytes.len()
            );
            assert_eq!(
                crate::image_format::inspect(&bytes),
                None,
                "native cap still holds"
            );
            let hash = Sha256::digest(&bytes);
            let grant = grant(&format!("uploads/sha256/{hash:x}.{}", format.ext()), format);
            let (scope, observed) = inputs(&grant, &bytes);
            let attestation = attest(scope, observed, &bytes)
                .unwrap_or_else(|error| panic!("{filename}: {error:?}"));
            assert!(attestation.matches(scope, observed));
            assert_eq!(attestation.mime(), format.mime());
            assert_eq!(attestation.dimensions(), (2_560, 1_280));
            assert_eq!(attestation.sha256().as_slice(), hash.as_slice());
        }
        for (filename, format) in [
            ("animated.webp", ImageFormat::Webp),
            ("animated.png", ImageFormat::Png),
        ] {
            let bytes = std::fs::read(dir.join(filename)).unwrap();
            let grant = grant(&format!("uploads/legacy/{filename}"), format);
            let (scope, observed) = inputs(&grant, &bytes);
            assert_eq!(
                attest(scope, observed, &bytes),
                Err(Refusal::InvalidOrOutOfBoundsRaster),
                "{filename}"
            );
        }
    }
}
