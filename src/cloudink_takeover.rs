//! Reader projection for text-only CloudInk takeover. Old canonical URLs and
//! short-note page positions come from the original release, not native IDs.
use crate::cloudink_reader::{Article, Catalog, Short};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
    Article,
    Short,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Decision<'a> {
    Inherit,
    Replace {
        title: &'a str,
        summary: &'a str,
        markdown: &'a str,
    },
    Hidden,
}

impl Decision<'_> {
    /// A replaced document cannot reuse the original document's media grant.
    /// Shared bytes can still be visible through another independently public scope.
    pub(crate) fn allows_original_media(self) -> bool {
        self == Self::Inherit
    }
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum ShortSlot<'a> {
    /// Index in the effective short-note vector.
    Published(usize),
    /// Expose only a generated, content-free element with the original slug as
    /// its anchor. Never include body, date, byline, image, or an old excerpt.
    Withdrawn(&'a str),
}

pub(crate) struct Projection<'a> {
    pub(crate) catalog: Catalog<'a>,
    /// Old plain, unfiltered pages paginate *this* list. Discovery and author
    /// filters paginate the effective catalog instead.
    pub(crate) short_slots: Vec<ShortSlot<'a>>,
}

pub(crate) fn project<'a>(
    original: Catalog<'a>,
    decide: impl Fn(Kind, &str) -> Decision<'a>,
) -> Projection<'a> {
    let articles = original
        .articles
        .into_iter()
        .filter_map(|article| match decide(Kind::Article, article.slug) {
            Decision::Inherit => Some(article),
            Decision::Hidden => None,
            Decision::Replace {
                title,
                summary,
                markdown,
            } => Some(Article {
                title: title.to_owned(),
                summary: summary.to_owned(),
                markdown,
                ..article
            }),
        })
        .collect();
    let mut shorts = Vec::with_capacity(original.shorts.len());
    let mut short_slots = Vec::with_capacity(original.shorts.len());
    for short in original.shorts {
        let published = match decide(Kind::Short, short.slug) {
            Decision::Inherit => short,
            Decision::Hidden => {
                short_slots.push(ShortSlot::Withdrawn(short.slug));
                continue;
            }
            Decision::Replace { markdown, .. } => Short { markdown, ..short },
        };
        short_slots.push(ShortSlot::Published(shorts.len()));
        shorts.push(published);
    }
    Projection {
        catalog: Catalog { articles, shorts },
        short_slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(slug: &str) -> Short<'_> {
        Short {
            slug,
            legacy_page: if slug == "Last" { 2 } else { 1 },
            date: "2026-12-01 01:00".into(),
            authors: vec!["Original Author".into()],
            aliases: Vec::new(),
            markdown: "original short",
        }
    }

    #[test]
    fn withdrawn_legacy_slots_do_not_shift_bookmarks_or_enter_discovery() {
        let original = Catalog {
            articles: vec![],
            shorts: vec![short("First"), short("Middle"), short("Last")],
        };
        let result = project(original, |kind, slug| match (kind, slug) {
            (Kind::Short, "First") => Decision::Hidden,
            (Kind::Short, "Middle") => Decision::Replace {
                title: "",
                summary: "",
                markdown: "private-until-published replacement",
            },
            _ => Decision::Inherit,
        });
        assert_eq!(
            result.short_slots,
            [
                ShortSlot::Withdrawn("First"),
                ShortSlot::Published(0),
                ShortSlot::Published(1),
            ]
        );
        assert_eq!(
            result
                .catalog
                .shorts
                .iter()
                .map(|note| note.slug)
                .collect::<Vec<_>>(),
            ["Middle", "Last"]
        );
        assert_eq!(result.catalog.shorts[0].date, "2026-12-01 01:00");
        assert_eq!(result.catalog.shorts[0].authors, ["Original Author"]);
        assert_eq!(
            result.catalog.shorts[0].markdown,
            "private-until-published replacement"
        );
        assert_eq!(result.catalog.shorts[1].markdown, "original short");
        assert_eq!(result.catalog.shorts[1].legacy_page, 2);
        assert!(
            crate::cloudink_reader::sitemap_paths(&result.catalog, false)
                .contains(&"/shorts/page/2/".to_owned())
        );
    }

    #[test]
    fn replaced_article_keeps_identity_and_only_inherited_documents_keep_old_grants() {
        let original = Catalog {
            shorts: vec![short("Exact_Case")],
            articles: vec![Article {
                slug: "Exact_Case",
                title: "Original title".into(),
                summary: "Original summary".into(),
                date: "2026-12-01".into(),
                updated: Some("2026-12-02".into()),
                aliases: vec!["Old_Name".into()],
                authors: vec!["Alice".into(), "Bob".into()],
                markdown: "original article body",
            }],
        };
        let replacement = Decision::Replace {
            title: "Corrected title",
            summary: "Corrected summary",
            markdown: "corrected article body",
        };
        let result = project(original, |kind, slug| {
            if kind == Kind::Article && slug == "Exact_Case" {
                replacement
            } else {
                Decision::Inherit
            }
        });
        let article = &result.catalog.articles[0];
        assert_eq!(article.slug, "Exact_Case");
        assert_eq!(article.aliases, ["Old_Name"]);
        assert_eq!(article.authors, ["Alice", "Bob"]);
        assert_eq!(article.date, "2026-12-01");
        assert_eq!(article.updated.as_deref(), Some("2026-12-02"));
        assert_eq!(article.title, "Corrected title");
        assert_eq!(article.summary, "Corrected summary");
        assert_eq!(article.markdown, "corrected article body");
        assert_eq!(result.catalog.shorts[0].markdown, "original short");
        assert!(Decision::Inherit.allows_original_media());
        assert!(!replacement.allows_original_media());
        assert!(!Decision::Hidden.allows_original_media());
    }
}
