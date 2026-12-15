mod dates;
mod edge;
mod feed;
mod live_assets;
mod model;
mod owner_login;
mod routes;
mod search_text;
pub(crate) mod site;
mod styles;
mod ui;

const LOGIN: &str = "/studio/login";

use crate::studio_identifiers::private_image_id;

// JSON escaping may expand each byte of Markdown to six bytes. Both the
// publication reader/writer and the private exporter use this ceiling.
pub(crate) const SNAPSHOT_LIMIT: usize = 6 * crate::markdown::MARKDOWN_LIMIT + 16 * 1024;
