//! The HTMLBook backend (<https://oreillymedia.github.io/HTMLBook/>)

use minijinja::value::Serde;

use crate::errors::ConversionError;
use crate::graph::asg::Asg;
use crate::graph::inlines::{Inline, InlineLiteralName};

use super::html;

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
    html::render(graph, &templates, HTMLBOOK_TEMPLATE.0, |env| {
        add_helpers(env, graph)
    })
}

/// Renders only the contents of the document body as HTMLBook, i.e., without the `<html>`,
/// `<head>` and `<body>` elements or the document's title and authors, for embedding in another
/// page.
pub fn render_htmlbook_embedded(graph: &Asg) -> Result<String, ConversionError> {
    let templates = gather_htmlbook_templates(false);
    html::render(graph, &templates, HTMLBOOK_EMBED_TEMPLATE.0, |env| {
        add_helpers(env, graph)
    })
}

/// The functions only the HTMLBook templates use
fn add_helpers(env: &mut minijinja::Environment<'static>, graph: &Asg) {
    let title = graph
        .header
        .as_ref()
        .map(|header| split_subtitle(&header.title))
        .unwrap_or_default();
    env.add_function("title_parts", move || Serde(title.clone()));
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
