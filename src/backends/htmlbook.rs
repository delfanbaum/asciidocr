//! The HTMLBook backend (<https://oreillymedia.github.io/HTMLBook/>)

use minijinja::{Value, value::Serde};
use once_cell::sync::Lazy;
use regex::{Captures, Regex};

use crate::errors::ConversionError;
use crate::graph::asg::Asg;
use crate::graph::blocks::Block;
use crate::graph::inlines::{Inline, InlineLiteralName};

use super::html::{self, default_image_alt};

/// The roles that make a block one of a book's covers
const COVER_ROLES: [&str; 4] = [
    "front-cover",
    "inside-front-cover",
    "inside-back-cover",
    "back-cover",
];

static HTMLBOOK_TEMPLATE: (&str, &str) = (
    "htmlbook.html",
    include_str!("../../templates/htmlbook/htmlbook.html.jinja"),
);
static HTMLBOOK_EMBED_TEMPLATE: (&str, &str) = (
    "htmlbook.html", // still call it "htmlbook" for easy "base" template reference
    include_str!("../../templates/htmlbook/embed.html.jinja"),
);
static BLOCKS_TEMPLATE: (&str, &str) = (
    "block.html",
    include_str!("../../templates/htmlbook/block.html.jinja"),
);
static INLINES_TEMPLATE: (&str, &str) = (
    "inline.html",
    include_str!("../../templates/htmlbook/inline.html.jinja"),
);

/// Renders HTMLBook, which is HTML5 compliant, and includes no styles and no extraneous `<div>`
/// enclosure. Useful when you just want a "plain" HTML representation.
pub fn render_htmlbook(graph: &Asg) -> Result<String, ConversionError> {
    let templates = gather_htmlbook_templates(true);
    let html = html::render(graph, &templates, HTMLBOOK_TEMPLATE.0, |env| {
        add_helpers(env, graph)
    })?;
    Ok(to_xml_references(&html))
}

/// Renders only the contents of the document body as HTMLBook, i.e., without the `<html>`,
/// `<head>` and `<body>` elements or the document's title and authors, for embedding in another
/// page.
pub fn render_htmlbook_embedded(graph: &Asg) -> Result<String, ConversionError> {
    let templates = gather_htmlbook_templates(false);
    let html = html::render(graph, &templates, HTMLBOOK_EMBED_TEMPLATE.0, |env| {
        add_helpers(env, graph)
    })?;
    Ok(to_xml_references(&html))
}

/// HTMLBook is XHTML, and XML has only five named character references, so the others become
/// their characters. One that HTML doesn't know either is text. In scripts, styles, CDATA and
/// comments (from passthroughs) `&name;` is no reference, so those are left as they are
fn to_xml_references(html: &str) -> String {
    static NAMED: Lazy<Regex> = Lazy::new(|| {
        Regex::new(concat!(
            r"(?s)(?i:<script\b.*?</script>|<style\b.*?</style>)",
            r"|<!\[CDATA\[.*?\]\]>|<!--.*?-->",
            r"|&([A-Za-z][A-Za-z0-9]*);",
        ))
        .expect("a valid pattern")
    });
    NAMED
        .replace_all(html, |found: &Captures| {
            let Some(name) = found.get(1).map(|name| name.as_str()) else {
                return found[0].to_string();
            };
            if matches!(name, "amp" | "lt" | "gt" | "quot" | "apos") {
                return found[0].to_string();
            }
            let decoded = html_escape::decode_html_entities(&found[0]);
            if decoded == found[0] {
                format!("&amp;{name};")
            } else {
                // `&LT;` and the like stand for characters that would be markup
                decoded
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('"', "&quot;")
            }
        })
        .into_owned()
}

/// The functions only the HTMLBook templates use
fn add_helpers(env: &mut minijinja::Environment<'static>, graph: &Asg) {
    let title = graph
        .header
        .as_ref()
        .map(|header| split_subtitle(&header.title))
        .unwrap_or_default();
    env.add_function("title_parts", move || Serde(title.clone()));
    let language = graph
        .language
        .clone()
        .filter(|language| !language.is_empty())
        .unwrap_or_else(|| "en".to_string());
    env.add_function("language", move || language.clone());
    env.add_function("image_alt", |target: String| default_image_alt(&target));
    env.add_function("is_cover", |block: Value| is_cover(&block));
    // how many blocks come before the first section
    let leading = graph
        .blocks
        .iter()
        .position(|block| matches!(block, Block::Section(_)))
        .unwrap_or(graph.blocks.len());
    env.add_function("leading_blocks", move || leading);
}

/// Whether a block, as the templates see it, has one of the `COVER_ROLES`
fn is_cover(block: &Value) -> bool {
    block
        .get_attr("metadata")
        .and_then(|metadata| metadata.get_attr("roles"))
        .and_then(|roles| roles.try_iter())
        .is_ok_and(|mut roles| {
            roles.any(|role| {
                role.as_str()
                    .is_some_and(|role| COVER_ROLES.contains(&role))
            })
        })
}

/// A title and its subtitle: as in Asciidoctor, what follows the last colon and space. Only one
/// in the title's own text counts, not one inside formatting
fn split_subtitle(title: &[Inline]) -> (Vec<Inline>, Vec<Inline>) {
    for (index, inline) in title.iter().enumerate().rev() {
        let Inline::InlineLiteral(literal) = inline else {
            continue;
        };
        if !matches!(literal.name, InlineLiteralName::Text) {
            continue;
        }
        let value = literal.value();
        let Some((before, after)) = value.rsplit_once(": ") else {
            continue;
        };
        let mut main = title[..index].to_vec();
        if !before.is_empty() {
            main.push(Inline::InlineLiteral(
                literal.with_value(before.to_string()),
            ));
        }
        let mut subtitle = vec![];
        if !after.is_empty() {
            subtitle.push(Inline::InlineLiteral(literal.with_value(after.to_string())));
        }
        subtitle.extend_from_slice(&title[index + 1..]);
        // a colon at the start or end of the title separates nothing
        if main.is_empty() || subtitle.is_empty() {
            break;
        }
        return (main, subtitle);
    }
    (title.to_vec(), vec![])
}

fn gather_htmlbook_templates(full_document: bool) -> Vec<(&'static str, &'static str)> {
    let base_template = if full_document {
        HTMLBOOK_TEMPLATE
    } else {
        HTMLBOOK_EMBED_TEMPLATE
    };
    vec![base_template, INLINES_TEMPLATE, BLOCKS_TEMPLATE]
}
