//! Bounds mobile PDF structure before parsing and again on resolved objects.

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::budget::checkpoint;

type Check<T = ()> = Result<T, String>;
pub(super) const MAX_PAGES: usize = 500;

#[derive(Clone, Copy)]
struct Limits {
    objects: usize,
    values: usize,
    pages: usize,
    depth: usize,
}

const MOBILE: Limits = Limits {
    objects: 30_000,
    values: 300_000,
    pages: MAX_PAGES,
    depth: 32,
};

const OBJECTS: &str = "This PDF has too many objects for mobile.";
const VALUES: &str = "This PDF has too many entries for mobile.";
const DEPTH: &str = "This PDF is too deeply nested for mobile.";
const PAGES: &str = "This PDF has too many pages for mobile.";
const TREE: &str = "The PDF page tree is inconsistent.";
const CYCLE: &str = "This PDF has circular references.";
const SYNTAX: &str = "A PDF structure is incomplete.";

/// A first pass over plain PDF syntax. Stream contents belong to the
/// decoder. Compressed objects and escaped names are checked after loading.
pub(super) fn preflight(bytes: &[u8]) -> Check {
    scan(bytes, MOBILE)
}

pub(super) fn validate(doc: &Document) -> Check {
    validate_with(doc, MOBILE)
}

#[derive(Default)]
struct Declaration<'a> {
    kind: &'a [u8],
    eager: bool,
    brotli: bool,
    count: usize,
    members: usize,
    length: Option<usize>,
}

// The parser reads structural streams before ordinary stream checks.
// Recognize escaped spellings without allocating a second token buffer.
fn named(mut token: &[u8], name: &[u8]) -> bool {
    if token == name {
        return true;
    }
    if !token.starts_with(b"/") || token.len() > 3 * name.len() {
        return false;
    }
    for &expected in name {
        match token {
            [b'#', a, b, tail @ ..] => {
                let digit = |c: &u8| (*c as char).to_digit(16);
                let (Some(high), Some(low)) = (digit(a), digit(b)) else {
                    return false;
                };
                if (high * 16 + low) as u8 != expected {
                    return false;
                }
                token = tail;
            }
            [c, tail @ ..] if *c == expected => token = tail,
            _ => return false,
        }
    }
    token.is_empty()
}

impl<'a> Declaration<'a> {
    fn pair(&mut self, key: &[u8], value: &'a [u8]) {
        let number = || std::str::from_utf8(value).ok()?.parse().ok();
        self.brotli |= named(value, b"/BrotliDecode");
        self.eager |= named(value, b"/ObjStm") || named(value, b"/XRef");
        match key {
            b"/Type" => self.kind = value,
            b"/Count" => self.count = number().unwrap_or(0),
            b"/N" => self.members = number().unwrap_or(0),
            b"/Length" => self.length = number(),
            _ => (),
        }
    }
}

#[derive(Default)]
struct Counts<'a> {
    objects: usize,
    pages: usize,
    tokens: usize,
    stack: Vec<Declaration<'a>>,
    last: &'a [u8],
    length: Option<usize>,
}

impl<'a> Counts<'a> {
    fn accept(&mut self, token: &'a [u8], limits: Limits) -> Check {
        match token {
            b"[" | b"<<" => {
                if self.stack.len() >= limits.depth {
                    return Err(DEPTH.into());
                }
                self.stack.push(Declaration::default());
            }
            b"]" | b">>" => {
                let item = self.stack.pop().ok_or(SYNTAX)?;
                self.declaration(&item, limits)?;
                if token == b"]"
                    && let Some(parent) = self.stack.last_mut()
                {
                    parent.brotli |= item.brotli;
                }
                self.length = item.length;
            }
            b"obj" => self.objects += 1,
            _ => {
                if let Some(top) = self.stack.last_mut() {
                    top.pair(self.last, token);
                }
            }
        }
        self.last = token;
        if self.objects > limits.objects {
            return Err(OBJECTS.into());
        }
        Ok(())
    }

    fn declaration(&mut self, item: &Declaration<'_>, limits: Limits) -> Check {
        if item.eager && item.brotli {
            return Err("Mobile cannot read Brotli-compressed PDF indexes or object lists.".into());
        }
        match item.kind {
            b"/Page" => self.pages += 1,
            b"/Pages" if item.count > limits.pages => return Err(PAGES.into()),
            b"/ObjStm" => {
                self.objects = self.objects.saturating_add(item.members);
            }
            _ => (),
        }
        if self.pages > limits.pages {
            return Err(PAGES.into());
        }
        Ok(())
    }
}

fn scan(bytes: &[u8], limits: Limits) -> Check {
    let mut input = Input { bytes, pos: 0 };
    let mut totals = Counts::default();
    while let Some(token) = input.token(limits.depth)? {
        totals.tokens += 1;
        // A single reference uses three tokens, plus a dictionary key.
        if totals.tokens > 4 * limits.values {
            return Err(VALUES.into());
        }
        if token == b"stream" && totals.last == b">>" {
            input.skip_stream(totals.length)?;
        }
        totals.accept(token, limits)?;
    }
    if !totals.stack.is_empty() {
        return Err(SYNTAX.into());
    }
    checkpoint()
}

struct Input<'a> {
    bytes: &'a [u8],
    pos: usize,
}

fn delimiter(c: u8) -> bool {
    c == 0 || c.is_ascii_whitespace() || b"()<>[]{}/%".contains(&c)
}

impl<'a> Input<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn advance(&mut self) -> Check {
        if self.pos.is_multiple_of(16 * 1024) {
            checkpoint()?;
        }
        self.pos += 1;
        Ok(())
    }

    fn token(&mut self, depth: usize) -> Check<Option<&'a [u8]>> {
        while let Some(c) = self.peek() {
            let begin = self.pos;
            self.advance()?;
            match c {
                0 | 9 | 10 | 12 | 13 | 32 => continue,
                b'%' => {
                    while !matches!(self.peek(), None | Some(b'\n' | b'\r')) {
                        self.advance()?;
                    }
                    continue;
                }
                b'(' => self.string(depth)?,
                b'<' | b'>' if self.peek() == Some(c) => self.advance()?,
                b'<' => self.hex()?,
                b']' | b'[' => (),
                _ => {
                    while self.peek().is_some_and(|byte| !delimiter(byte)) {
                        self.advance()?;
                    }
                }
            }
            return Ok(Some(&self.bytes[begin..self.pos]));
        }
        Ok(None)
    }

    fn string(&mut self, depth: usize) -> Check {
        let mut level = 1;
        while let Some(c) = self.peek() {
            self.advance()?;
            match c {
                b'\\' if self.peek().is_some() => self.advance()?,
                b'(' if level >= depth => return Err(DEPTH.into()),
                b'(' => level += 1,
                b')' if level == 1 => return Ok(()),
                b')' => level -= 1,
                _ => (),
            }
        }
        Err(SYNTAX.into())
    }

    fn hex(&mut self) -> Check {
        while let Some(c) = self.peek() {
            self.advance()?;
            if c == b'>' {
                return Ok(());
            }
        }
        Err(SYNTAX.into())
    }

    fn stream_end(&self, at: usize) -> Option<usize> {
        let marker = b"endstream";
        let rest = self.bytes.get(at..)?.strip_prefix(marker)?;
        if rest.first().is_none_or(|&c| delimiter(c)) {
            Some(at + marker.len())
        } else {
            None
        }
    }

    fn skip_stream(&mut self, length: Option<usize>) -> Check {
        checkpoint()?;
        self.eol();
        let start = self.pos;
        if let Some(end) = length.and_then(|n| start.checked_add(n))
            && end <= self.bytes.len()
        {
            self.pos = end;
            self.eol();
            if let Some(next) = self.stream_end(self.pos) {
                self.pos = next;
                return Ok(());
            }
        }
        // /Length may be an indirect reference, unavailable until parsing.
        self.pos = start;
        while let Some(c) = self.peek() {
            if c == b'e'
                && let Some(next) = self.stream_end(self.pos)
                && self.ends_object(next)?
            {
                self.pos = next;
                return Ok(());
            }
            self.advance()?;
        }
        Err(SYNTAX.into())
    }

    // A page may contain the word "endstream" as ordinary text. When
    // scanning for a missing length, require the next marker as well.
    fn ends_object(&self, mut pos: usize) -> Check<bool> {
        while let Some(&c) = self.bytes.get(pos) {
            if !c.is_ascii_whitespace() && c != 0 {
                break;
            }
            if pos.is_multiple_of(16 * 1024) {
                checkpoint()?;
            }
            pos += 1;
        }
        let rest = &self.bytes[pos..];
        Ok(rest.starts_with(b"endobj") || rest.starts_with(b"%"))
    }

    fn eol(&mut self) {
        if self.peek() == Some(b'\r') {
            self.pos += 1;
        }
        if self.peek() == Some(b'\n') {
            self.pos += 1;
        }
    }
}

fn validate_with(doc: &Document, limits: Limits) -> Check {
    checkpoint()?;
    let entries = doc.reference_table.entries.len();
    if doc.objects.len() > limits.objects || entries > limits.objects + 1 {
        return Err(OBJECTS.into());
    }
    let mut graph = Graph {
        doc,
        limits,
        heights: HashMap::new(),
        count: 0,
    };
    graph.dictionary(&doc.trailer, 0)?;
    for &id in doc.objects.keys() {
        graph.indirect(id, 0)?;
    }
    page_tree(doc, limits)
}

/// A dictionary may contain navigation links to its ancestors or peers.
/// Check those destinations independently. The page tree has its own walk.
fn link(key: &[u8]) -> bool {
    matches!(
        key,
        b"Parent"
            | b"P"
            | b"Pg"
            | b"Prev"
            | b"Next"
            | b"Dest"
            | b"D"
            | b"First"
            | b"Last"
            | b"Popup"
            | b"IRT"
            | b"Kids"
            | b"Pages"
    )
}

struct Graph<'a> {
    doc: &'a Document,
    limits: Limits,
    // None marks an object on the active path. Cache completed heights so
    // a shared resource is visited once without missing a longer path.
    heights: HashMap<ObjectId, Option<usize>>,
    count: usize,
}

impl Graph<'_> {
    fn indirect(&mut self, id: ObjectId, depth: usize) -> Check<usize> {
        if let Some(entry) = self.heights.get(&id) {
            let height = entry.ok_or(CYCLE)?;
            if depth + height > self.limits.depth {
                return Err(DEPTH.into());
            }
            return Ok(height);
        }
        let Some(object) = self.doc.objects.get(&id) else {
            return Ok(0);
        };
        self.heights.insert(id, None);
        let height = self.value(object, depth, true)?;
        self.heights.insert(id, Some(height));
        Ok(height)
    }

    fn dictionary(&mut self, dict: &Dictionary, depth: usize) -> Check<usize> {
        let mut height = 0;
        for (key, value) in dict.iter() {
            height = height.max(self.value(value, depth, !link(key))?);
        }
        Ok(height)
    }

    fn value(&mut self, v: &Object, depth: usize, refs: bool) -> Check<usize> {
        if depth > self.limits.depth {
            return Err(DEPTH.into());
        }
        self.count += 1;
        if self.count > self.limits.values {
            return Err(VALUES.into());
        }
        if self.count.is_multiple_of(256) {
            checkpoint()?;
        }
        let next = depth + 1;
        let height = match v {
            Object::Reference(id) if refs => self.indirect(*id, next)?,
            Object::Dictionary(dict) => self.dictionary(dict, next)?,
            Object::Stream(stream) => self.dictionary(&stream.dict, next)?,
            Object::Array(items) => {
                let mut height = 0;
                for item in items {
                    height = height.max(self.value(item, next, refs)?);
                }
                height
            }
            _ => return Ok(0),
        };
        Ok(height + 1)
    }
}

type Branch = (ObjectId, Option<ObjectId>, usize);

fn page_tree(doc: &Document, limits: Limits) -> Check {
    let mut tree = PageTree::new(doc, limits)?;
    let mut seen = HashSet::new();
    let mut pages = 0;
    while let Some(branch) = tree.stack.pop() {
        checkpoint()?;
        if !seen.insert(branch.0) {
            return Err(CYCLE.into());
        }
        let left = limits.objects.saturating_sub(seen.len());
        if tree.visit(branch, left)? {
            pages += 1;
            if pages > limits.pages {
                return Err(PAGES.into());
            }
        }
    }
    if pages == 0 {
        return Err(TREE.into());
    }
    Ok(())
}

struct PageTree<'a> {
    doc: &'a Document,
    limits: Limits,
    stack: Vec<Branch>,
}

impl<'a> PageTree<'a> {
    fn new(doc: &'a Document, limits: Limits) -> Check<Self> {
        let root = doc
            .catalog()
            .and_then(|d| d.get(b"Pages"))
            .and_then(Object::as_reference)
            .map_err(|_| TREE)?;
        let stack = vec![(root, None, 1)];
        Ok(Self { doc, limits, stack })
    }

    fn node(&self, branch: Branch) -> Check<&'a Dictionary> {
        let (id, parent, depth) = branch;
        if depth > self.limits.depth {
            return Err(DEPTH.into());
        }
        let object = self.doc.objects.get(&id).ok_or(TREE)?;
        let node = object.as_dict().map_err(|_| TREE)?;
        let found = node.get(b"Parent").and_then(Object::as_reference).ok();
        if parent != found {
            return Err(TREE.into());
        }
        Ok(node)
    }

    // Visit each page once. Queue children only within the remaining budget.
    fn visit(&mut self, branch: Branch, left: usize) -> Check<bool> {
        let node = self.node(branch)?;
        let (id, parent, depth) = branch;
        match node.get_type().map_err(|_| TREE)? {
            b"Page" if parent.is_some() => Ok(true),
            b"Pages" => {
                let kids = self.children(node)?;
                if self.stack.len() + kids.len() > left {
                    return Err(OBJECTS.into());
                }
                for item in kids {
                    let kid = item.as_reference().map_err(|_| TREE)?;
                    self.stack.push((kid, Some(id), depth + 1));
                }
                Ok(false)
            }
            _ => Err(TREE.into()),
        }
    }

    fn children(&self, node: &'a Dictionary) -> Check<&'a [Object]> {
        let max = self.limits.pages;
        let count = node
            .get_deref(b"Count", self.doc)
            .and_then(Object::as_i64)
            .map_err(|_| TREE)?;
        let kids = node
            .get_deref(b"Kids", self.doc)
            .and_then(Object::as_array)
            .map_err(|_| TREE)?;
        if count < 0 || count as usize > max || kids.len() > max {
            return Err(PAGES.into());
        }
        Ok(kids)
    }
}
