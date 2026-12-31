//! Puts the elements of the XML that docx-rs writes into the order that the OOXML schema
//! (ECMA-376) gives them. docx-rs writes a paragraph's run properties first, say, which the
//! schema has last; LibreOffice doesn't mind, but Word can refuse such a file.

/// The elements docx-rs writes out of order, and the order of the children they can have here
const ORDERS: &[(&str, &[&str])] = &[
    (
        "w:pPr",
        &[
            "w:pStyle",
            "w:keepNext",
            "w:keepLines",
            "w:pageBreakBefore",
            "w:framePr",
            "w:widowControl",
            "w:numPr",
            "w:suppressLineNumbers",
            "w:pBdr",
            "w:shd",
            "w:tabs",
            "w:suppressAutoHyphens",
            "w:spacing",
            "w:ind",
            "w:contextualSpacing",
            "w:jc",
            "w:textAlignment",
            "w:outlineLvl",
            "w:rPr",
            "w:sectPr",
        ],
    ),
    ("w:numPr", &["w:ilvl", "w:numId"]),
    (
        "w:rPr",
        &[
            "w:rStyle",
            "w:rFonts",
            "w:b",
            "w:bCs",
            "w:i",
            "w:iCs",
            "w:caps",
            "w:smallCaps",
            "w:strike",
            "w:vanish",
            "w:color",
            "w:spacing",
            "w:position",
            "w:sz",
            "w:szCs",
            "w:highlight",
            "w:u",
            "w:shd",
            "w:vertAlign",
            "w:lang",
        ],
    ),
    (
        "w:style",
        &[
            "w:name",
            "w:aliases",
            "w:basedOn",
            "w:next",
            "w:link",
            "w:uiPriority",
            "w:semiHidden",
            "w:unhideWhenUsed",
            "w:qFormat",
            "w:pPr",
            "w:rPr",
            "w:tblPr",
            "w:trPr",
            "w:tcPr",
        ],
    ),
    (
        "w:tblPr",
        &[
            "w:tblStyle",
            "w:tblpPr",
            "w:tblW",
            "w:jc",
            "w:tblCellSpacing",
            "w:tblInd",
            "w:tblBorders",
            "w:shd",
            "w:tblLayout",
            "w:tblCellMar",
            "w:tblLook",
        ],
    ),
    (
        "w:sectPr",
        &[
            "w:headerReference",
            "w:footerReference",
            "w:footnotePr",
            "w:type",
            "w:pgSz",
            "w:pgMar",
            "w:pgNumType",
            "w:cols",
            "w:titlePg",
            "w:docGrid",
        ],
    ),
];

/// An element being read: its name, its start tag, and what is inside it so far, each piece
/// with its element's name (text has none)
#[derive(Default)]
struct Element<'a> {
    name: &'a str,
    start_tag: &'a str,
    content: Vec<(&'a str, String)>,
}

impl<'a> Element<'a> {
    /// The element as XML again, its children in order. Children the schema order above
    /// doesn't name stay at the end, as they were.
    fn close(mut self, end_tag: &str) -> (&'a str, String) {
        if let Some((_, order)) = ORDERS.iter().find(|(name, _)| *name == self.name) {
            self.content.sort_by_key(|(child, _)| {
                order
                    .iter()
                    .position(|name| name == child)
                    .unwrap_or(order.len())
            });
        }
        let mut xml = self.start_tag.to_string();
        xml.extend(self.content.into_iter().map(|(_, piece)| piece));
        xml.push_str(end_tag);
        (self.name, xml)
    }
}

/// Where the tag starting `xml` ends, past its `>` (which an attribute's value can hold too)
fn tag_length(xml: &str) -> usize {
    let mut quote = None;
    for (i, c) in xml.char_indices() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return i + 1,
            None => {}
        }
    }
    xml.len()
}

/// Reorders the children of the elements in `ORDERS`, anywhere in a part
pub(super) fn order_elements(part: Vec<u8>) -> Vec<u8> {
    let xml = String::from_utf8_lossy(&part);
    let mut rest: &str = &xml;
    // the elements around the one being read, outermost first
    let mut around: Vec<Element> = vec![];
    let mut current = Element::default();
    while !rest.is_empty() {
        let text = rest.find('<').unwrap_or(rest.len());
        if text > 0 {
            current.content.push(("", rest[..text].to_string()));
            rest = &rest[text..];
            continue;
        }
        let (tag, after) = rest.split_at(tag_length(rest));
        rest = after;
        let name = tag[1..]
            .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .next()
            .unwrap_or_default();
        if tag.starts_with("</") {
            match around.pop() {
                Some(parent) => {
                    let closed = std::mem::replace(&mut current, parent).close(tag);
                    current.content.push(closed);
                }
                None => current.content.push(("", tag.to_string())),
            }
        } else if tag.starts_with("<?") || tag.starts_with("<!") || tag.ends_with("/>") {
            current.content.push((name, tag.to_string()));
        } else {
            let child = Element {
                name,
                start_tag: tag,
                content: vec![],
            };
            around.push(std::mem::replace(&mut current, child));
        }
    }
    // (anything left open, which well-formed XML doesn't have, is closed as it is)
    while let Some(parent) = around.pop() {
        let closed = std::mem::replace(&mut current, parent).close("");
        current.content.push(closed);
    }
    current.close("").1.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ordered(xml: &str) -> String {
        String::from_utf8(order_elements(xml.as_bytes().to_vec())).unwrap()
    }

    #[test]
    fn children_are_put_in_order() {
        assert_eq!(
            ordered(
                r#"<?xml version="1.0"?><w:p><w:pPr><w:rPr><w:sz/><w:rFonts/></w:rPr><w:ind a="/>"/><w:spacing/></w:pPr><w:r><w:t> a &lt; b </w:t></w:r></w:p>"#
            ),
            r#"<?xml version="1.0"?><w:p><w:pPr><w:spacing/><w:ind a="/>"/><w:rPr><w:rFonts/><w:sz/></w:rPr></w:pPr><w:r><w:t> a &lt; b </w:t></w:r></w:p>"#
        );
    }

    #[test]
    fn other_elements_are_left_alone() {
        let xml = "<a><c/><b>text</b></a>";
        assert_eq!(ordered(xml), xml);
    }
}
