//! The attributes, roles and options of elements

use std::fmt::Display;
use std::{collections::HashMap, fmt::Debug};

use log::{info, warn};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;

use crate::errors::ParserError;
use crate::graph::location::Location;
use crate::scanner::{Token, TokenType, link_text};

// just make this quoted, and then pull everything else out
/// A column in a table's `cols`: a repeat count, alignment, width and style, all optional
static RE_COLUMN_SPEC: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:(\d+)\*)?[<^>]?(?:\.[<^>])?(?:\d+(?:\.\d+)?%?|~)?[adehlms]?$").unwrap()
});
/// More columns than this are taken for a mistake
const MAX_COLUMNS: usize = 1000;
/// A named attribute: a name (which a positional attribute that has a `=` in it lacks), `=` and
/// the value
static RE_NAMED: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?s)^\s*(\w[\w.-]*)\s*=\s*(.*)$").unwrap());

#[derive(PartialEq, Clone, Debug)]
pub(crate) enum AttributeType {
    Quote,
    Verse,
    Source,
}

impl Display for AttributeType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AttributeType::Quote => write!(f, "Quote"),
            AttributeType::Verse => write!(f, "Verse"),
            AttributeType::Source => write!(f, "Source"),
        }
    }
}

impl AttributeType {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "quote" => Some(AttributeType::Quote),
            "verse" => Some(AttributeType::Verse),
            "source" => Some(AttributeType::Source),
            _ => None,
        }
    }
}

/// What an attribute list (`[...]`) or anchor (`[[id]]`) says about the element it is on
#[derive(Serialize, PartialEq, Default, Clone, Debug)]
#[non_exhaustive]
pub struct ElementMetadata {
    /// Named attributes (the ID among them, as `id`) and positional ones (`positional_1`, etc.)
    pub attributes: HashMap<String, String>,
    /// Options, such as a table's `header`
    pub options: Vec<String>,
    /// Roles (`role=`), which become CSS classes in HTML
    pub roles: Vec<String>,
    /// this is a flag to let us know if it should be applied
    #[serde(skip)]
    pub(crate) inline_metadata: bool,
    #[serde(skip)]
    pub(crate) declared_type: Option<AttributeType>,
    /// the ID, or the roles, are from an admonition's label line, so a later line's replace them
    #[serde(skip)]
    pub(crate) id_replaceable: bool,
    #[serde(skip)]
    pub(crate) roles_replaceable: bool,
    /// Where the attributes were written
    pub location: Vec<Location>,
    #[serde(skip)]
    pub(crate) line: usize,
}

impl ElementMetadata {
    /// used to check if there's any "there there," as sometimes we just need it for the
    /// declared_type
    pub fn is_empty(&self) -> bool {
        self.attributes.is_empty() && self.options.is_empty() && self.roles.is_empty()
    }

    pub(crate) fn new_with_role(role_name: String, line: usize) -> Self {
        ElementMetadata {
            attributes: HashMap::new(),
            options: vec![],
            roles: vec![role_name],
            inline_metadata: false,
            declared_type: None,
            id_replaceable: false,
            roles_replaceable: false,
            location: vec![],
            line,
        }
    }

    /// [positional, named="value inside named", positional]
    pub(crate) fn new_inline_meta_from_token(token: Token) -> Self {
        // Regex for parsing named attributes
        let mut new_block_metadata = ElementMetadata {
            attributes: HashMap::new(),
            options: vec![],
            roles: vec![],
            inline_metadata: true,
            declared_type: None,
            id_replaceable: false,
            roles_replaceable: false,
            location: token.locations().clone(),
            line: token.line,
        };

        // roles, and an ID (`.role#id`)
        for part in token.lexeme[1..token.lexeme.len() - 1].split('.') {
            let mut names = part.split('#');
            new_block_metadata.roles.extend(
                names
                    .next()
                    .filter(|role| !role.is_empty())
                    .map(str::to_string),
            );
            if let Some(id) = names.rfind(|id| !id.is_empty()) {
                new_block_metadata
                    .attributes
                    .insert("id".to_string(), id.to_string());
            }
        }

        new_block_metadata
    }
    pub(crate) fn new_block_meta_from_token(token: Token) -> Self {
        // Regex for parsing named attributes
        let mut new_block_metadata = ElementMetadata {
            attributes: HashMap::new(),
            options: vec![],
            roles: vec![],
            inline_metadata: false,
            declared_type: None,
            id_replaceable: false,
            roles_replaceable: false,
            location: token.locations().clone(),
            line: token.line,
        };
        new_block_metadata.add_metadata_from_token(token);
        new_block_metadata
    }

    /// The style the attributes give a block (`source`, `abstract`, ...)
    pub(crate) fn style(&self) -> Option<&str> {
        match self.declared_type {
            Some(AttributeType::Quote) => Some("quote"),
            Some(AttributeType::Verse) => Some("verse"),
            Some(AttributeType::Source) => Some("source"),
            None => self.attributes.get("positional_1").map(String::as_str),
        }
    }

    /// Whether the attributes have this option (`%name`, or in `options=`)
    pub(crate) fn has_option(&self, name: &str) -> bool {
        let named = ["options", "opts"]
            .into_iter()
            .filter_map(|key| self.attributes.get(key))
            .flat_map(|value| value.split([',', ' ']));
        self.options
            .iter()
            .map(String::as_str)
            .chain(named)
            .any(|option| option.trim() == name)
    }

    /// The language of a source block that doesn't say (`:source-language:`). A block with
    /// another style (`[listing]`) isn't source
    pub(crate) fn set_default_language(&mut self, language: &str) {
        if matches!(self.style(), None | Some("source"))
            && !self.attributes.contains_key("language")
        {
            self.attributes
                .insert("language".to_string(), language.to_string());
        }
    }

    /// What a listing block's attributes mean: a language alone (`[,sh]`) makes it a source
    /// block, as `[source,sh]` does, and a source block without one keeps its style, which is
    /// all that says it is code
    pub(crate) fn apply_listing_style(&mut self) {
        if self.declared_type.is_none()
            && !self.attributes.contains_key("positional_1")
            && let Some(language) = self.attributes.remove("positional_2")
        {
            self.attributes
                .insert("language".to_string(), language.trim().to_string());
        } else if self.declared_type == Some(AttributeType::Source)
            && !self.attributes.contains_key("language")
        {
            self.attributes
                .insert("style".to_string(), "source".to_string());
        }
    }

    /// What a quote block's attributes mean: its delimiter says it's a quote, so whatever its
    /// style (`[epigraph, Dante, Inferno]`), the second is who it's by and the third is where
    /// it's from
    pub(crate) fn apply_quote_credits(&mut self) {
        for (position, name) in [
            ("positional_2", "attribution"),
            ("positional_3", "citation"),
        ] {
            if let Some(credit) = self.attributes.remove(position) {
                self.attributes
                    .entry(name.to_string())
                    .or_insert_with(|| credit.trim().to_string());
            }
        }
    }

    pub(crate) fn add_metadata_from_token(&mut self, token: Token) {
        if matches!(token.token_type(), TokenType::BlockAnchor) {
            self.add_anchor(&token.lexeme[2..token.lexeme.len() - 2]); // skip the "[[" and "]]"
        } else {
            let attribute_list = token.lexeme[1..token.lexeme.len() - 1].to_string();
            let earlier_roles = self.roles.len();
            let mut attributes = extract_attributes(&attribute_list);
            if let Some(first) = attributes.first_mut() {
                *first = self.expand_shorthand(first);
            }
            self.process_attributes(attributes);
            // roles replace an admonition label's
            if self.roles_replaceable && self.roles.len() > earlier_roles {
                self.roles.drain(..earlier_roles);
                self.roles_replaceable = false;
            }
        }
    }

    /// A block's first attribute, if it isn't named or quoted and has no spaces, can be a
    /// shorthand (`style#id.role%option`). Takes its ID, roles and options, and returns the
    /// style, which may be empty
    fn expand_shorthand(&mut self, attribute: &str) -> String {
        const MARKS: [char; 3] = ['#', '.', '%'];
        let Some(start) = attribute.find(MARKS) else {
            return attribute.to_string();
        };
        if attribute.contains(' ')
            || attribute.starts_with(['"', '\''])
            || RE_NAMED.is_match(attribute)
        {
            return attribute.to_string();
        }
        let mut rest = &attribute[start..];
        while let Some(mark) = rest.chars().next() {
            // (the marks are one byte each)
            let end = rest[1..].find(MARKS).map_or(rest.len(), |at| at + 1);
            let value = rest[1..end].to_string();
            if !value.is_empty() {
                match mark {
                    '#' => {
                        self.attributes.insert("id".to_string(), value);
                    }
                    '.' => self.roles.push(value),
                    _ => self.options.push(value),
                }
            }
            rest = &rest[end..];
        }
        attribute[..start].to_string()
    }

    /// The inside of an anchor: an ID, with reference text after a comma if it has any. An
    /// element that has an ID keeps it (unless an admonition's label gave it), and an anchor's
    /// text goes with its ID
    fn add_anchor(&mut self, anchor: &str) {
        let (id, reftext) = match anchor.split_once(',') {
            Some((id, reftext)) => (id, Some(reftext.trim())),
            None => (anchor, None),
        };
        if self.attributes.contains_key("id") && !self.id_replaceable {
            return;
        }
        self.id_replaceable = false;
        self.attributes.insert("id".to_string(), id.to_string());
        if let Some(reftext) = reftext {
            self.attributes
                .insert("reftext".to_string(), reftext.to_string());
        }
    }

    /// The attributes an admonition's label line gives it (`[NOTE#x,role=y]`): the label's
    /// shorthand and the named ones after it, if any
    pub(crate) fn new_admonition_meta_from_token(token: &Token) -> Option<Self> {
        let list = token.lexeme.strip_prefix('[')?.strip_suffix(']')?;
        let (label, list) = list.split_once(',').unwrap_or((list, ""));
        let mut metadata = ElementMetadata {
            location: token.locations(),
            line: token.line,
            ..Default::default()
        };
        metadata.expand_shorthand(label.trim());
        metadata.process_attributes(extract_attributes(list));
        // (positional attributes mean nothing here)
        metadata
            .attributes
            .retain(|name, _| !name.starts_with("positional_"));
        Some(metadata).filter(|metadata| !metadata.is_empty())
    }

    /// Adds what an admonition's label line says. It wins over the lines above it, and the
    /// lines below it win over it
    pub(crate) fn add_label_metadata(&mut self, label: ElementMetadata) {
        self.id_replaceable |= label.attributes.contains_key("id");
        self.attributes.extend(label.attributes);
        if !label.roles.is_empty() {
            self.roles = label.roles;
            self.roles_replaceable = true;
        }
        self.options.extend(label.options);
    }

    pub(crate) fn add_metadata_from_other(&mut self, incoming: &ElementMetadata) {
        // combine attributes, deferring to incoming in the case of duplicate keys
        for (key, value) in incoming.attributes.iter() {
            if let Some(extant_key) = self.attributes.get_mut(key) {
                *extant_key = value.to_string()
            } else {
                self.attributes.insert(key.to_string(), value.to_string());
            }
        }
        // combine options and roles
        self.options.extend(incoming.options.clone());
        self.roles.extend(incoming.roles.clone());
    }

    /// Adds the attributes of a link. One that means nothing on a link was more likely meant as
    /// its text, so that is reported
    fn add_link_attributes(&mut self, attributes: &[String]) {
        for attribute in attributes {
            let named = key_values_from_named_attribute(attribute, self.line);
            match named {
                Ok((name, values)) => match name.as_str() {
                    "role" => self.roles.extend(
                        values
                            .into_iter()
                            .filter(|role| !role.is_empty())
                            .map(str::to_string),
                    ),
                    "opts" | "options" => self.options.extend(
                        values
                            .iter()
                            .flat_map(|value| value.split(','))
                            .filter(|option| !option.is_empty())
                            .map(str::to_string),
                    ),
                    "id" | "title" | "window" => {
                        self.attributes
                            .insert(name, values.join(" ").replace("\\\"", "\""));
                    }
                    _ => self.warn_not_a_link_attribute(attribute),
                },
                Err(_) if attribute.is_empty() => {}
                Err(_) => self.warn_not_a_link_attribute(attribute),
            }
        }
    }

    fn warn_not_a_link_attribute(&self, attribute: &str) {
        warn!(
            "Line {}: Ignoring \"{attribute}\" in a link's attributes (if it is part of the text, put the text in quotes)",
            self.line
        );
    }

    /// What a `^` at the end of a link's text means, unless the link names a window itself
    fn open_in_new_window(&mut self) {
        self.attributes
            .entry("window".to_string())
            .or_insert_with(|| "_blank".to_string());
    }

    pub(crate) fn process_attributes(&mut self, mut attributes: Vec<String>) {
        for (idx, attribute) in attributes.iter_mut().enumerate() {
            match key_values_from_named_attribute(attribute, self.line) {
                Ok((key, values)) => {
                    if key == *"role" {
                        for role in values {
                            self.roles.push(role.to_string());
                        }
                    } else {
                        self.attributes.insert(key, values.join(" "));
                    }
                }
                Err(_) => {
                    // (`get`, since the second byte may be in the middle of a character)
                    if idx == 0 && matches!(attribute.get(..2), Some("so" | "qu" | "ve")) {
                        self.declared_type = AttributeType::from_str(attribute);
                    } else if !attribute.is_empty() {
                        self.process_attribute(idx, attribute);
                    }
                }
            }
        }
    }

    fn process_attribute(&mut self, idx: usize, attribute: &mut String) {
        // a quoted value loses its quotes (a lone `"` isn't a quoted value)
        if let Some(unquoted) = unquoted(attribute) {
            *attribute = unquoted.to_string()
        }
        match self.declared_type {
            Some(AttributeType::Source) => {
                if idx == 1 {
                    self.attributes
                        .insert(String::from("language"), attribute.trim().into());
                }
            }
            Some(AttributeType::Quote) | Some(AttributeType::Verse) => {
                if idx == 1 {
                    self.attributes
                        .insert(String::from("attribution"), String::from(attribute.trim()));
                } else if idx == 2 {
                    self.attributes
                        .insert(String::from("citation"), String::from(attribute.trim()));
                } else {
                    if let Some(t) = &self.declared_type {
                        let info = format!(
                            "Additional information found in {} attribute: {}\n      This will be ignored in the output",
                            t,
                            attribute.trim()
                        );
                        info!("{}", info);
                    }
                    self.attributes.insert(
                        format!("additional_quote_info_{}", idx),
                        attribute.trim().to_string(),
                    );
                }
            }
            _ => {
                self.attributes
                    .insert(format!("positional_{}", idx + 1), attribute.to_string());
            }
        }
    }

    /// Replaces a table's `cols` with the number of columns it describes: a number, or a list
    /// of column specifiers (`1,2`, `2*a;>1`). One that can't be read gives the first row's
    /// cells as the columns, with a warning (`line` is the table's)
    pub(crate) fn simplify_cols(&mut self, first_row: usize, line: usize) {
        let Some(value) = self.attributes.get("cols") else {
            return;
        };
        let value = value.trim();
        let count = count_columns(value)
            .filter(|count| (1..=MAX_COLUMNS).contains(count))
            .unwrap_or_else(|| {
                if !value.is_empty() {
                    warn!("Line {line}: Invalid cols \"{value}\"; using the first row's cells");
                }
                first_row.max(1)
            });
        self.attributes
            .insert("cols".to_string(), count.to_string());
    }
}

/// The number of columns a `cols` value describes, if it can be read
fn count_columns(cols: &str) -> Option<usize> {
    if cols.is_empty() {
        return None;
    }
    // a lone number is the number of columns
    if let Ok(count) = cols.parse() {
        return Some(count);
    }
    let separator = if cols.contains(',') { ',' } else { ';' };
    cols.split(separator).try_fold(0usize, |total, spec| {
        let captures = RE_COLUMN_SPEC.captures(spec.trim())?;
        // `3*` repeats a specifier
        let repeats = match captures.get(1) {
            Some(repeats) => repeats.as_str().parse().ok()?,
            None => 1,
        };
        total.checked_add(repeats)
    })
}

/// What is between the quotes around an attribute or its value, if there are any (single or double)
fn unquoted(value: &str) -> Option<&str> {
    ['"', '\''].into_iter().find_map(|quote| {
        value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
    })
}

/// Splits an attribute list (`role="a b",width=50`) into its entries, in order and without the
/// space around them. A comma in a quoted entry, or in a quoted value, doesn't end it
pub(crate) fn extract_attributes(attribute_list: &str) -> Vec<String> {
    let mut attributes = vec![];
    let mut start = 0;
    // the quote that a comma has to be outside of
    let mut quote: Option<char> = None;
    // whether a quote here would open a quoted entry or value, rather than be part of one
    let mut can_open = true;
    for (at, character) in attribute_list.char_indices() {
        if let Some(open) = quote {
            if character == open && !attribute_list[..at].ends_with('\\') {
                quote = None;
            }
            continue;
        }
        match character {
            ',' => {
                attributes.push(attribute_list[start..at].trim().to_string());
                start = at + 1;
                can_open = true;
            }
            '=' => can_open = true,
            // (a quote without its pair is text)
            '"' | '\'' if can_open && attribute_list[at + 1..].contains(character) => {
                quote = Some(character);
                can_open = false;
            }
            _ => can_open &= character.is_whitespace(),
        }
    }
    attributes.push(attribute_list[start..].trim().to_string());
    attributes
}

/// Splits a named attribute (`role="a b"`) into its name and its space-separated values
pub(crate) fn key_values_from_named_attribute(
    attribute: &str,
    line: usize,
) -> Result<(String, Vec<&str>), ParserError> {
    match RE_NAMED.captures(attribute) {
        Some(captures) => {
            let (_, [named, mut values_str]) = captures.extract();
            // a quoted value loses its quotes (a quote without its pair is part of the value)
            if let Some(unquoted) = unquoted(values_str) {
                values_str = unquoted
            }
            Ok((
                named.to_string(),
                values_str.split(' ').collect::<Vec<&str>>(),
            ))
        }
        None => Err(ParserError::AttributeError(
            line,
            format!("{} does not contain a named attribute", attribute),
        )),
    }
}

/// Takes the subject and the message, which have no names, out of the attributes of a `mailto:`
/// macro (`mailto:me@example.com[Me,A subject,"A message, too"]`), for the end of its URL
fn take_mail_query(attributes: &mut Vec<String>) -> Option<String> {
    let mut parts = ["subject", "body"].into_iter();
    let mut query: Vec<String> = vec![];
    attributes.retain(|attribute| {
        if RE_NAMED.is_match(attribute) {
            return true;
        }
        let Some(part) = parts.next() else {
            return true;
        };
        let value = attribute
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(attribute);
        if !value.is_empty() {
            query.push(format!(
                "{part}={}",
                percent_encode(&value.replace("\\\"", "\""))
            ));
        }
        false
    });
    (!query.is_empty()).then(|| query.join("&"))
}

/// Text as part of a URL. (A space is `%20`: mail programs show a `+` as one.)
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// What a link has between its brackets
pub(crate) struct LinkText {
    /// the link's own text, as written, which may be empty
    pub(crate) text: String,
    /// how far into the token the text starts
    pub(crate) start: usize,
    /// the subject and message of a `mailto:` macro, as the end of its URL
    pub(crate) query: Option<String>,
    pub(crate) metadata: Option<ElementMetadata>,
}

impl LinkText {
    /// From a token for a link that has attributes (see [`link_text`]). `fill_in` puts in the
    /// values of the document attributes they refer to
    pub(crate) fn from_token(token: &Token, fill_in: impl Fn(&str) -> String) -> Self {
        let (before, inside) = token.lexeme.split_once('[').unwrap_or((&token.lexeme, ""));
        let inside = inside.strip_suffix(']').unwrap_or(inside);
        let start = before.len() + 1;
        let mut metadata = ElementMetadata {
            inline_metadata: true,
            location: token.locations(),
            line: token.line,
            ..Default::default()
        };
        // the text by itself, but for the mark at its end
        if let Some(text) = link_text::without_window_mark(inside) {
            metadata.open_in_new_window();
            return LinkText {
                text: text.trim_end_matches('\n').to_string(),
                start,
                query: None,
                metadata: Some(metadata),
            };
        }
        let inside = inside.replace('\n', " ");
        let (mut text_start, mut text, mut rest) = link_text::split_text(&inside);
        if text_start == 0 && RE_NAMED.is_match(&text) {
            // there is no text, only attributes
            (text_start, text, rest) = (0, String::new(), &inside);
        }
        let mut attributes = extract_attributes(&fill_in(&rest.replace("\\]", "]")));
        let address = before.strip_prefix("mailto:");
        let query = address.and_then(|_| take_mail_query(&mut attributes));
        metadata.add_link_attributes(&attributes);
        if let Some(marked) = link_text::without_window_mark(&text) {
            text = marked.to_string();
            metadata.open_in_new_window();
        }
        if text.is_empty()
            && let Some(address) = address
        {
            text = address.split('?').next().unwrap_or_default().to_string();
        }
        LinkText {
            text,
            start: start + text_start,
            query,
            metadata: Some(metadata).filter(|metadata| !metadata.is_empty()),
        }
    }
}

/// Given a `foo:target.foo[attributes]` token, return the target and metadata. Only image,
/// include and table of contents macro tokens have these; any other token is an error
pub(crate) fn target_and_attrs_from_token(
    token: &Token,
) -> Result<(String, Option<ElementMetadata>), ParserError> {
    let prefix = match token.token_type() {
        TokenType::BlockImageMacro => "image::",
        TokenType::TocMacro => "toc::",
        TokenType::InlineImageMacro => "image:",
        TokenType::Include => "include::",
        other => {
            return Err(ParserError::InternalError(
                token.line,
                format!("{other:?} token has no target"),
            ));
        }
    };
    let text = token.text();
    // (a table of contents macro can have spaces after it)
    let target_and_attrs = text.trim_end().get(prefix.len()..).unwrap_or_default();

    let target: String = target_and_attrs.chars().take_while(|c| c != &'[').collect();
    // get rid of the "[]" chars (there are none if the target runs to the end)
    let mut attributes = target_and_attrs
        .get(target.len() + 1..target_and_attrs.len().saturating_sub(1))
        .unwrap_or_default()
        .to_string();
    if token.token_type() == TokenType::InlineImageMacro {
        attributes = attributes.replace("\\]", "]");
    }
    let mut metadata: Option<ElementMetadata> = None;
    if !attributes.is_empty() {
        let mut token_metadata = ElementMetadata {
            attributes: HashMap::new(),
            options: vec![],
            roles: vec![],
            inline_metadata: true,
            declared_type: None,
            id_replaceable: false,
            roles_replaceable: false,
            location: vec![],
            line: token.line,
        };
        token_metadata.process_attributes(extract_attributes(&attributes));
        metadata = Some(token_metadata);
    }
    Ok((target, metadata))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[test]
    fn values_from_named_attribute_role() {
        assert_eq!(
            ("role".to_string(), vec!["foo", "bar"]),
            key_values_from_named_attribute("role=\"foo bar\"", 1).unwrap()
        )
    }

    #[test]
    fn target_from_a_token_without_one_is_an_error() {
        let token = Token::new_default(TokenType::Text, "text".to_string(), None, 1, 1, 4);
        assert!(target_and_attrs_from_token(&token).is_err());
    }

    /// Attribute lists are read as Asciidoctor reads them: in order, with quoted values whole
    #[rstest]
    #[case::quoted_value_after("appendix,reftext=\"R\"", "1=appendix reftext=R")]
    #[case::quoted_value_between("a,b=\"c, d\",e", "1=a 3=e b=c, d")]
    #[case::quoted_value_first("role=\"x y\",appendix", "2=appendix .x .y")]
    #[case::single_quotes("a,b='c, d'", "1=a b=c, d")]
    #[case::spaces("a , b = \"c\" , d", "1=a 3=d b=c")]
    #[case::unquoted_after_a_space("a, width=5", "1=a width=5")]
    #[case::quoted_positional("x,\"A, B\",Book", "1=x 2=A, B 3=Book")]
    #[case::equals_in_a_quoted_positional("\"x=y\",a", "1=x=y 2=a")]
    #[case::equals_after_words("a b=c", "1=a b=c")]
    #[case::pipe("a|b", "1=a|b")]
    #[case::quotes_inside("a,He said \"hi, all\"", "1=a 2=He said \"hi 3=all\"")]
    #[case::unpaired_quote("a,\"b,c", "1=a 2=\"b 3=c")]
    #[case::empty_positions("a, ,c", "1=a 3=c")]
    #[case::quoted_credits("quote,\"A, B\",\"C\"", "attribution=A, B citation=C")]
    #[case::quoted_language("source,\"ruby\"", "language=ruby")]
    fn attribute_lists(#[case] list: &str, #[case] expected: &str) {
        let mut metadata = ElementMetadata::default();
        metadata.process_attributes(extract_attributes(list));
        assert_eq!(describe(&metadata), expected);
    }

    /// The first positional attribute of a block's attribute list can be a shorthand for its
    /// style, ID, roles and options
    #[rstest]
    #[case::all("style#i.a.b%o%p", "1=style id=i .a .b %o %p")]
    #[case::any_order("%o.a#i", "id=i .a %o")]
    #[case::style_alone("style", "1=style")]
    #[case::role(".a", ".a")]
    #[case::with_more("source%linenums,ruby", "language=ruby %linenums")]
    #[case::quote("quote.big,Name", "attribution=Name .big")]
    #[case::empty_parts("x..a#", "1=x .a")]
    #[case::spaces("a b.c", "1=a b.c")]
    #[case::quoted("\"a.b\"", "1=a.b")]
    #[case::named("a.b=c.d", "a.b=c.d")]
    #[case::not_first("x,.a", "1=x 2=.a")]
    fn shorthand_attributes(#[case] list: &str, #[case] expected: &str) {
        let token = Token::new_default(
            TokenType::ElementAttributes,
            format!("[{list}]"),
            None,
            1,
            1,
            list.len() + 2,
        );
        let metadata = ElementMetadata::new_block_meta_from_token(token);
        assert_eq!(describe(&metadata), expected);
    }

    /// Positional attributes, then named ones, roles and options
    fn describe(metadata: &ElementMetadata) -> String {
        let mut found: Vec<String> = metadata
            .attributes
            .iter()
            .map(|(name, value)| format!("{}={value}", name.trim_start_matches("positional_")))
            .collect();
        found.sort();
        found.extend(metadata.roles.iter().map(|role| format!(".{role}")));
        found.extend(metadata.options.iter().map(|option| format!("%{option}")));
        found.join(" ")
    }

    #[test]
    fn values_from_named_attribute_any() {
        assert_eq!(
            ("foo".to_string(), vec!["bar"]),
            key_values_from_named_attribute("foo=\"bar\"", 1).unwrap()
        )
    }
}
