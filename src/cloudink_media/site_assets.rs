//! Closed grammar/scope for active CloudInk site assets. This performs no
//! reads and supplies no permit to serve bytes without attested R2 evidence.
use super::{LegacyGrant, icon_digest, original_grant};
use crate::{
    cloudink_r2::{Release, UploadKind, upload_key},
    cloudink_reader::Catalog,
    image_format::{ImageFormat, MAX_FILE},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct SiteAssets {
    avatars: BTreeMap<String, SiteAsset>,
    icon: Option<SiteAsset>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SiteAsset {
    pub(crate) media_id: String,
    pub(crate) grant: LegacyGrant,
    /// An optional original-byte length written into the active site config.
    pub(crate) expected_length: Option<u64>,
}

impl SiteAssets {
    /// Call only with bylines projected from this exact active release's
    /// non-draft articles and shorts. A configured but unused name is not
    /// proof of authorship; this includes the global site author by itself.
    pub(crate) fn project(release: &Release, catalog: &Catalog<'_>) -> Self {
        let site = &release.site;
        let mut assets = Self::default();
        if let Some(settings) = site.avatar_settings() {
            let authors: BTreeSet<_> = catalog
                .articles
                .iter()
                .map(|article| &article.authors)
                .chain(catalog.shorts.iter().map(|note| &note.authors))
                .flatten()
                .map(String::as_str)
                .filter(|name| valid_author(name) && settings.contains_key(*name))
                .collect();
            for author in authors {
                let Some(key) = settings.get(author).and_then(serde_json::Value::as_str) else {
                    continue;
                };
                if let Some(asset) = original(key, None) {
                    assets.avatars.insert(author.to_owned(), asset);
                }
            }
        }
        if let Some((key, length)) = site.icon_settings()
            && icon_digest(key).is_some()
        {
            assets.icon = original(key, length);
        }
        assets
    }

    pub(crate) fn avatar(&self, author: &str) -> Option<&SiteAsset> {
        self.avatars.get(author)
    }

    pub(crate) fn icon(&self) -> Option<&SiteAsset> {
        self.icon.as_ref()
    }

    #[allow(dead_code)] // Owner-only capture calls this in the Worker.
    pub(crate) fn avatars(&self) -> impl Iterator<Item = (&str, &SiteAsset)> {
        self.avatars
            .iter()
            .map(|(name, asset)| (name.as_str(), asset))
    }
}

fn valid_author(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.encode_utf16().count() <= 300
        && !name.chars().any(char::is_control)
}

fn original(key: &str, expected_length: Option<u64>) -> Option<SiteAsset> {
    if upload_key(key) != Some(UploadKind::Original) {
        return None;
    }
    let (media_id, grant) = original_grant(key).ok()?;
    // Do not silently replace the original with a generated, much smaller
    // icon. Reject the setting if its claimed size cannot fit legacy policy.
    let max = if grant.format == ImageFormat::Gif {
        MAX_FILE as u64
    } else {
        10 * 1024 * 1024
    };
    if expected_length.is_some_and(|len| !(1..=max).contains(&len)) {
        return None;
    }
    Some(SiteAsset {
        media_id,
        grant,
        expected_length,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cloudink_media::rewrite_legacy_raster,
        cloudink_r2::{parse_pointer, parse_release},
        cloudink_reader,
    };
    use serde_json::json;

    const ID: &str = "c2ce8a86-a40a-443c-b27f-598a9dac5275";
    fn project(site: &str, posts: serde_json::Value, shorts: serde_json::Value) -> SiteAssets {
        let stale_pointer_icon = format!("uploads/icons/{}.png", "a".repeat(64));
        let pointer = parse_pointer(
            json!({"id":ID, "siteIcon":stale_pointer_icon})
                .to_string()
                .as_bytes(),
        )
        .unwrap()
        .unwrap();
        let source = format!(
            r#"{{"id":"{ID}","schema_version":1,"created_at":"2026-12-01T00:00:00Z","site":{site},"markdown_posts":{posts},"markdown_shorts":{shorts}}}"#
        );
        let release = parse_release(source.as_bytes(), &pointer).unwrap();
        let catalog = cloudink_reader::project(&release).unwrap();
        SiteAssets::project(&release, &catalog)
    }

    #[test]
    fn only_active_public_bylines_grant_avatars_and_site_icon_has_its_own_scope() {
        let icon = format!("uploads/icons/{}.png", "b".repeat(64));
        let site = json!({
            "author":"Unused global",
            "authorAvatars":{
                "Ignored scalar":"uploads/ignored.png",
                "Public Name":"uploads/portrait.jpeg",
                "短记作者":icon,
                "Unused global":"uploads/global.png",
                "Draft Person":"uploads/private.png",
                "Somebody Else":"uploads/unrelated.png"
            },
            "siteIcon": icon,
            "siteIconSize": 512,
            "homeIllustration": "uploads/unrelated.png"
        });
        let catalog = project(
            &site.to_string(),
            json!({
                "Post":"+++\nslug=\"Post\"\ntitle=\"Fixture\"\ndate=\"2026-01-01\"\nauthor=\"Ignored scalar\"\nauthors=[\" Public Name \"]\n+++\n\nPlain",
                "Draft":"+++\nslug=\"Draft\"\nauthor=\"Draft Person\"\ndraft=true\n+++\n\nPrivate"
            }),
            json!({"Short":"+++\nslug=\"Short\"\ndate=\"2026-01-01 01:02\"\nauthor=\"短记作者\"\n+++\n\nPlain"}),
        );
        assert_eq!(catalog.avatars.len(), 2);
        for name in [
            "Ignored scalar",
            "Unused global",
            "Draft Person",
            "Somebody Else",
            "public name",
            " Public Name",
        ] {
            assert!(catalog.avatar(name).is_none());
        }
        let public = catalog.avatar("Public Name").unwrap();
        assert_eq!(public.grant.format, ImageFormat::Jpeg);
        let (_, inline) =
            rewrite_legacy_raster("![image](/images/uploads/portrait.jpeg)", None).unwrap();
        assert_eq!(inline.get(&public.media_id), Some(&public.grant));
        assert_eq!(catalog.icon().unwrap().grant.key, icon);
        assert_eq!(catalog.icon().unwrap().expected_length, Some(512));
        let shared = catalog.avatar("短记作者").unwrap();
        assert_eq!(shared.media_id, catalog.icon().unwrap().media_id);
        assert_eq!(shared.expected_length, None);
    }

    #[test]
    fn malformed_or_duplicate_settings_fall_back_without_hiding_ordinary_content() {
        let one = "+++\nslug=\"Post\"\ntitle=\"Fixture\"\ndate=\"2026-01-01\"\nauthors=[\"Duplicate\", \"Good\"]\n+++\n\nPlain";
        let icon = format!("uploads/icons/{}.png", "b".repeat(64));
        let settings = format!(
            r#"{{"author":"Public","authorAvatars":{{"Duplicate":"uploads/a.png","Duplicate":"uploads/b.png","Good":"uploads/good.png"}},"siteIcon":"{icon}","siteIcon":"{icon}"}}"#
        );
        let assets = project(&settings, json!({"Post":one}), json!({}));
        assert!(assets.avatar("Duplicate").is_none());
        assert!(assets.avatar("Good").is_some());
        assert!(assets.icon().is_none());

        let settings = format!(
            r#"{{"author":"Previous","author":"Public","authorAvatars":{{"Good":"uploads/good.png"}},"siteIcon":"{icon}"}}"#
        );
        let assets = project(&settings, json!({"Post":one}), json!({}));
        assert!(assets.avatar("Good").is_none());
        assert!(assets.icon().is_some());

        for unwanted in [
            r#"false"#,
            r#""uploads/wrong.png""#,
            r#"[{"Good": "uploads/wrong.png"}]"#,
        ] {
            let settings = format!(r#"{{"authorAvatars":{unwanted},"siteIcon":"{icon}"}}"#);
            let assets = project(&settings, json!({"Post":one}), json!({}));
            assert!(assets.avatar("Good").is_none());
            assert!(assets.icon().is_some());
        }
    }

    #[test]
    fn unknown_malicious_or_derived_asset_keys_do_not_grant_access() {
        let post =
            "+++\nslug=\"Post\"\ntitle=\"Fixture\"\ndate=\"2026-01-01\"\nauthors=[]\n+++\n\nPlain";
        let hash = "b".repeat(64);
        for unsupported in [
            format!("uploads/icons/{hash}.svg"),
            format!("uploads/icons/{hash}.ico"),
            format!("uploads/icons/{hash}.avif"),
            format!("uploads/icons/{hash}-180.png"),
            format!("uploads/sha256/{hash}.png.w640.webp"),
            "uploads/x.png?x=1".into(),
            "uploads/../x.png".into(),
            "uploads/sha256/wrong.png".into(),
            "https://unverified.example/uploads/x.png".into(),
        ] {
            let settings = json!({
                "author": "Fallback",
                "siteIcon": unsupported,
                "authorAvatars": {"Fallback":unsupported}
            });
            let assets = project(&settings.to_string(), json!({"Post":post}), json!({}));
            assert!(assets.avatar("Fallback").is_none(), "{unsupported}");
            assert!(assets.icon().is_none(), "{unsupported}");
        }
        for unsupported_size in [
            json!(0),
            json!(-1),
            json!("100"),
            json!(MAX_FILE as u64 + 1),
        ] {
            let icon = format!("uploads/icons/{hash}.gif");
            let settings =
                json!({"author":"Fallback","siteIcon":icon,"siteIconSize":unsupported_size});
            assert!(
                project(&settings.to_string(), json!({"Post":post}), json!({}))
                    .icon()
                    .is_none()
            );
        }
        let settings = json!({
            "author":"Fallback",
            "siteIcon":"uploads/not-in-icon-namespace.png",
            "authorAvatars":{"Fallback":"uploads/fallback.png"}
        });
        let assets = project(&settings.to_string(), json!({"Post":post}), json!({}));
        assert!(assets.avatar("Fallback").is_some());
        assert!(assets.icon().is_none());
    }
}
