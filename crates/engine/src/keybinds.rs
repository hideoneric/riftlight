//! Which keys open the scoreboard, from League's own settings file
//! (`Config/input.ini` in the install folder). The overlay uses them to show
//! the item difference only while the scoreboard is open.

/// A key or mouse button with the modifiers that must be held with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyChord {
    /// League's name of the key in lower case, such as `tab`, `o`, `f1` or
    /// `button 4`.
    pub key: String,
    /// Ctrl must be held.
    pub ctrl: bool,
    /// Shift must be held.
    pub shift: bool,
    /// Alt must be held.
    pub alt: bool,
}

/// The keys that open the scoreboard. An unbound action has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreboardKeys {
    /// The scoreboard is open while one of these is held
    /// (`evtHoldShowScoreBoard`).
    pub hold: Vec<KeyChord>,
    /// Each press opens or closes the scoreboard (`evtShowScoreBoard`).
    pub toggle: Vec<KeyChord>,
}

impl Default for ScoreboardKeys {
    /// League's defaults: hold Tab, or press O.
    fn default() -> Self {
        let key = |name: &str| {
            vec![KeyChord {
                key: name.to_owned(),
                ..KeyChord::default()
            }]
        };
        ScoreboardKeys {
            hold: key("tab"),
            toggle: key("o"),
        }
    }
}

impl ScoreboardKeys {
    /// Reads `input.ini`. An action that is missing keeps its default, since
    /// League writes some of them only once the player changes them.
    pub fn parse(text: &str) -> ScoreboardKeys {
        let mut keys = ScoreboardKeys::default();
        let mut actions = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                // `[WASD]` holds other bindings, for that way of moving.
                actions = line.eq_ignore_ascii_case("[GameEvents]")
                    || line.eq_ignore_ascii_case("[HUDEvents]");
                continue;
            }
            let Some((action, value)) = line.split_once('=').filter(|_| actions) else {
                continue;
            };
            let action = action.trim();
            if action.eq_ignore_ascii_case("evtHoldShowScoreBoard") {
                keys.hold = chords(value);
            } else if action.eq_ignore_ascii_case("evtShowScoreBoard") {
                keys.toggle = chords(value);
            }
        }
        keys
    }
}

/// The key combinations of a value such as `[Shift][Tab],[<Unbound>]`.
fn chords(value: &str) -> Vec<KeyChord> {
    let mut chords = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find('[') {
        // A comma between two brackets starts the next combination.
        if rest[..start].contains(',') {
            chords.extend(chord(std::mem::take(&mut names)));
        }
        let inside = &rest[start + 1..];
        // The key can be a bracket itself: `[]]`.
        let Some(end) = inside
            .char_indices()
            .skip(1)
            .find_map(|(i, c)| (c == ']').then_some(i))
        else {
            break;
        };
        names.push(inside[..end].trim().to_lowercase());
        rest = &inside[end + 1..];
    }
    chords.extend(chord(names));
    chords
}

/// The combination of `names`: the last one is the key, the others are its
/// modifiers. `None` without a key.
fn chord(mut names: Vec<String>) -> Option<KeyChord> {
    let key = names.pop().filter(|key| key != "<unbound>")?;
    let held = |modifier: &str| names.iter().any(|name| name == modifier);
    Some(KeyChord {
        ctrl: held("ctrl"),
        shift: held("shift"),
        alt: held("alt"),
        key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> KeyChord {
        KeyChord {
            key: name.to_owned(),
            ..KeyChord::default()
        }
    }

    #[test]
    fn missing_actions_keep_the_defaults() {
        let default = ScoreboardKeys::default();
        assert_eq!(default.hold, [key("tab")]);
        assert_eq!(default.toggle, [key("o")]);
        assert_eq!(ScoreboardKeys::parse(""), default);
        let other = "[GameEvents]\r\nevtOpenShop=[p]\r\n";
        assert_eq!(ScoreboardKeys::parse(other), default);
    }

    #[test]
    fn reads_both_actions() {
        let text = "\r\n[GameEvents]\r\nevtShowScoreBoard=[<Unbound>]\r\n\r\n\
                    [HUDEvents]\r\nevtHoldShowScoreBoard=[Button 4]\r\n";
        let keys = ScoreboardKeys::parse(text);
        assert_eq!(keys.hold, [key("button 4")]);
        assert!(keys.toggle.is_empty());
    }

    #[test]
    fn other_sections_do_not_count() {
        let text = "[HUDEvents]\nevtHoldShowScoreBoard=[z]\n\
                    [WASD]\nevtHoldShowScoreBoard=[c]\nevtShowScoreBoard=[c]\n";
        let keys = ScoreboardKeys::parse(text);
        assert_eq!(keys.hold, [key("z")]);
        assert_eq!(keys.toggle, [key("o")]);
    }

    #[test]
    fn reads_combinations_and_second_keys() {
        assert_eq!(
            chords("[Ctrl][Shift][Tab], [Alt][`]"),
            [
                KeyChord {
                    ctrl: true,
                    shift: true,
                    ..key("tab")
                },
                KeyChord {
                    alt: true,
                    ..key("`")
                }
            ]
        );
        assert_eq!(chords("[<Unbound>],[x]"), [key("x")]);
        // Keys that are part of the syntax.
        assert_eq!(chords("[,],[]]"), [key(","), key("]")]);
        assert_eq!(chords("[[]"), [key("[")]);
        // A modifier can be the key.
        assert_eq!(chords("[Shift]"), [key("shift")]);
    }

    #[test]
    fn broken_values_bind_nothing() {
        for value in ["", " ", "Tab", "[", "[]", "[Tab", ","] {
            assert!(chords(value).is_empty(), "{value:?}");
        }
    }
}
