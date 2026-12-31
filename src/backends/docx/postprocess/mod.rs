//! What has to be changed in the XML that docx-rs writes, before it is zipped up. These look
//! for its exact output, so they need checking when it is upgraded.

mod schema;

use docx_rs::XMLDocx;
use log::warn;

use super::writer::{CONTENTS_CONTROL, FOOTNOTE_NUMBER};

/// Makes all the changes
pub(super) fn fix_up(docx: &mut XMLDocx) {
    docx.settings = strip_east_asian_layout_flags(std::mem::take(&mut docx.settings));
    docx.styles = strip_default_normal_style(std::mem::take(&mut docx.styles));
    docx.footnotes = finish_footnotes(std::mem::take(&mut docx.footnotes));
    docx.document = mark_contents(std::mem::take(&mut docx.document));
    docx.document_rels = sort_relationships(std::mem::take(&mut docx.document_rels));
    for part in [&mut docx.document, &mut docx.footnotes] {
        *part = write_small_caps(std::mem::take(part));
    }
    // (last, as the changes above look for docx-rs's own output)
    for part in [
        &mut docx.document,
        &mut docx.styles,
        &mut docx.numberings,
        &mut docx.footnotes,
    ]
    .into_iter()
    .chain(&mut docx.headers)
    {
        *part = schema::order_elements(std::mem::take(part));
    }
}

/// Says so if something we mean to change isn't there, as a new docx-rs might write it
/// another way
fn expect_in_output(part: &str, expected: &str) {
    if !part.contains(expected) {
        warn!("The DOCX file may not look right: expected to find {expected} in it");
    }
}

/// docx-rs can't write small capitals, so the writer asks for something it can and we never use
/// otherwise, which is swapped for them here
fn write_small_caps(part: Vec<u8>) -> Vec<u8> {
    String::from_utf8_lossy(&part)
        .replace("<w:specVanish />", "<w:smallCaps />")
        .into_bytes()
}

/// docx-rs hardcodes `useFELayout` and `balanceSingleByteDoubleByteWidth` into `settings.xml`.
/// Word and LibreOffice treat those as East Asian layout modes and add extra space at the
/// boundaries of bold/italic runs, which shows up as doubled spaces around emphasis. docx-rs
/// offers no way to turn them off, so we remove them from the generated settings part.
fn strip_east_asian_layout_flags(settings: Vec<u8>) -> Vec<u8> {
    let settings = String::from_utf8_lossy(&settings).into_owned();
    [
        "<w:useFELayout />",
        "<w:balanceSingleByteDoubleByteWidth />",
    ]
    .into_iter()
    .fold(settings, |settings, flag| {
        expect_in_output(&settings, flag);
        settings.replace(flag, "")
    })
    .into_bytes()
}

/// docx-rs always writes its own empty `Normal` style ahead of the styles we add, so
/// `styles.xml` ends up with two definitions. Word uses the first one (and so ignores our font,
/// size, spacing and indent) while LibreOffice uses the last; we drop the empty one.
fn strip_default_normal_style(styles: Vec<u8>) -> Vec<u8> {
    const EMPTY_NORMAL: &str = r#"<w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal" /><w:rPr /><w:pPr><w:rPr /></w:pPr><w:qFormat /></w:style>"#;
    let styles = String::from_utf8_lossy(&styles);
    expect_in_output(&styles, EMPTY_NORMAL);
    styles.replacen(EMPTY_NORMAL, "", 1).into_bytes()
}

/// docx-rs writes neither a note's number at the start of the note nor the two notes that draw
/// the lines above footnotes, so we put them into the generated footnotes part
fn finish_footnotes(footnotes: Vec<u8>) -> Vec<u8> {
    let number = format!(r#"<w:t xml:space="preserve">{}</w:t>"#, FOOTNOTE_NUMBER);
    let separator = |kind: &str, id: i8| {
        format!(
            r#"<w:footnote w:type="{kind}" w:id="{id}"><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto" /></w:pPr><w:r><w:{kind} /></w:r></w:p></w:footnote>"#
        )
    };
    let footnotes = String::from_utf8_lossy(&footnotes).replace(&number, "<w:footnoteRef />");
    // a document with no footnotes has an empty part, which needs nothing
    match footnotes.find("<w:footnote ") {
        Some(first) => {
            let (before, notes) = footnotes.split_at(first);
            let separators = separator("separator", -1) + &separator("continuationSeparator", 0);
            format!("{before}{separators}{notes}").into_bytes()
        }
        None => footnotes.into_bytes(),
    }
}

/// Marks the content control around a table of contents as one, as Word marks its automatic
/// tables: that is what makes it offer to update them. docx-rs can only give a control a name
fn mark_contents(document: Vec<u8>) -> Vec<u8> {
    const GALLERY: &str = r#"<w:docPartObj><w:docPartGallery w:val="Table of Contents" /><w:docPartUnique /></w:docPartObj>"#;
    let name = format!(r#"<w:alias w:val="{CONTENTS_CONTROL}" />"#);
    String::from_utf8_lossy(&document)
        .replace(&name, GALLERY)
        .into_bytes()
}

/// docx-rs lists links' relationships in a random order, so we sort the relationships, to write
/// the same file for the same document
fn sort_relationships(rels: Vec<u8>) -> Vec<u8> {
    const START: &str = "<Relationship ";
    let rels = String::from_utf8_lossy(&rels);
    let (Some(first), Some(end)) = (rels.find(START), rels.rfind("</Relationships>")) else {
        return rels.into_owned().into_bytes();
    };
    let mut each: Vec<&str> = rels[first..end].split_inclusive("/>").collect();
    each.sort_unstable();
    format!("{}{}{}", &rels[..first], each.concat(), &rels[end..]).into_bytes()
}
