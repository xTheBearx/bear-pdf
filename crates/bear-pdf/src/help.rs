//! The help text, read from `docs/HELP.md`: a list of topics, each a few kinds of block.

pub const TEXT: &str = include_str!("../../../docs/HELP.md");

#[derive(Debug, PartialEq)]
pub enum Block {
    Heading(String),
    Words(String),
    /// A step or a point, with what stands before it.
    Item(String, String),
    /// The first row holds the column names.
    Table(Vec<Vec<String>>),
}

#[derive(Debug, PartialEq)]
pub struct Topic {
    pub title: String,
    pub blocks: Vec<Block>,
}

impl Topic {
    /// Whether every one of the words stands somewhere in the topic.
    pub fn has(&self, words: &str) -> bool {
        let mut all = self.title.to_lowercase();
        for block in &self.blocks {
            let text = match block {
                Block::Heading(t) | Block::Words(t) | Block::Item(_, t) => t.clone(),
                Block::Table(rows) => rows.concat().join(" "),
            };
            all.push(' ');
            all.push_str(&text.replace(['*', '`'], "").to_lowercase());
        }
        let words = words.to_lowercase();
        words.split_whitespace().all(|w| all.contains(w))
    }
}

fn item(line: &str) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix("- ") {
        return Some(("•".into(), rest.into()));
    }
    let (number, rest) = line.split_once(". ")?;
    let counted = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    counted.then(|| (format!("{number}."), rest.into()))
}

fn row(line: &str) -> Option<Vec<String>> {
    let inner = line.strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(|c| c.trim().to_string()).collect())
}

/// Adds a line to the blocks of a topic. A line indented under a point or a paragraph
/// carries it on.
fn add(blocks: &mut Vec<Block>, line: &str, fresh: bool) {
    if let Some(cells) = row(line) {
        if cells.iter().all(|c| c.chars().all(|c| c == '-')) {
            return;
        }
        match blocks.last_mut() {
            Some(Block::Table(rows)) if !fresh => rows.push(cells),
            _ => blocks.push(Block::Table(vec![cells])),
        }
    } else if let Some(title) = line.strip_prefix("### ") {
        blocks.push(Block::Heading(title.into()));
    } else if let Some((mark, text)) = item(line) {
        blocks.push(Block::Item(mark, text));
    } else {
        match blocks.last_mut() {
            Some(Block::Words(text) | Block::Item(_, text)) if !fresh => {
                text.push(' ');
                text.push_str(line.trim());
            }
            _ => blocks.push(Block::Words(line.trim().into())),
        }
    }
}

pub fn topics(text: &str) -> Vec<Topic> {
    let mut topics: Vec<Topic> = Vec::new();
    let mut fresh = true;
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            topics.push(Topic {
                title: title.into(),
                blocks: Vec::new(),
            });
            fresh = true;
        } else if line.trim().is_empty() {
            fresh = true;
        } else if let Some(topic) = topics.last_mut() {
            add(&mut topic.blocks, line, fresh);
            fresh = false;
        }
    }
    topics
}

/// A line cut into plain, bold (`**`) and key (`` ` ``) pieces.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Style {
    Plain,
    Bold,
    Key,
}

pub fn pieces(line: &str) -> Vec<(Style, &str)> {
    let mut found = Vec::new();
    for (i, part) in line.split('`').enumerate() {
        if i % 2 == 1 {
            found.push((Style::Key, part));
            continue;
        }
        for (j, words) in part.split("**").enumerate() {
            let style = if j % 2 == 1 {
                Style::Bold
            } else {
                Style::Plain
            };
            found.push((style, words));
        }
    }
    found.retain(|p| !p.1.is_empty());
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, KEYS};
    use egui::Modifiers;

    #[test]
    fn the_text_is_read_as_topics() {
        let all = topics(TEXT);
        assert_eq!(all[0].title, "Start here");
        assert_eq!(all.last().unwrap().title, "All keys");
        let steps = all[0].blocks.iter();
        let steps = steps.filter(|b| matches!(b, Block::Item(..))).count();
        assert_eq!(steps, 4);
        assert!(all[0].has("copy CTRL+C"));
        assert!(!all[0].has("certificate"));
    }

    #[test]
    fn bold_and_keys_are_told_apart() {
        let cut = pieces("Press **Save** or `Ctrl+S`.");
        let want = [
            (Style::Plain, "Press "),
            (Style::Bold, "Save"),
            (Style::Plain, " or "),
            (Style::Key, "Ctrl+S"),
            (Style::Plain, "."),
        ];
        assert_eq!(cut, want);
    }

    fn written(modifiers: Modifiers, key: egui::Key) -> String {
        let key = match key.name() {
            "Plus" => "+",
            "Minus" => "-",
            "PageDown" => "Page Down",
            "PageUp" => "Page Up",
            "Questionmark" => "?",
            other => other,
        };
        let ctrl = if modifiers.command { "Ctrl+" } else { "" };
        let shift = if modifiers.shift { "Shift+" } else { "" };
        format!("{ctrl}{shift}{key}")
    }

    /// The list of keys in the help is written by hand, so it is held to the program's.
    #[test]
    fn every_key_is_in_the_help() {
        for (command, modifiers, key) in KEYS {
            if key == egui::Key::Equals {
                continue;
            }
            let words = command.words().trim_end_matches('…');
            let row = format!("| {words} | `{}` |", written(modifiers, key));
            assert!(TEXT.contains(&row), "{row}");
        }
        assert_eq!(Command::Help.words(), "How to use Bear PDF");
    }
}
