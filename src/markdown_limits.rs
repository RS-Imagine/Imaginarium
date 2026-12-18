//! Cheap input checks shared by the Worker, Studio shell and lazy editor.
// Shared by the editor, Worker and R2 reads. Measure UTF-8 after CRLF
// normalization, independently of form encoding and snapshot JSON escaping.
pub(crate) const MARKDOWN_LIMIT: usize = 1024 * 1024;
pub(crate) const TOO_LONG: &str = "正文超过 1 MiB（UTF-8），请拆分后再保存。";
pub(crate) const TOO_COMPLEX: &str = "Markdown 排版过于复杂，请减少嵌套、表格或标题后重试。";

pub(crate) fn check_source(source: &str) -> Result<(), &'static str> {
    if source.len() > MARKDOWN_LIMIT {
        return Err(TOO_LONG);
    }
    // Bound the parser's first-pass syntax tree before collecting events.
    // In particular, unmatched inline delimiters still allocate nodes.
    const MARKERS: usize = 192 * 1024;
    if source.len() > MARKERS
        && source
            .bytes()
            .filter(|c| {
                matches!(
                    c,
                    b'[' | b']' | b'<' | b'>' | b'*' | b'_' | b'~' | b'|' | b'`' | b'\\'
                )
            })
            .nth(MARKERS)
            .is_some()
    {
        return Err(TOO_COMPLEX);
    }
    Ok(())
}
