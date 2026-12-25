//! Finds an element of an interface file by its name and changes only that element: a value in it, its
//! position, or new elements inside. So a change fits every mod that still has the element, whatever
//! else that mod changed in the file.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Open,
    Close,
    Equals,
    Text,
}

struct Text {
    bytes: Vec<u8>,
    tokens: Vec<(Token, usize, usize)>,
}

/// An element: the numbers of its opening and closing bracket in the list of tokens.
type Block = (usize, usize);

impl Text {
    fn new(bytes: Vec<u8>) -> Self {
        let mut tokens = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let start = at;
            at += 1;
            let kind = match bytes[start] {
                b'#' => {
                    at += bytes[at..].iter().take_while(|&&byte| byte != b'\n').count();
                    continue;
                }
                byte if byte.is_ascii_whitespace() => continue,
                b'{' => Token::Open,
                b'}' => Token::Close,
                b'=' => Token::Equals,
                b'"' => {
                    let inside = bytes[at..].iter().take_while(|&&byte| byte != b'"' && byte != b'\n');
                    at = (at + inside.count() + 1).min(bytes.len());
                    Token::Text
                }
                _ => {
                    let ends = |byte: u8| byte.is_ascii_whitespace() || b"{}=#\"".contains(&byte);
                    at += bytes[at..].iter().take_while(|&&byte| !ends(byte)).count();
                    Token::Text
                }
            };
            tokens.push((kind, start, at));
        }
        Self { bytes, tokens }
    }

    fn word(&self, token: usize) -> &[u8] {
        let Some(&(Token::Text, start, end)) = self.tokens.get(token) else { return b"" };
        let word = &self.bytes[start..end];
        word.strip_prefix(b"\"").map_or(word, |word| word.strip_suffix(b"\"").unwrap_or(word))
    }

    fn is(&self, token: usize, kind: Token) -> bool {
        self.tokens.get(token).is_some_and(|&(is, ..)| is == kind)
    }

    /// The bracket that closes the one at `open`.
    fn close(&self, open: usize) -> Option<usize> {
        let mut depth = 0;
        (open..self.tokens.len()).find(|&at| {
            depth += i32::from(self.is(at, Token::Open)) - i32::from(self.is(at, Token::Close));
            depth == 0
        })
    }

    /// The first and the last token of the value of `key`, directly in this element.
    fn value(&self, (open, close): Block, key: &str) -> Option<(usize, usize)> {
        let mut at = open + 1;
        while at < close {
            if self.is(at, Token::Open) {
                at = self.close(at)? + 1;
                continue;
            }
            if self.is(at + 1, Token::Equals) && self.word(at).eq_ignore_ascii_case(key.as_bytes()) {
                let first = at + 2;
                let last = if self.is(first, Token::Open) { self.close(first)? } else { first };
                return (last < close).then_some((first, last));
            }
            at += 1;
        }
        None
    }

    /// The first element with this name inside another one, or anywhere. A part without a name, such as
    /// `background = { ... }`, answers to its key when it stands directly in the other one.
    fn named(&self, inside: Option<Block>, name: &str) -> Option<Block> {
        let (from, to) = inside.map_or((0, self.tokens.len()), |(open, close)| (open + 1, close));
        let named = (from..to).filter(|&at| self.is(at, Token::Open)).find_map(|open| {
            let block = (open, self.close(open)?);
            let (value, _) = self.value(block, "name")?;
            (self.word(value) == name.as_bytes()).then_some(block)
        });
        named.or_else(|| self.value(inside?, name).filter(|&(open, _)| self.is(open, Token::Open)))
    }

    fn replaced(&self, from: usize, to: usize, new: &str) -> Vec<u8> {
        [&self.bytes[..from], new.as_bytes(), &self.bytes[to..]].concat()
    }

    /// A new line at the start of an element.
    fn first_line(&self, (open, _): Block, line: &str) -> Vec<u8> {
        let after = self.tokens[open].2;
        self.replaced(after, after, &format!("\n{line}\n"))
    }
}

/// Is there such an element at all?
pub fn exists(bytes: &[u8], path: &[String]) -> bool {
    find(bytes, path).is_some()
}

fn find(bytes: &[u8], path: &[String]) -> Option<(Text, Block)> {
    let text = Text::new(bytes.to_vec());
    let block = locate(&text, path)?;
    Some((text, block))
}

fn locate(text: &Text, path: &[String]) -> Option<Block> {
    path.iter().try_fold(None, |inside, name| text.named(inside, name).map(Some))?
}

/// A short path and a path starting at the parent can name the same element.
pub(crate) fn same_element(bytes: &[u8], a: &[String], b: &[String]) -> bool {
    let text = Text::new(bytes.to_vec());
    locate(&text, a).is_some_and(|block| locate(&text, b) == Some(block))
}

/// Detect a property changed by a quoted replacement before a named edit.
pub(crate) fn property(bytes: &[u8], path: &[String], key: &str) -> Option<Vec<u8>> {
    let (text, block) = find(bytes, path)?;
    let (first, last) = text.value(block, key)?;
    Some(bytes[text.tokens[first].1..text.tokens[last].2].to_vec())
}

/// Named parents around a quoted line, even when the name follows that line.
pub(crate) fn parents(lines: &[Vec<u8>], line: usize) -> Vec<Vec<u8>> {
    let offset = lines[..line].iter().map(|line| line.len() + 1).sum::<usize>();
    let text = Text::new(lines.join(&b'\n'));
    let mut stack = Vec::new();
    for (at, &(kind, start, _)) in text.tokens.iter().enumerate() {
        if start >= offset {
            break;
        }
        match kind {
            Token::Open => stack.push(at),
            Token::Close => { stack.pop(); }
            _ => {}
        }
    }
    stack.into_iter().filter_map(|open| {
        let (at, _) = text.value((open, text.close(open)?), "name")?;
        Some(text.word(at).to_vec())
    }).collect()
}

/// Gives `key` of the element a new value. An element without it gets it.
pub fn set(bytes: &[u8], path: &[String], key: &str, value: &str) -> Option<Vec<u8>> {
    let (text, block) = find(bytes, path)?;
    Some(match text.value(block, key) {
        Some((first, last)) => text.replaced(text.tokens[first].1, text.tokens[last].2, value),
        None => text.first_line(block, &format!("{key} = {value}")),
    })
}

/// Moves the element from where it is now. `None` also when its place is no plain number.
pub fn shift(bytes: &[u8], path: &[String], by: (i32, i32)) -> Option<Vec<u8>> {
    let (text, block) = find(bytes, path)?;
    let Some(place) = text.value(block, "position") else {
        return Some(text.first_line(block, &format!("position = {{ x = {} y = {} }}", by.0, by.1)));
    };
    if !text.is(place.0, Token::Open) {
        return None;
    }
    let number = |key: &str| match text.value(place, key) {
        Some((at, _)) => std::str::from_utf8(text.word(at)).ok()?.parse::<i32>().ok(),
        None => Some(0),
    };
    let new = format!("{{ x = {} y = {} }}", number("x")?.checked_add(by.0)?, number("y")?.checked_add(by.1)?);
    Some(text.replaced(text.tokens[place.0].1, text.tokens[place.1].2, &new))
}

/// Compare the element type and body, ignoring comments and whitespace between tokens.
fn identical(a: &Text, (left, end): Block, b: &Text, (right, last): Block) -> bool {
    let tokens = |text: &Text, index: usize| {
        let (_, start, stop) = text.tokens[index];
        start..stop
    };
    left >= 2 && right >= 2 && end - left == last - right
        && (left - 2..=end).zip(right - 2..=last).all(|(i, j)| {
            a.bytes[tokens(a, i)] == b.bytes[tokens(b, j)]
        })
}

/// A group of children goes in whole. Never duplicate a child or merge conflicting definitions.
pub fn add(bytes: &[u8], path: &[String], lines: &[String]) -> Option<Vec<u8>> {
    let (text, (open, close)) = find(bytes, path)?;
    let new = Text::new(lines.join("\n").into_bytes());
    let mut names = std::collections::HashSet::new();
    let mut present = 0;
    let mut children = 0;
    let mut at = 0;
    while at < new.tokens.len() {
        if new.is(at, Token::Open) {
            let end = new.close(at)?;
            children += 1;
            if let Some((name, _)) = new.value((at, end), "name") {
                let name = std::str::from_utf8(new.word(name)).ok()?;
                if !names.insert(name) {
                    return None;
                }
                if let Some(existing) = text.named(Some((open, close)), name) {
                    if !identical(&text, existing, &new, (at, end)) {
                        return None;
                    }
                    present += 1;
                }
            }
            at = end;
        }
        at += 1;
    }
    if present > 0 {
        return (present == children).then_some(text.bytes);
    }
    let at = text.tokens[close].1;
    Some(text.replaced(at, at, &format!("\n{}\n", lines.join("\n"))))
}
