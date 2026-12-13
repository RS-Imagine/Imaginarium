pub const SITE_NAME: &str = "Imaginarium";
pub const SITE_NAME_LANG: &str = "en";
pub const SITE_INTRO: &str = "这是我的个人写作空间，收着一些值得写下来的事。";

pub const ABOUT_URL: &str = "/about/";
pub const ABOUT_TITLE: &str = "关于本站";
pub const ABOUT_MARKDOWN: &str = r#"
这里收着两种写作。文章给需要多写几段的事，短记留给当天想记下的一句话。

## 从这里读起

- [文章](/articles/)按年月整理，可以从任意一篇读起。
- [短记](/shorts/)按北京时间排列，也可以从日历选一天。
"#;

pub const PUBLIC_IMAGES: &[(&str, &[u8])] = &[(
    "/media/rain-window.png",
    include_bytes!("../assets/rain-window.png"),
)];

pub const ARTICLES_URL: &str = "/articles/";
pub const ARTICLES_INTRO: &str = "收在这里的文章，可以从任意一篇读起。";

#[derive(PartialEq)]
pub struct Article {
    pub example: bool,
    pub url: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub date: &'static str,
    pub authors: &'static [&'static str],
    pub markdown: &'static str,
}
