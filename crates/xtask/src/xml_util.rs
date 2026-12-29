//! XML validation, lightweight DOM parsing, and formatted XML emission built on `quick-xml`.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer, XmlVersion};

/// Minimal XML element tree preserving tag names (including prefixes), attributes, and children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct XmlElement {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<XmlNode>,
}

/// Child node inside an [`XmlElement`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum XmlNode {
    Element(XmlElement),
    Text(String),
}

impl XmlElement {
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    pub(crate) fn with_attr(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.attrs.push((key.into(), value.into()));
        self
    }

    pub(crate) fn with_text(mut self, text: impl Into<String>) -> Self {
        self.children.push(XmlNode::Text(text.into()));
        self
    }

    pub(crate) fn push_child(&mut self, child: XmlElement) {
        self.children.push(XmlNode::Element(child));
    }

    pub(crate) fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn child_elements(&self) -> impl Iterator<Item = &Self> {
        self.children.iter().filter_map(|node| match node {
            XmlNode::Element(el) => Some(el),
            XmlNode::Text(_) => None,
        })
    }

    pub(crate) fn find_child(&self, name: &str) -> Option<&Self> {
        self.child_elements().find(|el| el.name == name)
    }

    pub(crate) fn text_content(&self) -> String {
        let mut out = String::new();
        for node in &self.children {
            if let XmlNode::Text(t) = node {
                out.push_str(t);
            }
        }
        out
    }
}

/// Strictly validate that `path` contains well-formed UTF-8 XML with balanced tags and a single root.
pub(crate) fn validate_xml_file(path: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read XML file {}: {err}", path.display()))?;
    parse_xml(&raw)
        .map(|_| ())
        .map_err(|err| format!("invalid XML in {}: {err}", path.display()))
}

/// Parse well-formed XML text into a root [`XmlElement`].
pub(crate) fn parse_xml(xml: &str) -> Result<XmlElement, String> {
    let input = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let mut reader = Reader::from_str(input);
    reader.config_mut().check_end_names = true;

    let mut stack: Vec<XmlElement> = Vec::new();
    let mut root: Option<XmlElement> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref start)) => {
                let el = build_element(start)?;
                stack.push(el);
            }
            Ok(Event::Empty(ref empty)) => {
                let el = build_element(empty)?;
                attach_completed(el, &mut stack, &mut root)?;
            }
            Ok(Event::End(_)) => {
                let el = stack
                    .pop()
                    .ok_or_else(|| "unexpected closing XML tag".to_string())?;
                attach_completed(el, &mut stack, &mut root)?;
            }
            Ok(Event::Text(ref text)) => {
                if let Some(current) = stack.last_mut() {
                    let content = text.xml10_content().into_owned();
                    append_text(current, &content);
                }
            }
            Ok(Event::CData(ref cdata)) => {
                if let Some(current) = stack.last_mut() {
                    let content = cdata.xml10_content().into_owned();
                    append_text(current, &content);
                }
            }
            Ok(Event::GeneralRef(ref entity)) => {
                if let Some(current) = stack.last_mut() {
                    let resolved = resolve_general_ref(entity)?;
                    append_text(current, &resolved);
                }
            }
            Ok(Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_)) => {}
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(format!(
                    "XML parse error at byte {}: {err}",
                    reader.error_position()
                ));
            }
        }
    }

    if !stack.is_empty() {
        return Err("unclosed XML element(s) at end of file".to_string());
    }
    root.ok_or_else(|| "XML document has no root element".to_string())
}

/// Serialize `root` as UTF-8 XML with 2-space indentation and an XML declaration.
pub(crate) fn write_xml(root: &XmlElement) -> Result<String, String> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
    writer
        .write_event(Event::Decl(BytesDecl::new("1.0", Some("utf-8"), None)))
        .map_err(|err| format!("failed to write XML declaration: {err}"))?;
    writer.get_mut().get_mut().push(b'\n');
    write_element(&mut writer, root)?;
    let mut bytes = writer.into_inner().into_inner();
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    String::from_utf8(bytes).map_err(|err| format!("XML output is not valid UTF-8: {err}"))
}

fn build_element(start: &BytesStart<'_>) -> Result<XmlElement, String> {
    let name = start.name().as_ref().to_string();
    let mut attrs = Vec::new();
    for attr_res in start.attributes() {
        let attr = attr_res.map_err(|err| format!("invalid XML attribute: {err}"))?;
        let key = attr.key.as_ref().to_string();
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| format!("invalid XML attribute value for {key}: {err}"))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(XmlElement {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn attach_completed(
    el: XmlElement,
    stack: &mut [XmlElement],
    root: &mut Option<XmlElement>,
) -> Result<(), String> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(XmlNode::Element(el));
        Ok(())
    } else if root.is_none() {
        *root = Some(el);
        Ok(())
    } else {
        Err(format!(
            "multiple XML root elements (unexpected <{}>)",
            el.name
        ))
    }
}

fn append_text(el: &mut XmlElement, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(XmlNode::Text(existing)) = el.children.last_mut() {
        existing.push_str(text);
    } else {
        el.children.push(XmlNode::Text(text.to_string()));
    }
}

fn resolve_general_ref(entity: &quick_xml::events::BytesRef<'_>) -> Result<String, String> {
    if let Some(ch) = entity
        .resolve_char_ref()
        .map_err(|err| format!("invalid XML character reference: {err}"))?
    {
        return Ok(ch.to_string());
    }
    let name = entity.as_ref();
    resolve_xml_entity(name)
        .map(ToString::to_string)
        .ok_or_else(|| format!("unknown XML entity reference '&{name};'"))
}

fn write_element(writer: &mut Writer<Cursor<Vec<u8>>>, el: &XmlElement) -> Result<(), String> {
    let mut start = BytesStart::new(el.name.as_str());
    for (k, v) in &el.attrs {
        start.push_attribute((k.as_str(), v.as_str()));
    }

    let meaningful: Vec<&XmlNode> = el
        .children
        .iter()
        .filter(|node| match node {
            XmlNode::Element(_) => true,
            XmlNode::Text(t) => !t.trim().is_empty(),
        })
        .collect();

    if meaningful.is_empty() {
        writer
            .write_event(Event::Empty(start))
            .map_err(|err| format!("failed to write empty XML element <{}>: {err}", el.name))?;
        return Ok(());
    }

    writer
        .write_event(Event::Start(start))
        .map_err(|err| format!("failed to write XML start tag <{}>: {err}", el.name))?;

    let has_child_elements = meaningful
        .iter()
        .any(|node| matches!(node, XmlNode::Element(_)));

    if has_child_elements {
        for node in meaningful {
            match node {
                XmlNode::Element(child) => write_element(writer, child)?,
                XmlNode::Text(text) => {
                    writer
                        .write_event(Event::Text(BytesText::new(text.trim())))
                        .map_err(|err| format!("failed to write XML text: {err}"))?;
                }
            }
        }
    } else {
        let combined = el.text_content();
        writer
            .write_event(Event::Text(BytesText::new(&combined)))
            .map_err(|err| format!("failed to write XML text: {err}"))?;
    }

    writer
        .write_event(Event::End(BytesEnd::new(el.name.as_str())))
        .map_err(|err| format!("failed to write XML end tag </{}>: {err}", el.name))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_xml_with_entities_and_namespaces() -> Result<(), String> {
        let src = r#"<?xml version="1.0" encoding="utf-8"?>
<root xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <item sparkle:version="0.6.4">A &amp; B &lt; 10 &#x2713;</item>
  <empty attr="x &amp; y"/>
</root>"#;
        let parsed = parse_xml(src)?;
        let item = parsed
            .find_child("item")
            .ok_or_else(|| "missing item".to_string())?;
        assert_eq!(item.attr("sparkle:version"), Some("0.6.4"));
        assert_eq!(item.text_content(), "A & B < 10 ✓");

        let empty = parsed
            .find_child("empty")
            .ok_or_else(|| "missing empty".to_string())?;
        assert_eq!(empty.attr("attr"), Some("x & y"));

        let emitted = write_xml(&parsed)?;
        let reparsed = parse_xml(&emitted)?;
        assert_eq!(
            reparsed
                .find_child("item")
                .map(XmlElement::text_content)
                .as_deref(),
            Some("A & B < 10 ✓")
        );
        Ok(())
    }

    #[test]
    fn rejects_mismatched_tags() {
        let bad = "<root><a></b></root>";
        assert!(parse_xml(bad).is_err());
    }
}
