//! Small, non-recursive lexical highlighter shared by Worker and browser.
//! Only constant span delimiters are trusted HTML. All source bytes stay Text.
use pulldown_cmark::{CowStr, Event};

pub(super) fn canonical(lang: &str) -> &str {
    match lang {
        "rs" => "rust",
        "py" => "python",
        "js" | "jsx" | "mjs" => "javascript",
        "ts" | "tsx" => "typescript",
        "sh" | "zsh" | "shell" => "bash",
        "c++" | "cc" | "hpp" => "cpp",
        "c#" | "cs" => "csharp",
        "golang" => "go",
        "rb" => "ruby",
        "yml" => "yaml",
        "htm" => "html",
        "postgresql" | "mysql" => "sql",
        _ => lang,
    }
}

const C_FAMILY: &str = "if else while for do switch case default break continue return void bool int float double long short char unsigned signed const static struct enum union extern sizeof typedef class public private protected new this true false null try catch throw finally import package interface extends implements abstract final super override virtual namespace using template typename auto async await var string String include define nullptr";
fn keywords(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "rust" => {
            "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while yield bool char str usize isize u8 u16 u32 u64 u128 i8 i16 i32 i64 i128 f32 f64 String Vec Option Result Ok Err Some None"
        }
        "javascript" | "typescript" => {
            "async await break case catch class const continue debugger default delete do else export extends false finally for from function if import in instanceof let new null of return static super switch this throw true try typeof undefined var void while yield as type interface enum implements public private readonly declare abstract number boolean string any unknown never"
        }
        "python" => {
            "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield match case"
        }
        "go" => {
            "break default func interface select case defer go map struct chan else goto package switch const fallthrough if range type continue for import return var true false nil string int error bool"
        }
        "c" | "cpp" | "java" | "csharp" => C_FAMILY,
        "bash" => {
            "case do done elif else esac fi for function if in then until while echo export local return set source true false sudo cd printf exit"
        }
        "ruby" => {
            "begin break case class def do else elsif end ensure false for if in module next nil not or raise rescue return self then true unless until when while yield"
        }
        "sql" => {
            "select as distinct from where group by order asc desc join inner left right outer on union all insert into values update set delete create alter drop table index primary key default null true false and or not is like having limit offset count sum case when then else end with returning"
        }
        "json" | "yaml" | "toml" => "null true false",
        "html" | "xml" | "css" => "",
        _ => return None,
    })
}

const COMMENT: &str = r#"<span class="md-comment">"#;
const STRING: &str = r#"<span class="md-string">"#;
const KEYWORD: &str = r#"<span class="md-keyword">"#;
const NUMBER: &str = r#"<span class="md-number">"#;
const NAME: &str = r#"<span class="md-name">"#;

pub(super) fn emit<'a>(out: &mut Vec<Event<'a>>, lang: &str, text: CowStr<'a>, budget: &mut usize) {
    // Keep large listings readable without inflating the event and HTML budgets.
    let Some(words) = keywords(lang).filter(|_| text.len() <= 64 * 1024 && *budget > 0) else {
        out.push(Event::Text(text));
        return;
    };
    let hash = matches!(lang, "bash" | "ruby" | "python" | "toml" | "yaml");
    let markup = matches!(lang, "html" | "xml");
    let slash = matches!(
        lang,
        "rust" | "javascript" | "typescript" | "java" | "cpp" | "c" | "csharp" | "go"
    );
    let mut plain = 0;
    let mut pos = 0;
    while pos < text.len() && *budget > 0 {
        let rest = &text[pos..];
        let first = rest.as_bytes()[0];
        let (len, tag) = if (hash && first == b'#')
            || (slash && rest.starts_with("//"))
            || (lang == "sql" && rest.starts_with("--"))
        {
            (rest.find('\n').unwrap_or(rest.len()), COMMENT)
        } else if (slash || matches!(lang, "css" | "sql")) && rest.starts_with("/*") {
            (rest[2..].find("*/").map_or(rest.len(), |i| i + 4), COMMENT)
        } else if markup && rest.starts_with("<!--") {
            (rest[4..].find("-->").map_or(rest.len(), |i| i + 7), COMMENT)
        } else if matches!(first, b'"' | b'\'' | b'`')
            && !(markup && first == b'`')
            && !(lang == "rust"
                && first == b'\''
                && rest.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic)
                && rest.as_bytes().get(2) != Some(&b'\''))
        {
            let len = quoted(rest, first);
            (
                len,
                if lang == "json" && rest[len..].trim_start().starts_with(':') {
                    NAME
                } else {
                    STRING
                },
            )
        } else if first.is_ascii_digit() {
            (
                rest.bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
                    .count(),
                NUMBER,
            )
        } else if first.is_ascii_alphabetic() || first == b'_' {
            let len = rest
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            let word = &rest[..len];
            let tag = if markup && text[..pos].ends_with(['<', '/'])
                || words.split_ascii_whitespace().any(|w| {
                    if lang == "sql" {
                        word.eq_ignore_ascii_case(w)
                    } else {
                        word == w
                    }
                }) {
                KEYWORD
            } else if rest[len..].starts_with(['(', '!'])
                || (matches!(lang, "yaml" | "css" | "toml")
                    && rest[len..].trim_start().starts_with([':', '=']))
            {
                NAME
            } else {
                pos += len;
                continue;
            };
            (len, tag)
        } else {
            pos += rest.chars().next().unwrap().len_utf8();
            continue;
        };
        if pos > plain {
            out.push(Event::Text(text[plain..pos].to_owned().into()));
        }
        out.extend([
            Event::Html(tag.into()),
            Event::Text(rest[..len].to_owned().into()),
            Event::Html("</span>".into()),
        ]);
        *budget -= 1;
        pos += len;
        plain = pos;
    }
    if plain == 0 {
        out.push(Event::Text(text));
    } else if plain < text.len() {
        out.push(Event::Text(text[plain..].to_owned().into()));
    }
}

fn quoted(rest: &str, quote: u8) -> usize {
    let mut escaped = false;
    for (i, b) in rest.bytes().enumerate().skip(1) {
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == quote {
            return i + 1;
        } else if b == b'\n' && quote != b'`' {
            return i;
        }
    }
    rest.len()
}
