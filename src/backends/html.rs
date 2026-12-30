//! What the HTML backends share: rendering their templates, escaping and section IDs

use crate::graph::inlines::without_footnotes;
use crate::graph::references::{converted_path, other_document};
use jiff::ZonedDateTime;
use log::warn;
use minijinja::{AutoEscape, Environment, Value, context, value::Serde};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;
use std::sync::Mutex;

use crate::errors::ConversionError;
use crate::graph::asg::{Asg, Doctype};
use crate::graph::blocks::Block;
use crate::graph::lists::{NumeralStyle, parse_start};
use crate::graph::tables::{self, Sections};
use crate::graph::toc::{Toc, parse_levels};

/// Escapes the characters that would otherwise be read as markup when placed in HTML text.
/// Quotation marks are left alone, as in Asciidoctor's output. Like Asciidoctor, an ampersand that
/// already starts a character reference (`&amp;`, `&#8217;`, `&#x2014;`) is kept as it is: the
/// parser makes character references of replacements and of references the author wrote, but
/// inside spans they can be merged into the surrounding text.
fn escape_text(text: &str) -> String {
    static CHARREF: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"&((?:[a-zA-Z][a-zA-Z]+\d{0,2}|#\d\d\d{0,4}|#[xX][\da-fA-F][\da-fA-F][\da-fA-F]{0,3});)?")
            .unwrap()
    });
    let text = CHARREF.replace_all(text, |caps: &regex::Captures| match caps.get(1) {
        Some(reference) => format!("&{}", reference.as_str()),
        None => "&amp;".to_string(),
    });
    text.replace('<', "&lt;").replace('>', "&gt;")
}

/// Escapes text for use inside a double-quoted HTML attribute value.
fn escape_attr(text: &str) -> String {
    escape_text(text).replace('"', "&quot;")
}

/// The styles of an open block that Asciidoctor makes it something else, rather than a class
const OPEN_BLOCK_STYLES: [&str; 10] = [
    "example",
    "literal",
    "pass",
    "sidebar",
    "source",
    "listing",
    "stem",
    "latexmath",
    "asciimath",
    "normal",
];

/// The class an open block gets from its style (`[abstract]`, or one we don't know), if it has one
fn open_block_style(block: &Value) -> Option<String> {
    let style = block
        .get_attr("metadata")
        .ok()?
        .get_attr("attributes")
        .ok()?
        .get_attr("positional_1")
        .ok()?;
    let style = style.as_str()?.trim();
    let usable = !style.is_empty() && !OPEN_BLOCK_STYLES.contains(&style);
    usable.then(|| style.to_string())
}

/// A block's attribute, as the templates see the block
fn attribute(block: &Value, name: &str) -> Option<String> {
    let attributes = block
        .get_attr("metadata")
        .ok()?
        .get_attr("attributes")
        .ok()?;
    attributes.get_attr(name).ok()?.as_str().map(str::to_string)
}

/// Whether a block has this option (`%name`, or in `options=`)
fn has_option(block: &Value, name: &str) -> bool {
    let options = block
        .get_attr("metadata")
        .and_then(|metadata| metadata.get_attr("options"))
        .and_then(|options| options.try_iter())
        .is_ok_and(|mut options| options.any(|option| option.as_str() == Some(name)));
    options
        || ["options", "opts"]
            .into_iter()
            .filter_map(|key| attribute(block, key))
            .any(|value| value.split([',', ' ']).any(|option| option.trim() == name))
}

/// What an `<ol>` says about its numbers: its `style` (the one the list was given, whether or not
/// we know it, or else its marker's), the `type` for the style, `start` and `reversed`. The `type`
/// is left out if only the marker says so (`from_marker`)
fn list_numbering(block: &Value) -> Value {
    let marker = block.get_attr("marker").ok();
    let from_marker =
        NumeralStyle::from_marker(marker.as_ref().and_then(Value::as_str).unwrap_or_default());
    let given = attribute(block, "positional_1").filter(|style| !style.is_empty());
    let html_type = match &given {
        Some(style) => NumeralStyle::from_name(style),
        None => Some(from_marker),
    }
    .and_then(|style| style.html_type());
    context! {
        from_marker => given.is_none(),
        style => given.unwrap_or_else(|| from_marker.name().to_string()),
        type => html_type,
        start => attribute(block, "start").and_then(|start| parse_start(&start)),
        reversed => has_option(block, "reversed"),
    }
}

/// A table's rows, each a list of cells, as its `head`, `body` and `foot`
fn table_sections(table: &Value) -> Value {
    let cells: Vec<Value> = table
        .get_attr("blocks")
        .and_then(|cells| cells.try_iter())
        .map(|cells| cells.collect())
        .unwrap_or_default();
    let columns = attribute(table, "cols")
        .and_then(|columns| columns.parse().ok())
        .unwrap_or(1);
    let span = |cell: &Value, name: &str| {
        let span = cell.get_attr(name).ok();
        span.and_then(|span| span.as_usize()).unwrap_or(1)
    };
    let spans = cells
        .iter()
        .map(|cell| (span(cell, "colspan"), span(cell, "rowspan")));
    let rows: Vec<Value> = tables::rows(&tables::place(spans, columns))
        .into_iter()
        .map(|row| Value::from(cells[row].to_vec()))
        .collect();
    let sections = Sections::new(
        rows,
        has_option(table, "header"),
        has_option(table, "footer"),
    );
    // each column's width, as a percentage, or none
    let given = table
        .get_attr("column_widths")
        .ok()
        .filter(|widths| !widths.is_undefined())
        .and_then(|widths| widths.try_iter().ok());
    let widths: Vec<Option<f64>> = if has_option(table, "autowidth") {
        vec![None; columns.max(1)]
    } else if let Some(given) = given {
        given.map(|width| f64::try_from(width).ok()).collect()
    } else {
        tables::even_widths(columns.max(1))
    };
    let widths: Vec<Option<String>> = widths
        .into_iter()
        .map(|width| width.map(|width| width.to_string()))
        .collect();
    let one_row = |row: Option<Value>| row.into_iter().collect::<Vec<_>>();
    context! {
        widths,
        head => one_row(sections.head),
        body => sections.body,
        foot => one_row(sections.foot),
    }
}

/// Whether a list item's checkbox is checked, or none if it doesn't have one
fn checked(item: &Value) -> Option<bool> {
    attribute(item, "checkbox").map(|_| attribute(item, "checked").is_some())
}

/// Whether any of a list's items has a checkbox
fn is_checklist(list: &Value) -> bool {
    list.get_attr("items")
        .and_then(|items| items.try_iter())
        .is_ok_and(|mut items| items.any(|item| checked(&item).is_some()))
}

/// Where a block starts, as a key to find it by
pub(super) fn location_key(line: usize, col: usize, files: &[String]) -> String {
    format!("{line}:{col}:{}", files.join("\u{0}"))
}

/// Every section's ID (the one it was given, or the one the parser generated), by where the
/// section starts. A file that is included twice has two sections in one place, so each place
/// has its IDs in document order
fn section_ids_by_location(graph: &Asg) -> HashMap<String, Vec<String>> {
    fn collect(block: &Block, ids: &mut HashMap<String, Vec<String>>) {
        if let (Some(id), Some(start)) = (block.section_id(), block.locations().first()) {
            let key = location_key(start.line, start.col, &start.file);
            ids.entry(key).or_default().push(id);
        }
        for child in block.child_blocks() {
            collect(child, ids);
        }
    }
    let mut ids = HashMap::new();
    for block in &graph.blocks {
        collect(block, &mut ids);
    }
    ids
}

/// The `location_key` of a block, as the templates see it
pub(super) fn location_key_of(block: &Value) -> Option<String> {
    let start = block
        .get_attr("location")
        .ok()?
        .get_item(&Value::from(0))
        .ok()?;
    let line = start.get_attr("line").ok()?.as_usize()?;
    let col = start.get_attr("col").ok()?.as_usize()?;
    let files: Vec<String> = start
        .get_attr("file")
        .ok()
        .and_then(|file| file.try_iter().ok())
        .map(|files| files.map(|file| file.to_string()).collect())
        .unwrap_or_default();
    Some(location_key(line, col, &files))
}

/// The `rel` of a link with these attributes, if it needs one: a page in a new window
/// (`window=_blank`) doesn't get to control this one, and search engines can be asked not to
/// follow it (`opts=nofollow`)
fn link_rel(metadata: &Value) -> Option<String> {
    let attribute = |name: &str| {
        let value = metadata.get_attr("attributes").ok()?.get_attr(name).ok()?;
        value.as_str().map(str::to_string)
    };
    let mut options: Vec<String> = ["opts", "options"]
        .iter()
        .filter_map(|name| attribute(name))
        .flat_map(|list| list.split(',').map(str::to_string).collect::<Vec<_>>())
        .collect();
    if let Ok(listed) = metadata.get_attr("options")
        && let Ok(listed) = listed.try_iter()
    {
        options.extend(listed.map(|option| option.to_string()));
    }
    let has = |name: &str| options.iter().any(|option| option.trim() == name);
    let window = attribute("window");
    let noopener = window.as_deref() == Some("_blank") || (window.is_some() && has("noopener"));
    let rel: Vec<&str> = [("nofollow", has("nofollow")), ("noopener", noopener)]
        .into_iter()
        .filter_map(|(name, applies)| applies.then_some(name))
        .collect();
    (!rel.is_empty()).then(|| rel.join(" "))
}

/// What is left of some HTML without its tags, for places that can only hold text
fn strip_tags(html: &str) -> String {
    static TAG: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]*>").unwrap());
    TAG.replace_all(html, "").trim().to_string()
}

/// What is left of some HTML without its links and anchors, for text that is in a link itself
fn drop_anchors(html: &str) -> String {
    static ANCHOR: Lazy<Regex> = Lazy::new(|| Regex::new(r"<(?:a\b[^>]*|/a)>").unwrap());
    ANCHOR.replace_all(html, "").into_owned()
}

/// Asciidoctor's fallback alt text for an image: the file name without folders or (only the
/// last) extension, with spaces in place of hyphens and underscores (e.g., `img/my-pic_1.png`
/// becomes "my pic 1", and `my.pic.v2.png` becomes "my.pic.v2").
pub(super) fn default_image_alt(target: &str) -> String {
    let file_name = target.rsplit('/').next().unwrap_or(target);
    let stem = file_name
        .rsplit_once('.')
        .map_or(file_name, |(stem, _)| stem);
    stem.replace(['-', '_'], " ")
}

/// Renders the template named `base_template` after loading all of `templates` into a fresh
/// environment; each backend gets its own environment, so template names can repeat across them.
/// `add_helpers` registers the functions only that backend's templates use.
pub(super) fn render(
    graph: &Asg,
    templates: &[(&'static str, &'static str)],
    base_template: &str,
    add_helpers: impl FnOnce(&mut Environment<'static>),
) -> Result<String, ConversionError> {
    // Content is already entity-encoded by the parser, so don't escape a second time.
    let mut env = Environment::new();
    env.set_auto_escape_callback(|_| AutoEscape::None);
    // lets templates report recoverable problems in the document (e.g., unsupported titles)
    env.add_function("warn", |message: String| {
        warn!("{message}");
        String::new()
    });
    let language = graph
        .language
        .clone()
        .filter(|language| !language.is_empty())
        .unwrap_or_else(|| "en".to_string());
    env.add_function("language", move || language.clone());
    // a section's ID: the one it was given, or the one the parser generated (see
    // `crate::graph::ids`); none if `sectids` is unset
    let section_ids = section_ids_by_location(graph);
    // templates ask once for each section, in document order
    let asked: Mutex<HashMap<String, usize>> = Mutex::default();
    env.add_function("section_id", move |section: Value| -> Option<String> {
        let key = location_key_of(&section)?;
        let ids = section_ids.get(&key)?;
        let mut asked = asked.lock().ok()?;
        let count = asked.entry(key).or_default();
        let id = ids[*count % ids.len()].clone();
        *count += 1;
        Some(id)
    });
    env.add_function("link_rel", |metadata: Value| link_rel(&metadata));
    // where a cross reference goes: an ID, or another document, which would be HTML too
    env.add_function("xref_address", |target: String| {
        match other_document(&target) {
            Some((path, "")) => converted_path(path, "html"),
            Some((path, id)) => format!("{}#{id}", converted_path(path, "html")),
            None => format!("#{target}"),
        }
    });
    // the other document a cross reference goes to, or none
    env.add_function("xref_document", |target: String| -> Option<String> {
        other_document(&target).map(|(path, _)| converted_path(path, "html"))
    });
    env.add_function("open_block_style", |block: Value| -> Option<String> {
        open_block_style(&block)
    });
    // The parser leaves special characters in text as they were written (and makes character
    // references of replacements, which must not be escaped again), so templates escape text and
    // attribute values themselves
    env.add_function("has_option", |block: Value, name: String| {
        has_option(&block, &name)
    });
    env.add_function("table_sections", |table: Value| table_sections(&table));
    env.add_function("checked", |item: Value| checked(&item));
    env.add_function("is_checklist", |list: Value| is_checklist(&list));
    env.add_function("list_numbering", |block: Value| list_numbering(&block));
    env.add_filter("escape_text", |text: String| escape_text(&text));
    env.add_filter("escape_attr", |text: String| escape_attr(&text));
    // (minijinja's own `trim` does both ends)
    env.add_filter("trim_end_spaces", |text: String| {
        text.trim_end_matches(' ').to_string()
    });
    env.add_filter("strip_tags", |html: String| strip_tags(&html));
    env.add_filter("drop_anchors", |html: String| drop_anchors(&html));
    // the document's table of contents, or none
    let toc = Toc::of(graph);
    env.add_function("toc", move || Serde(toc.clone()));
    // how deep a `toc::[levels=...]` macro goes
    env.add_function("toc_levels", |levels: String| parse_levels(&levels));
    // how many blocks come before the first section
    let leading = graph
        .blocks
        .iter()
        .position(|block| matches!(block, Block::Section(_)))
        .unwrap_or(graph.blocks.len());
    env.add_function("leading_blocks", move || leading);
    // what the backend's own templates need
    add_helpers(&mut env);
    for &(name, template) in templates {
        env.add_template(name, template)
            .unwrap_or_else(|_| panic!("Error loading template: {}", name))
    }
    // set up context
    let build_ctx =
        context!(current_time => ZonedDateTime::now().strftime("%Y-%m-%d %H:%M:%S %z").to_string());
    let tmpl = env
        .get_template(base_template)
        .expect("Error finding base template.");

    // do the rendering; since minijinja 3, serde types have to be wrapped in `Serde` explicitly
    // the revision line isn't part of the graph's serialized form (the ASG has no place for it)
    let revision = graph
        .header
        .as_ref()
        .and_then(|header| header.revision.clone());
    // the page's `<title>` can only hold text, so it takes the title without its footnotes (and
    // rendering them there would register them a second time)
    let title = graph.header.as_ref().map(|header| header.title.as_slice());
    let page_title = without_footnotes(title.unwrap_or_default());
    let doctype = match graph.doctype {
        Doctype::Book => "book",
        _ => "article",
    };
    Ok(tmpl.render(context!(
        graph => Serde(graph),
        revision => Serde(revision),
        page_title => Serde(page_title),
        document_type => doctype,
        ..build_ctx
    ))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::all_three("a < b & c > d", "a &lt; b &amp; c &gt; d")]
    #[case::quotes_untouched("say \"hi\"", "say \"hi\"")]
    #[case::character_references_kept(
        "a &amp; b &#8217; c &#x2014; d &lt;",
        "a &amp; b &#8217; c &#x2014; d &lt;"
    )]
    #[case::not_a_reference("AT&T; and &x;", "AT&amp;T; and &amp;x;")]
    fn test_escape_text(#[case] text: &str, #[case] expected: &str) {
        assert_eq!(escape_text(text), expected);
    }

    #[rstest]
    #[case::plain("pixel.png", "pixel")]
    #[case::separators("my-other_pixel.png", "my other pixel")]
    #[case::folders("img/sub/pic.jpg", "pic")]
    #[case::dots_in_name("img/my.pic.v2.png", "my.pic.v2")]
    #[case::no_extension("noext", "noext")]
    fn test_default_image_alt(#[case] target: &str, #[case] expected: &str) {
        assert_eq!(default_image_alt(target), expected);
    }

    #[test]
    fn test_escape_attr_escapes_quotes_too() {
        assert_eq!(
            escape_attr("a \"b\" & <c>"),
            "a &quot;b&quot; &amp; &lt;c&gt;"
        );
    }
}
