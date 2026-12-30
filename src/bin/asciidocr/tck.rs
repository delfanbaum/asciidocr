//! The `json` backend as an adapter for the AsciiDoc language's
//! [compatibility toolkit](https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-tck) (TCK),
//! which runs us once for each of its tests, with a JSON request on standard input
//! (`scripts/tck-score.sh` has the toolkit do so)

use anyhow::{Result, bail};
use serde_json::Value;

use asciidocr::{graph::asg::Asg, parser::Parser};

/// A document to parse for the TCK
pub struct Request {
    kind: String,
    pub contents: String,
    attributes: Vec<(String, Option<String>)>,
}

impl Request {
    /// Reads a request, unless this is only a document
    pub fn read(input: &str) -> Option<Self> {
        if !input.trim_start().starts_with('{') {
            return None;
        }
        let request: Value = serde_json::from_str(input).ok()?;
        request.get("tck")?;
        let attributes = request["options"]["attributes"].as_object();
        Some(Request {
            kind: request["type"].as_str()?.to_string(),
            contents: request["contents"].as_str()?.to_string(),
            attributes: attributes
                .into_iter()
                .flatten()
                .map(|(name, value)| (name.clone(), attribute_value(value)))
                .collect(),
        })
    }

    /// Sets the attributes the request asks for
    pub fn set_attributes(&self, parser: &mut Parser) {
        for (name, value) in &self.attributes {
            parser.set_attribute(name, value.as_deref(), false);
        }
    }

    /// Whether we can do what the request asks for
    pub fn check(&self) -> Result<()> {
        // (conditionals and includes are parsed along with what they hold, so there is no text
        // between the preprocessor and the parser to answer with)
        if !["block", "inline"].contains(&self.kind.as_str()) {
            bail!("the TCK's {:?} tests aren't supported", self.kind);
        }
        Ok(())
    }

    /// The answer to the request: the graph, or for inline markup, only the inlines
    pub fn answer(&self, graph: &Asg) -> Result<Value> {
        let mut graph = serde_json::to_value(graph)?;
        if self.kind == "block" {
            return Ok(graph);
        }
        let inlines = graph.pointer_mut("/blocks/0/inlines").map(Value::take);
        Ok(inlines.unwrap_or_else(|| Value::Array(vec![])))
    }
}

/// An attribute's value, or `None` to unset it
fn attribute_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Bool(true) => Some(String::new()),
        _ => None,
    }
}
