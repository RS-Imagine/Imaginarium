use super::dates::Dates;
use serde::{Deserialize, Serialize};

pub(super) use crate::studio_identifiers::valid_id;

pub(super) use crate::markdown::MARKDOWN_LIMIT;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Article,
    Short,
}

impl Kind {
    pub(super) fn from_segment(segment: &str) -> Option<Self> {
        match segment {
            "articles" => Some(Self::Article),
            "shorts" => Some(Self::Short),
            _ => None,
        }
    }

    pub(super) fn segment(self) -> &'static str {
        match self {
            Self::Article => "articles",
            Self::Short => "shorts",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Article => "文章",
            Self::Short => "短记",
        }
    }

    pub(super) fn display_title(self, title: &str) -> &str {
        if self == Self::Short {
            self.label()
        } else {
            title
        }
    }

    pub(super) fn list_url(self) -> String {
        match self {
            Self::Article => crate::content::STUDIO_URL.to_owned(),
            Self::Short => self.draft_base(),
        }
    }

    pub(super) fn draft_base(self) -> String {
        format!("/studio/{}", self.segment())
    }

    pub(super) fn new_url(self) -> String {
        format!("{}/new", self.draft_base())
    }

    pub(super) fn edit_url(self, id: &str) -> String {
        format!("{}/{id}/edit", self.draft_base())
    }

    pub(super) fn preview_url(self, id: &str) -> String {
        format!("{}/{id}/preview", self.draft_base())
    }

    pub(super) fn publication_url(self, id: &str) -> String {
        format!("{}/{id}/publication", self.draft_base())
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum PublicationFilter {
    #[default]
    All,
    Published,
    Draft,
}

impl PublicationFilter {
    pub(super) const OPTIONS: [Self; 3] = [Self::All, Self::Published, Self::Draft];

    pub(super) fn value(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Published => "published",
            Self::Draft => "draft",
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Published => "已发布",
            Self::Draft => "草稿",
        }
    }

    pub(super) fn matches(self, published: bool) -> bool {
        match self {
            Self::All => true,
            Self::Published => published,
            Self::Draft => !published,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct DraftFilter<'a> {
    pub(super) keyword: &'a str,
    pub(super) publication: PublicationFilter,
}

impl<'a> DraftFilter<'a> {
    pub(super) fn new(keyword: &'a str, publication: &str) -> Self {
        Self {
            keyword: keyword.trim(),
            publication: match publication {
                "published" => PublicationFilter::Published,
                "draft" => PublicationFilter::Draft,
                _ => PublicationFilter::All,
            },
        }
    }

    pub(super) fn active(self) -> bool {
        !self.keyword.is_empty() || self.publication != PublicationFilter::All
    }
}

pub(super) fn matches_article_keyword(
    title: &str,
    summary: &str,
    slug: &str,
    needle: &str,
) -> bool {
    format!("{title} {summary} {slug}")
        .to_lowercase()
        .contains(needle)
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
pub(super) struct Fields {
    #[serde(flatten)]
    pub(super) dates: Dates,
    // Proposed address belongs to the private draft header, never to a
    // reader snapshot. Only the publication gate owns the canonical slug.
    #[serde(skip)]
    pub(super) slug: Option<String>,
    pub(super) title: String,
    pub(super) summary: String,
    pub(super) authors: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) author_names: Option<Vec<String>>,
    pub(super) markdown: String,
}

impl Fields {
    pub(super) fn normalize(&mut self, kind: Kind) {
        self.title = self.title.trim().to_owned();
        self.summary = if kind == Kind::Article {
            self.summary.trim().to_owned()
        } else {
            String::new()
        };
        self.authors = self.authors.trim().to_owned();
        if self.markdown.contains('\r') {
            self.markdown = self.markdown.replace("\r\n", "\n");
        }
    }

    pub(super) fn byline(&self) -> Vec<&str> {
        match self.author_names.as_deref() {
            Some(names) => names.iter().map(String::as_str).collect(),
            None if !self.authors.trim().is_empty() => vec![self.authors.trim()],
            None => Vec::new(),
        }
    }

    pub(super) fn author_input(&self) -> String {
        self.byline().join("\n")
    }

    pub(super) fn author_names(input: &str) -> Vec<String> {
        let mut names = Vec::new();
        for line in input.lines() {
            let name = line.trim();
            if !name.is_empty() && !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }
        names
    }

    pub(super) fn validate(&self, kind: Kind) -> Result<(), &'static str> {
        self.dates.resolve(kind == Kind::Short, 0, 0)?;
        if kind == Kind::Article && self.title.is_empty() {
            return Err("请填写文章标题。");
        }
        if self.title.chars().count() > 160 {
            return Err("标题最多 160 个字符。");
        }
        if self.summary.chars().count() > 500 {
            return Err("摘要最多 500 个字符。");
        }
        if self.authors.chars().count() > 200 {
            return Err("署名最多 200 个字符。");
        }
        if let Some(names) = &self.author_names {
            if names
                .iter()
                .any(|name| name.encode_utf16().count() > 80 || name.chars().any(char::is_control))
            {
                return Err("每位作者最多 80 个字符，不能含控制字符。");
            }
            if serde_json::to_vec(names).map_or(true, |encoded| encoded.len() > 600) {
                return Err("署名名单过长，请减少署名或缩短姓名。");
            }
        }
        crate::markdown::check_source(&self.markdown)
    }

    // Old snapshots may contain a title without a body. They must still
    // deserialize and remain withdrawable, but don't create blank notes.
    pub(super) fn validate_write(&self, kind: Kind) -> Result<(), &'static str> {
        self.validate(kind)?;
        if kind == Kind::Short && self.markdown.trim().is_empty() {
            return Err("请写下短记内容或插入图片。");
        }
        Ok(())
    }

    pub(super) fn display_title(&self, kind: Kind) -> &str {
        kind.display_title(&self.title)
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(super) struct Draft {
    pub(super) id: String,
    pub(super) revision: u64,
    pub(super) updated_at: i64,
    pub(super) fields: Fields,
}

pub(super) struct DraftListRow {
    pub(super) draft: Draft,
    pub(super) publication: PublicationStatus,
    pub(super) publish_generation: Option<u64>,
    pub(super) article_path: Option<String>,
}

pub(super) enum PublicationStatus {
    Draft,
    Withdrawn,
    #[cfg(target_arch = "wasm32")]
    Published,
    #[cfg(target_arch = "wasm32")]
    Changed,
    #[cfg(target_arch = "wasm32")]
    Unknown,
}

impl PublicationStatus {
    pub(super) fn visible(&self) -> Option<bool> {
        match self {
            Self::Published | Self::Changed => Some(true),
            Self::Draft | Self::Withdrawn => Some(false),
            Self::Unknown => None,
        }
    }

    pub(super) fn badge(&self) -> (&'static str, &'static str) {
        match self {
            Self::Draft => ("draft", "草稿"),
            Self::Withdrawn => ("draft", "已撤回"),
            #[cfg(target_arch = "wasm32")]
            Self::Published => ("published", "已发布"),
            #[cfg(target_arch = "wasm32")]
            Self::Changed => ("changed", "已发布 · 有未发布修改"),
            #[cfg(target_arch = "wasm32")]
            Self::Unknown => ("unknown", "状态待确认"),
        }
    }
}

/// Only the current section can supply a path. Query values are decoded once
/// and serialized from the list allowlist, never copied from a return URL.
#[derive(Clone, PartialEq)]
pub(super) struct ListContext {
    pub(super) kind: Kind,
    query: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    q: Option<String>,
    filter: Option<String>,
    cursor: Option<String>,
    #[serde(rename = "saved")]
    _saved: Option<u64>,
}

impl ListContext {
    pub(super) fn parse(kind: Kind, raw: Option<&str>) -> Self {
        let mut context = Self {
            kind,
            query: String::new(),
        };
        let Ok(params) = serde_urlencoded::from_str::<ListQuery>(raw.unwrap_or_default()) else {
            return context;
        };
        let keyword = params.q.as_deref().unwrap_or_default();
        let status = params.filter.as_deref().unwrap_or("all");
        if keyword.len() > 1024
            || keyword.contains('\u{fffd}')
            || keyword.chars().any(char::is_control)
            || !matches!(status, "all" | "draft" | "published")
        {
            return context;
        }
        let keyword = keyword.trim();
        let mut fields = Vec::new();
        if !keyword.is_empty() {
            fields.push(("q", keyword));
        }
        if status != "all" {
            fields.push(("filter", status));
        }
        if let Some(cursor) = params.cursor.as_deref() {
            if cursor.is_empty()
                || cursor.len() > 1024
                || cursor.starts_with("//")
                || !cursor
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_./+=~".contains(&c))
            {
                return context;
            }
            fields.push(("cursor", cursor));
        }
        context.query = serde_urlencoded::to_string(fields).unwrap_or_default();
        context
    }

    fn attach(&self, mut path: String) -> String {
        if !self.query.is_empty() {
            path.push('?');
            path.push_str(&self.query);
        }
        path
    }

    pub(super) fn list_url(&self) -> String {
        self.attach(self.kind.list_url())
    }
    pub(super) fn new_url(&self) -> String {
        self.attach(self.kind.new_url())
    }
    pub(super) fn edit_url(&self, id: &str) -> String {
        self.attach(self.kind.edit_url(id))
    }
    pub(super) fn preview_url(&self, id: &str) -> String {
        self.attach(self.kind.preview_url(id))
    }
    pub(super) fn publication_url(&self, id: &str) -> String {
        self.attach(self.kind.publication_url(id))
    }
    pub(super) fn saved_url(&self, id: &str, revision: u64) -> String {
        let sep = if self.query.is_empty() { '?' } else { '&' };
        format!("{}{sep}saved={revision}", self.edit_url(id))
    }
}
