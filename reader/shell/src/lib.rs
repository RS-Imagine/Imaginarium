//! State of a single enhanced root document. No routing or history storage.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
mod cloudink;
#[cfg(any(test, target_arch = "wasm32"))]
mod cloudink_view;

#[cfg(any(test, target_arch = "wasm32"))]
fn legacy_note_href(path: &str, fragment: &str) -> Option<String> {
    let numbered = path.strip_prefix("/shorts/page/").is_some_and(|rest| {
        let rest = rest
            .strip_suffix("/index.html")
            .or_else(|| rest.strip_suffix('/'))
            .unwrap_or(rest);
        rest.parse::<usize>()
            .is_ok_and(|page| (1..=4000).contains(&page) && page.to_string() == rest)
    });
    if !numbered && !matches!(path, "/" | "/shorts" | "/shorts/" | "/shorts/index.html") {
        return None;
    }
    let slug = fragment.strip_prefix("#note:")?;
    ((1..=100).contains(&slug.len())
        && slug != "calendar"
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| format!("/shorts/{slug}/"))
}

#[cfg(test)]
mod legacy_note_tests {
    use super::legacy_note_href;

    #[test]
    fn preserves_old_short_links_and_leaves_normal_anchors_alone() {
        for path in ["/", "/shorts", "/shorts/", "/shorts/index.html"] {
            assert_eq!(
                legacy_note_href(path, "#note:An_Old-Short").as_deref(),
                Some("/shorts/An_Old-Short/")
            );
        }
        for invalid in [
            "#main",
            "#note-x",
            "#note:",
            "#note://elsewhere",
            "#note:a%2Fb",
            "#note:calendar",
        ] {
            assert!(legacy_note_href("/shorts/", invalid).is_none());
        }
        assert!(legacy_note_href("/articles/", "#note:abc").is_none());
    }
}

#[cfg(target_arch = "wasm32")]
mod model {
    pub const PATHS: [&str; 4] = ["/", "/articles/", "/shorts/", "/about/"];

    #[derive(Default)]
    pub struct Views {
        pub current: usize,
        pending: Option<(u64, usize)>,
        generation: u64,
    }

    impl Views {
        // Re-selecting the displayed view cancels even an already resolved response.
        pub fn request(&mut self, next: usize) -> Option<u64> {
            self.generation += 1;
            self.pending = (next != self.current).then_some((self.generation, next));
            self.pending.map(|(id, _)| id)
        }

        pub fn take(&mut self, id: u64) -> Option<usize> {
            let (active, next) = self.pending?;
            if active != id {
                return None;
            }
            self.pending = None;
            Some(next)
        }
    }

    pub fn destination(path: &str) -> Option<usize> {
        PATHS.iter().position(|p| *p == path)
    }
}
