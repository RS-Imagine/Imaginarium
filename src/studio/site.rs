//! Public site identity. The Worker uses this exact schema for a published snapshot.
use crate::content::{SITE_INTRO, SITE_NAME};
use serde::{Deserialize, Serialize};

/// A presentation choice, never a font name or CSS supplied by the author.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReadingFont {
    #[default]
    Serif,
    Sans,
}

impl ReadingFont {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Serif => "serif",
            Self::Sans => "sans",
        }
    }
}

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub(crate) struct SiteSettings {
    pub(crate) title: String,
    pub(crate) headline: String,
    pub(crate) subtitle: String,
    pub(crate) default_author: String,
    pub(crate) description: String,
    pub(crate) footer: String,
    pub(crate) about: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) icon_id: Option<String>,
    #[serde(default, alias = "readingFont")]
    pub(crate) reading_font: ReadingFont,
}

impl Default for SiteSettings {
    fn default() -> Self {
        Self {
            title: SITE_NAME.to_owned(),
            reading_font: ReadingFont::default(),
            headline: "个人写作空间".to_owned(),
            subtitle: "笔记与文章".to_owned(),
            default_author: String::new(),
            description: SITE_INTRO.to_owned(),
            footer: String::new(),
            icon_id: None,
            about: "文章留给需要多写几段的事，短记留给当天想记下的一句话。\n\n[读文章](/articles/) · [看短记](/shorts/)".to_owned(),
        }
    }
}

impl SiteSettings {
    pub(crate) fn normalize(&mut self) {
        for field in [
            &mut self.title,
            &mut self.headline,
            &mut self.subtitle,
            &mut self.default_author,
            &mut self.description,
            &mut self.footer,
        ] {
            *field = field.trim().to_owned();
        }
        self.about = self.about.replace("\r\n", "\n").trim().to_owned();
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.icon_id.as_deref().is_some_and(|id| {
            id.len() != 32
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        }) {
            return Err("网站图标标识无效。");
        }
        if self.title.is_empty() {
            return Err("请填写网站标题。");
        }
        for (value, limit, message) in [
            (
                self.title.as_str(),
                120,
                "网站标题最多 120 个字符，不能换行。",
            ),
            (&self.headline, 160, "首页大标题最多 160 个字符，不能换行。"),
            (&self.subtitle, 240, "首页副标题最多 240 个字符，不能换行。"),
            (
                &self.default_author,
                80,
                "默认作者最多 80 个字符，不能换行。",
            ),
            (
                &self.description,
                400,
                "网站描述最多 400 个字符，不能换行。",
            ),
            (&self.footer, 240, "页脚文字最多 240 个字符，不能换行。"),
        ] {
            if value.encode_utf16().count() > limit || value.chars().any(char::is_control) {
                return Err(message);
            }
        }
        if self.about.len() > 6 * 1024
            || self
                .about
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        {
            return Err("关于页面的 Markdown 最多 6 KiB，不能含无效控制字符。");
        }
        Ok(())
    }

    pub(crate) fn byline<'a>(&'a self, mut names: Vec<&'a str>) -> Vec<&'a str> {
        if names.is_empty() && !self.default_author.is_empty() {
            names.push(&self.default_author);
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pre_font_site_records_keep_the_original_reading_style() {
        let mut row = serde_json::to_value(SiteSettings::default()).unwrap();
        row.as_object_mut().unwrap().remove("reading_font");
        let mut settings: SiteSettings = serde_json::from_value(row).unwrap();
        settings.normalize();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.reading_font, ReadingFont::Serif);
        assert!(settings.byline(vec![]).is_empty());
        assert!(settings == SiteSettings::default());
    }

    #[test]
    fn reading_font_roundtrips_without_changing_the_public_snapshot() {
        let public = SiteSettings::default();
        let mut draft = public.clone();
        draft.reading_font = ReadingFont::Sans;
        draft.normalize();
        let row = serde_json::to_value(&draft).unwrap();
        assert_eq!(row["reading_font"], "sans");
        let saved = serde_json::from_value::<SiteSettings>(row).unwrap();
        assert!(saved == draft);
        assert_eq!(public.reading_font.key(), "serif");
        assert_eq!(saved.reading_font.key(), "sans");
    }

    #[test]
    fn reading_font_is_a_closed_set_even_with_cloudink_spelling() {
        let mut row = serde_json::to_value(SiteSettings::default()).unwrap();
        row.as_object_mut().unwrap().remove("reading_font");
        row["readingFont"] = json!("sans");
        assert_eq!(
            serde_json::from_value::<SiteSettings>(row.clone())
                .unwrap()
                .reading_font,
            ReadingFont::Sans
        );
        for invalid in [
            json!(""),
            json!("SANS"),
            json!("serif; color:red"),
            json!(null),
            json!(1),
        ] {
            row["readingFont"] = invalid;
            assert!(serde_json::from_value::<SiteSettings>(row.clone()).is_err());
        }
    }
}
