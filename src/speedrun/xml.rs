//! An XML file as a tree that writes back exactly what was read, except where it was changed: every
//! tag, text and comment keeps its own bytes, so what Panthalassa doesn't know survives a rewrite.

use quick_xml::Reader;
use quick_xml::escape::{escape, unescape};
use quick_xml::events::{BytesStart, Event};

/// The deepest nesting read. LiveSplit's own is six; autosplitter settings add a few.
const MAX_DEPTH: usize = 100;

#[derive(Debug, Clone)]
pub struct Document {
    /// Everything before and after the root: byte order mark, declaration, comments.
    before: String,
    pub root: Element,
    after: String,
    /// The line break new tags are put on their own lines with, empty when the file has none.
    pub newline: &'static str,
}

#[derive(Debug, Clone)]
pub struct Element {
    /// The start tag as in the file, brackets and all.
    open: String,
    children: Vec<Node>,
    /// The end tag, empty for a `<Tag />`.
    close: String,
}

#[derive(Debug, Clone)]
enum Node {
    Element(Element),
    /// Text, an entity, CDATA, a comment or a processing instruction.
    Raw(String),
}

impl Node {
    fn is_space(&self) -> bool {
        matches!(self, Node::Raw(raw) if raw.trim().is_empty())
    }
}

impl Document {
    pub fn parse(source: &str) -> Result<Document, String> {
        let start = source.len() - source.trim_start_matches('\u{feff}').len();
        let xml = &source[start..];
        let mut reader = Reader::from_str(xml);
        let mut before = source[..start].to_owned();
        let mut after = String::new();
        let mut root = None;
        let mut open: Vec<Element> = Vec::new();
        loop {
            let from = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(|e| e.to_string())?;
            let raw = xml
                .get(from..reader.buffer_position() as usize)
                .ok_or("broken tag")?;
            let node = match event {
                Event::Eof => break,
                Event::Start(_) => {
                    if open.len() == MAX_DEPTH {
                        return Err(format!("more than {MAX_DEPTH} tags inside each other"));
                    }
                    open.push(Element {
                        open: raw.to_owned(),
                        children: Vec::new(),
                        close: String::new(),
                    });
                    continue;
                }
                Event::End(_) => {
                    let mut element = open.pop().ok_or("an end tag without a start tag")?;
                    element.close = raw.to_owned();
                    Node::Element(element)
                }
                Event::Empty(_) => Node::Element(Element {
                    open: raw.to_owned(),
                    children: Vec::new(),
                    close: String::new(),
                }),
                _ => Node::Raw(raw.to_owned()),
            };
            match (open.last_mut(), node) {
                (Some(parent), node) => parent.children.push(node),
                (None, Node::Element(element)) if root.is_none() => root = Some(element),
                (None, Node::Element(_)) => return Err("more than one root tag".into()),
                (None, Node::Raw(raw)) if raw.starts_with('<') || raw.trim().is_empty() => {
                    if root.is_none() { &mut before } else { &mut after }.push_str(&raw);
                }
                (None, Node::Raw(_)) => return Err("text outside the root tag".into()),
            }
        }
        if !open.is_empty() {
            return Err("the file ends in the middle".into());
        }
        let root = root.ok_or("no tags")?;
        let newline = match root.children.first() {
            Some(Node::Raw(raw)) if raw.contains("\r\n") => "\r\n",
            Some(Node::Raw(raw)) if raw.contains('\n') => "\n",
            _ => "",
        };
        Ok(Document {
            before,
            root,
            after,
            newline,
        })
    }

    pub fn write(&self) -> String {
        let mut out = self.before.clone();
        self.root.write(&mut out);
        out.push_str(&self.after);
        out
    }
}

impl Element {
    /// A new, empty `<name key="value" />`.
    pub fn new(name: &str, attributes: &[(&str, &str)]) -> Element {
        let mut open = format!("<{name}");
        for (key, value) in attributes {
            open.push_str(&format!(" {key}=\"{}\"", escape(*value)));
        }
        open.push_str(" />");
        Element {
            open,
            children: Vec::new(),
            close: String::new(),
        }
    }

    /// The start tag without its brackets.
    fn tag(&self) -> &str {
        let tag = self.open.trim_start_matches('<').trim_end_matches('>');
        if self.close.is_empty() {
            tag.trim_end_matches('/')
        } else {
            tag
        }
    }

    pub fn name(&self) -> &str {
        self.tag().split_ascii_whitespace().next().unwrap_or_default()
    }

    pub fn attribute(&self, key: &str) -> Option<String> {
        let start = BytesStart::from_content(self.tag(), self.name().len());
        let attribute = start.attributes().flatten().find(|a| a.key.as_ref() == key)?;
        Some(unescape(&attribute.value).ok()?.into_owned())
    }

    /// Changes attributes this element has, keeping its others.
    pub fn set_attribute(&mut self, key: &str, value: &str) {
        let start = BytesStart::from_content(self.tag(), self.name().len());
        let mut open = format!("<{}", self.name());
        for attribute in start.attributes().flatten() {
            let name = attribute.key.as_ref();
            let value = if name == key {
                escape(value)
            } else {
                attribute.value
            };
            // A value in single quotes may hold a double one.
            open.push_str(&format!(" {name}=\"{}\"", value.replace('"', "&quot;")));
        }
        open.push_str(if self.close.is_empty() { " />" } else { ">" });
        self.open = open;
    }

    /// The text directly in this element, unescaped.
    pub fn text(&self) -> Result<String, String> {
        let mut text = String::new();
        for node in &self.children {
            let Node::Raw(raw) = node else { continue };
            if let Some(cdata) = raw.strip_prefix("<![CDATA[") {
                text.push_str(cdata.strip_suffix("]]>").unwrap_or(cdata));
            } else if !raw.starts_with('<') {
                text.push_str(&unescape(raw).map_err(|e| e.to_string())?);
            }
        }
        Ok(text)
    }

    pub fn set_text(&mut self, text: &str) {
        self.unfold();
        self.children = vec![Node::Raw(escape(text).into_owned())];
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Raw(_) => None,
        })
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.children.iter_mut().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Raw(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name() == name)
    }

    /// The child called `name`, added at the end when there is none. `depth` is the child's.
    pub fn child_or_new(&mut self, name: &str, depth: usize, newline: &str) -> &mut Element {
        let found = self.elements().position(|e| e.name() == name);
        let at = found.unwrap_or_else(|| self.elements().count());
        if found.is_none() {
            self.insert(at, Element::new(name, &[]), depth, newline);
        }
        self.elements_mut().nth(at).expect("found or added above")
    }

    /// Puts `child` before the `at`th element, or last, on a line of its own indented for `depth`
    /// (its number of ancestors) when `newline` isn't empty.
    pub fn insert(&mut self, at: usize, child: Element, depth: usize, newline: &str) {
        self.unfold();
        let space = |depth: usize| Node::Raw(format!("{newline}{}", "  ".repeat(depth)));
        let mut places = self.children.iter().enumerate();
        let place = places
            .by_ref()
            .filter(|(_, n)| matches!(n, Node::Element(_)))
            .nth(at);
        let place = place.map(|(place, _)| place);
        let new = Node::Element(child);
        match place {
            _ if newline.is_empty() => {
                let end = self.children.len();
                self.children.insert(place.unwrap_or(end), new);
            }
            Some(place) => drop(self.children.splice(place..place, [new, space(depth)])),
            None => {
                self.children.pop_if(|last| last.is_space());
                self.children.extend([space(depth), new, space(depth - 1)]);
            }
        }
    }

    /// Removes the child elements `remove` picks, each with the space before it.
    pub fn remove(&mut self, mut remove: impl FnMut(&Element) -> bool) {
        let mut kept: Vec<Node> = Vec::with_capacity(self.children.len());
        for node in self.children.drain(..) {
            match &node {
                Node::Element(element) if remove(element) => drop(kept.pop_if(|last| last.is_space())),
                _ => kept.push(node),
            }
        }
        self.children = kept;
    }

    /// Swaps the `at`th child element with the next.
    pub fn swap_with_next(&mut self, at: usize) {
        let places = self.children.iter().enumerate();
        let mut places = places
            .filter(|(_, n)| matches!(n, Node::Element(_)))
            .map(|(place, _)| place);
        if let (Some(a), Some(b)) = (places.nth(at), places.next()) {
            self.children.swap(a, b);
        }
    }

    /// Turns a `<Tag />` into `<Tag></Tag>`, to put something in.
    fn unfold(&mut self) {
        if self.close.is_empty() {
            let close = format!("</{}>", self.name());
            self.open = format!("<{}>", self.tag().trim_end());
            self.close = close;
        }
    }

    fn write(&self, out: &mut String) {
        out.push_str(&self.open);
        for node in &self.children {
            match node {
                Node::Element(element) => element.write(out),
                Node::Raw(raw) => out.push_str(raw),
            }
        }
        out.push_str(&self.close);
    }
}
