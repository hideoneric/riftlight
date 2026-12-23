//! Text markup used by League game data and by Riot's news articles.
//!
//! Two parsers, both pure:
//!
//! - [`parse_markup`] reads the tag soup in item, augment and mastery
//!   descriptions (`<scaleAP>30% Ability Power</scaleAP><br>...`) and
//!   returns lines of styled [`Span`]s. Unknown tags keep their text.
//! - [`parse_html`] reads the small HTML subset of a Riot news article and
//!   returns [`Block`]s (headings, paragraphs, list items, quotes, images,
//!   videos, rules).
//!
//! Neither keeps markup the app cannot draw. Both decode the common HTML
//! entities.

/// The color class of a run of text. The app maps each one to a theme
/// color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tone {
    /// Normal text.
    #[default]
    Plain,
    /// Ability power and adaptive force.
    AbilityPower,
    /// Attack damage and physical damage.
    AttackDamage,
    /// Magic damage.
    MagicDamage,
    /// True damage.
    TrueDamage,
    /// Health.
    Health,
    /// Healing.
    Healing,
    /// Shields.
    Shield,
    /// Armor.
    Armor,
    /// Magic resist.
    MagicResist,
    /// Movement speed.
    Speed,
    /// Attack speed and on-hit.
    AttackSpeed,
    /// Critical strikes.
    Crit,
    /// Ability haste and cooldowns.
    Haste,
    /// Life steal and omnivamp.
    Lifesteal,
    /// Gold.
    Gold,
    /// Highlighted keywords.
    Keyword,
    /// Crowd control and other status effects.
    Status,
    /// Stat names in an item's stat list.
    Stats,
    /// Quest lines.
    Quest,
    /// Reward lines.
    Reward,
    /// Warnings ("Limited to 1.").
    Danger,
    /// Small print in rules and flavor text.
    Rules,
}

/// A small glyph inside game text, from a `%i:name%` placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatIcon {
    /// Health.
    Health,
    /// Attack damage.
    AttackDamage,
    /// Ability power.
    AbilityPower,
    /// Armor.
    Armor,
    /// Magic resist.
    MagicResist,
    /// Gold.
    Gold,
    /// On-hit effects.
    OnHit,
}

/// The glyph of a `%i:name%` placeholder, or `None` for names the app has
/// no glyph for.
fn stat_icon(name: &str) -> Option<StatIcon> {
    Some(match name.to_ascii_lowercase().as_str() {
        "scalehealth" => StatIcon::Health,
        "scalead" => StatIcon::AttackDamage,
        "scaleap" => StatIcon::AbilityPower,
        "scalearmor" | "scalear" => StatIcon::Armor,
        "scalemr" => StatIcon::MagicResist,
        "goldcoins" => StatIcon::Gold,
        "onhit" => StatIcon::OnHit,
        _ => return None,
    })
}

/// A run of text with one style.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Span {
    /// The text. Empty when the span is an `icon`.
    pub text: String,
    /// A glyph drawn at this place in the line.
    pub icon: Option<StatIcon>,
    /// Color class.
    pub tone: Tone,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Link target, for article text.
    pub link: Option<String>,
}

/// One line of styled text.
pub type Line = Vec<Span>;

/// A block of an article body.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A heading. `level` is 2 to 6; `id` is a stable anchor.
    Heading {
        /// HTML heading level.
        level: u8,
        /// Heading text.
        text: String,
    },
    /// A paragraph.
    Paragraph(Line),
    /// One bullet of a list.
    ListItem(Line),
    /// A quoted paragraph.
    Quote(Line),
    /// An image by URL.
    Image(String),
    /// An embedded video, by the URL to open it.
    Video(String),
    /// A horizontal rule.
    Rule,
    /// An embedded champion build (demo guides only; Riot articles have
    /// none).
    Build(Box<EmbeddedBuild>),
}

/// A champion build shown inside a guide.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedBuild {
    /// Champion key.
    pub champion_id: i64,
    /// Title ("Ahri Mid Builds").
    pub title: String,
    /// Variant label ("AP").
    pub label: String,
    /// Games the build is based on.
    pub games: u64,
    /// Rune ids: keystone first, then the rest of the primary tree, then
    /// the secondary tree.
    pub runes: Vec<i64>,
    /// Core build order, item ids.
    pub core_items: Vec<i64>,
    /// Situational items.
    pub situational_items: Vec<i64>,
}

// ---------------------------------------------------------------- tokens

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Text(String),
    Open(String, &'a str),
    Close(String),
}

/// Splits markup into tags and decoded text. Tag names are lowercased.
/// Comments, `<meta>` and stray `<` are handled without panicking.
fn tokenize(input: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = input;
    while !rest.is_empty() {
        match rest.find('<') {
            Some(0) => {
                if let Some(end) = rest[1..].find('>') {
                    let inner = &rest[1..1 + end];
                    rest = &rest[end + 2..];
                    if inner.starts_with('!') {
                        continue;
                    }
                    let inner = inner.trim_end_matches('/').trim();
                    if let Some(name) = inner.strip_prefix('/') {
                        out.push(Token::Close(name.trim().to_ascii_lowercase()));
                    } else {
                        let (name, attrs) = match inner.find(char::is_whitespace) {
                            Some(i) => (&inner[..i], &inner[i..]),
                            None => (inner, ""),
                        };
                        out.push(Token::Open(name.to_ascii_lowercase(), attrs));
                    }
                } else {
                    out.push(Token::Text(decode_entities(rest)));
                    rest = "";
                }
            }
            Some(i) => {
                out.push(Token::Text(decode_entities(&rest[..i])));
                rest = &rest[i..];
            }
            None => {
                out.push(Token::Text(decode_entities(rest)));
                rest = "";
            }
        }
    }
    out
}

/// Decodes `&amp;`, `&nbsp;`, numeric entities and a few common named ones.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest[..rest.len().min(12)].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "rsquo" | "lsquo" => Some('\''),
            "rdquo" | "ldquo" => Some('"'),
            "ndash" => Some('-'),
            "mdash" => Some('-'),
            "hellip" => Some('…'),
            _ => name
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Value of an attribute (`href`, `src`) in a tag's attribute text.
fn attr(attrs: &str, name: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some(i) = rest.find(name) {
        let before_ok = i == 0 || rest.as_bytes()[i - 1].is_ascii_whitespace();
        let after = rest[i + name.len()..].trim_start();
        if before_ok && let Some(after) = after.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next()?;
            if quote == '"' || quote == '\'' {
                let body = &after[1..];
                let end = body.find(quote)?;
                return Some(decode_entities(&body[..end]));
            }
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            return Some(decode_entities(&after[..end]));
        }
        rest = &rest[i + name.len()..];
    }
    None
}

// ---------------------------------------------------------------- game markup

/// Tone of a game data tag, or `None` for tags that do not color text.
fn tag_tone(tag: &str) -> Option<Tone> {
    Some(match tag {
        "scaleap" | "scaleaf" | "scaleadaptive" => Tone::AbilityPower,
        "magicdamage" => Tone::MagicDamage,
        "scalead" | "physicaldamage" | "scalebonusad" => Tone::AttackDamage,
        "truedamage" => Tone::TrueDamage,
        "scalehealth" | "scalehealthbonus" | "health" => Tone::Health,
        "healing" | "scalehealing" => Tone::Healing,
        "shield" | "scaleshield" => Tone::Shield,
        "scalearmor" | "armor" => Tone::Armor,
        "scalemr" | "magicresist" => Tone::MagicResist,
        "speed" | "scalems" => Tone::Speed,
        "scaleas" | "attackspeed" | "onhit" => Tone::AttackSpeed,
        "scalecrit" | "crit" | "critchance" => Tone::Crit,
        "scaleabilityhaste" | "abilityhaste" | "cooldown" => Tone::Haste,
        "lifesteal" | "omnivamp" | "scalelifesteal" => Tone::Lifesteal,
        "gold" => Tone::Gold,
        "status" => Tone::Status,
        "stats" => Tone::Stats,
        "keyword" | "attention" | "keywordmajor" | "keywordstealth" | "spellname" | "passive"
        | "active" | "jadeunique" | "unique" | "raritylegendary" | "raritymythic" => Tone::Keyword,
        "quest" | "questname" => Tone::Quest,
        "reward" | "questreward" => Tone::Reward,
        "danger" => Tone::Danger,
        "rules" | "flavortext" => Tone::Rules,
        _ => return None,
    })
}

/// Whether a tag makes its text bold.
fn tag_bold(tag: &str) -> bool {
    matches!(
        tag,
        "b" | "strong"
            | "attention"
            | "passive"
            | "active"
            | "jadeunique"
            | "unique"
            | "keywordmajor"
            | "quest"
            | "questname"
            | "reward"
            | "questreward"
    )
}

/// Parses game data markup into lines. `<br>` and `<li>` start new lines;
/// several `<br>` in a row leave one empty line, or none after a list of
/// stats. The `%i:name%` placeholders of the common stats become icon
/// spans; the others and `@Var@` value placeholders are removed.
pub fn parse_markup(input: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![Vec::new()];
    let mut stack: Vec<String> = Vec::new();
    for token in tokenize(input) {
        match token {
            Token::Open(name, _) => match name.as_str() {
                "br" | "li" => lines.push(Vec::new()),
                _ => stack.push(name),
            },
            Token::Close(name) => {
                if let Some(pos) = stack.iter().rposition(|t| *t == name) {
                    stack.truncate(pos);
                }
                if name == "li" || name == "stats" {
                    lines.push(Vec::new());
                }
            }
            Token::Text(text) => {
                let mut tone = stack
                    .iter()
                    .rev()
                    .find_map(|t| tag_tone(t))
                    .unwrap_or_default();
                // The numbers in a list of stats are bold, not colored.
                if tone == Tone::Keyword && stack.iter().any(|t| t == "stats") {
                    tone = Tone::Plain;
                }
                let style = Span {
                    tone,
                    bold: stack.iter().any(|t| tag_bold(t)),
                    italic: stack
                        .iter()
                        .any(|t| matches!(t.as_str(), "i" | "em" | "rules" | "flavortext")),
                    ..Span::default()
                };
                for (text, icon) in split_placeholders(&text) {
                    if !text.is_empty() {
                        let span = Span {
                            text,
                            ..style.clone()
                        };
                        push_span(lines.last_mut(), span);
                    }
                    if icon.is_some() {
                        let span = Span {
                            icon,
                            ..Span::default()
                        };
                        push_span(lines.last_mut(), span);
                    }
                }
            }
        }
    }
    // Collapse runs of empty lines to one and trim both ends.
    let mut out: Vec<Line> = Vec::new();
    for line in lines {
        let empty = line
            .iter()
            .all(|s| s.text.trim().is_empty() && s.icon.is_none());
        let no_gap = |l: &Line| l.is_empty() || l.iter().any(|s| s.tone == Tone::Stats);
        if empty && out.last().is_none_or(no_gap) {
            continue;
        }
        out.push(if empty { Vec::new() } else { line });
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

/// Plain text of markup, lines joined with spaces. For search.
pub fn plain_text(input: &str) -> String {
    parse_markup(input)
        .iter()
        .map(|line| line.iter().map(|s| s.text.as_str()).collect::<String>())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Splits text at its icon placeholders: each piece of text comes with the
/// icon that follows it. Other placeholders are removed.
fn split_placeholders(text: &str) -> Vec<(String, Option<StatIcon>)> {
    let mut pieces = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let next = [rest.find("%i:"), rest.find('@')]
            .into_iter()
            .flatten()
            .min();
        let Some(i) = next else { break };
        out.push_str(&rest[..i]);
        let (open, close) = if rest[i..].starts_with("%i:") {
            ("%i:", '%')
        } else {
            ("@", '@')
        };
        let after = &rest[i + open.len()..];
        match after.find(close) {
            Some(end) if !after[..end].contains(char::is_whitespace) => {
                if close == '%'
                    && let Some(icon) = stat_icon(&after[..end])
                {
                    pieces.push((single_spaces(&out), Some(icon)));
                    out.clear();
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str(open);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    pieces.push((single_spaces(&out), None));
    pieces
}

/// `text` without the double spaces that removed placeholders leave.
fn single_spaces(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    for c in text.chars() {
        if c == ' ' && cleaned.ends_with(' ') {
            continue;
        }
        cleaned.push(c);
    }
    cleaned
}

fn push_span(line: Option<&mut Line>, span: Span) {
    let Some(line) = line else { return };
    if let Some(last) = line.last_mut()
        && last.icon.is_none()
        && span.icon.is_none()
        && last.tone == span.tone
        && last.bold == span.bold
        && last.italic == span.italic
        && last.link == span.link
    {
        last.text.push_str(&span.text);
        return;
    }
    line.push(span);
}

// ---------------------------------------------------------------- articles

/// Parses article HTML into blocks. Text outside any block tag becomes a
/// paragraph. Empty paragraphs are dropped.
pub fn parse_html(input: &str) -> Vec<Block> {
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Paragraph,
        ListItem,
        Quote,
        Heading(u8),
    }
    let mut blocks = Vec::new();
    let mut current: Line = Vec::new();
    let mut kind = Kind::Paragraph;
    let mut bold = 0usize;
    let mut italic = 0usize;
    let mut quote = 0usize;
    let mut link: Option<String> = None;

    let flush = |blocks: &mut Vec<Block>, current: &mut Line, kind: Kind| {
        let line = std::mem::take(current);
        let text: String = line.iter().map(|s| s.text.as_str()).collect();
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        blocks.push(match kind {
            Kind::Heading(level) => Block::Heading {
                level,
                text: collapse_spaces(text),
            },
            Kind::ListItem => Block::ListItem(trim_line(line)),
            Kind::Quote => Block::Quote(trim_line(line)),
            Kind::Paragraph => Block::Paragraph(trim_line(line)),
        });
    };

    for token in tokenize(input) {
        match token {
            Token::Open(name, attrs) => match name.as_str() {
                "p" | "div" | "header" | "section" | "ul" | "ol" | "table" | "tr" => {
                    flush(&mut blocks, &mut current, kind);
                    kind = if quote > 0 {
                        Kind::Quote
                    } else {
                        Kind::Paragraph
                    };
                }
                "br" => {
                    let keep = kind;
                    flush(&mut blocks, &mut current, kind);
                    kind = keep;
                }
                "li" => {
                    flush(&mut blocks, &mut current, kind);
                    kind = Kind::ListItem;
                }
                "blockquote" => {
                    flush(&mut blocks, &mut current, kind);
                    quote += 1;
                    kind = Kind::Quote;
                }
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    flush(&mut blocks, &mut current, kind);
                    let level = name[1..].parse().unwrap_or(2u8).max(2);
                    kind = Kind::Heading(level);
                }
                "hr" => {
                    flush(&mut blocks, &mut current, kind);
                    blocks.push(Block::Rule);
                }
                "img" => {
                    if let Some(src) = attr(attrs, "src")
                        && src.starts_with("https://")
                    {
                        flush(&mut blocks, &mut current, kind);
                        blocks.push(Block::Image(src));
                    }
                }
                "iframe" => {
                    if let Some(src) = attr(attrs, "src")
                        && src.starts_with("https://")
                    {
                        flush(&mut blocks, &mut current, kind);
                        blocks.push(Block::Video(video_link(&src)));
                    }
                }
                "strong" | "b" => bold += 1,
                "em" | "i" => italic += 1,
                "a" => link = attr(attrs, "href").filter(|h| h.starts_with("http")),
                _ => {}
            },
            Token::Close(name) => match name.as_str() {
                "p" | "div" | "header" | "section" | "li" | "h1" | "h2" | "h3" | "h4" | "h5"
                | "h6" | "td" => {
                    flush(&mut blocks, &mut current, kind);
                    kind = if quote > 0 {
                        Kind::Quote
                    } else {
                        Kind::Paragraph
                    };
                }
                "blockquote" => {
                    flush(&mut blocks, &mut current, kind);
                    quote = quote.saturating_sub(1);
                    kind = if quote > 0 {
                        Kind::Quote
                    } else {
                        Kind::Paragraph
                    };
                }
                "strong" | "b" => bold = bold.saturating_sub(1),
                "em" | "i" => italic = italic.saturating_sub(1),
                "a" => link = None,
                _ => {}
            },
            Token::Text(text) => {
                let text = text.replace(['\n', '\t', '\r'], " ");
                if text.is_empty() {
                    continue;
                }
                push_span(
                    Some(&mut current),
                    Span {
                        text,
                        tone: Tone::Plain,
                        bold: bold > 0,
                        italic: italic > 0,
                        link: link.clone(),
                        icon: None,
                    },
                );
            }
        }
    }
    flush(&mut blocks, &mut current, kind);
    blocks
}

/// The headings that make up the table of contents: every level-2 heading,
/// or level-3 headings when there is no level 2. Returns block indexes and
/// texts.
pub fn table_of_contents(blocks: &[Block]) -> Vec<(usize, String)> {
    let levels: Vec<u8> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Heading { level, .. } => Some(*level),
            _ => None,
        })
        .collect();
    let Some(top) = levels.iter().min().copied() else {
        return Vec::new();
    };
    blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| match b {
            Block::Heading { level, text } if *level == top => Some((i, text.clone())),
            _ => None,
        })
        .collect()
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn trim_line(mut line: Line) -> Line {
    if let Some(first) = line.first_mut() {
        first.text = first.text.trim_start().to_owned();
    }
    if let Some(last) = line.last_mut() {
        last.text = last.text.trim_end().to_owned();
    }
    for span in &mut line {
        let mut collapsed = String::with_capacity(span.text.len());
        for c in span.text.chars() {
            if c == ' ' && collapsed.ends_with(' ') {
                continue;
            }
            collapsed.push(c);
        }
        span.text = collapsed;
    }
    line.retain(|s| !s.text.is_empty());
    line
}

/// The thumbnail (JPEG, 1280x720) of a YouTube watch URL as [`Block::Video`]
/// has them. `None` for other videos.
pub fn video_thumbnail(url: &str) -> Option<String> {
    let id = url.strip_prefix("https://www.youtube.com/watch?v=")?;
    let valid = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (!id.is_empty() && id.chars().all(valid))
        .then(|| format!("https://i.ytimg.com/vi/{id}/maxresdefault.jpg"))
}

/// Turns an embed URL into a link a browser can open
/// (`youtube.com/embed/ID` becomes `youtube.com/watch?v=ID`).
fn video_link(src: &str) -> String {
    if let Some(rest) = src.split("youtube.com/embed/").nth(1) {
        let id = rest.split(['?', '&', '/']).next().unwrap_or(rest);
        return format!("https://www.youtube.com/watch?v={id}");
    }
    src.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(line: &Line) -> Vec<(&str, Tone, bool)> {
        line.iter()
            .map(|s| (s.text.as_str(), s.tone, s.bold))
            .collect()
    }

    #[test]
    fn markup_colors_and_lines() {
        let lines = parse_markup(
            "Gain <scaleAP>30% Ability Power</scaleAP>.<br><br><rules>Once per game.</rules>",
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(
            texts(&lines[0]),
            vec![
                ("Gain ", Tone::Plain, false),
                ("30% Ability Power", Tone::AbilityPower, false),
                (".", Tone::Plain, false)
            ]
        );
        assert!(lines[1].is_empty());
        assert_eq!(lines[2][0].tone, Tone::Rules);
        assert!(lines[2][0].italic);
    }

    #[test]
    fn markup_removes_placeholders_and_unknown_tags() {
        let lines = parse_markup("Collect %i:coin% Tokens <foo>now</foo> for @Value@ gold");
        assert_eq!(lines.len(), 1);
        let text: String = lines[0].iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, "Collect Tokens now for gold");
    }

    #[test]
    fn markup_keeps_stat_icons() {
        let lines = parse_markup("Gain <gold>+%i:goldCoins%150 gold</gold> and 5% %i:scaleAP%.");
        let icons: Vec<_> = lines[0].iter().filter_map(|s| s.icon).collect();
        assert_eq!(icons, vec![StatIcon::Gold, StatIcon::AbilityPower]);
        assert_eq!(texts(&lines[0])[1], ("+", Tone::Gold, false));
        assert_eq!(texts(&lines[0])[3], ("150 gold", Tone::Gold, false));
        assert_eq!(plain_text("+%i:scaleHealth%5% health"), "+5% health");
    }

    #[test]
    fn markup_item_stats() {
        let lines = parse_markup(
            "<stats><attention>70</attention> Attack Damage</stats><br><br>Hits hard.<br><br>Twice.",
        );
        assert_eq!(
            texts(&lines[0]),
            vec![
                ("70", Tone::Plain, true),
                (" Attack Damage", Tone::Stats, false)
            ]
        );
        // No gap after the stats, one between paragraphs.
        let lengths: Vec<_> = lines.iter().map(Vec::len).collect();
        assert_eq!(lengths, vec![2, 1, 0, 1]);
    }

    #[test]
    fn markup_magic_damage_and_bold() {
        let lines = parse_markup("<attention>Big</attention> <magicDamage>hit</magicDamage>");
        assert_eq!(lines[0][0].tone, Tone::Keyword);
        assert!(lines[0][0].bold);
        assert_eq!(lines[0][2].tone, Tone::MagicDamage);
    }

    #[test]
    fn entities_decode() {
        assert_eq!(
            decode_entities("a&amp;b&nbsp;c&#39;d&#x2014;e&bogus;"),
            "a&b c'd\u{2014}e&bogus;"
        );
    }

    #[test]
    fn html_blocks_and_toc() {
        let html = r#"<p>Intro <strong>bold</strong> and <a href="https://x.test/a">link</a>.</p>
            <h2>First</h2><ul><li>One</li><li>Two</li></ul><hr>
            <blockquote><p>Said</p></blockquote>
            <img src="https://img.test/a.png"><h2>Second</h2>
            <iframe src="https://www.youtube.com/embed/abc123?rel=0"></iframe>"#;
        let blocks = parse_html(html);
        let Block::Paragraph(intro) = &blocks[0] else {
            panic!("{:?}", blocks[0])
        };
        assert!(intro.iter().any(|s| s.bold && s.text == "bold"));
        assert!(
            intro
                .iter()
                .any(|s| s.link.as_deref() == Some("https://x.test/a"))
        );
        assert_eq!(
            blocks[1],
            Block::Heading {
                level: 2,
                text: "First".into()
            }
        );
        assert!(matches!(&blocks[2], Block::ListItem(l) if l[0].text == "One"));
        assert!(matches!(&blocks[3], Block::ListItem(l) if l[0].text == "Two"));
        assert_eq!(blocks[4], Block::Rule);
        assert!(matches!(&blocks[5], Block::Quote(l) if l[0].text == "Said"));
        assert_eq!(blocks[6], Block::Image("https://img.test/a.png".into()));
        assert_eq!(
            blocks[8],
            Block::Video("https://www.youtube.com/watch?v=abc123".into())
        );
        let toc = table_of_contents(&blocks);
        assert_eq!(toc, vec![(1, "First".into()), (7, "Second".into())]);
    }

    #[test]
    fn youtube_videos_have_a_thumbnail() {
        assert_eq!(
            video_thumbnail("https://www.youtube.com/watch?v=ab-c_12").as_deref(),
            Some("https://i.ytimg.com/vi/ab-c_12/maxresdefault.jpg")
        );
        for other in [
            "https://www.youtube.com/watch?v=",
            "https://www.youtube.com/watch?v=../x",
            "https://example.com/watch?v=abc",
        ] {
            assert_eq!(video_thumbnail(other), None);
        }
    }

    #[test]
    fn html_tolerates_broken_input() {
        let blocks = parse_html("<p>open <b>never closed <");
        assert_eq!(blocks.len(), 1);
        assert!(parse_html("").is_empty());
        assert!(parse_markup("").is_empty());
    }
}
