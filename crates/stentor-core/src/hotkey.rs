use serde::Deserialize;

/// Keys held when the user records a hotkey. `code` names the main key by its
/// place on the keyboard, like `KeyJ` (W3C `KeyboardEvent.code`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct KeyPress {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub code: String,
}

/// The combination as text, like `Ctrl+Shift+J`, or why it cannot be a hotkey.
pub fn hotkey(press: &KeyPress) -> Result<String, &'static str> {
    let code = press.code.as_str();
    let function_key =
        code.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=24).contains(&n));
    // The whole computer loses this combination, so plain typing is out.
    if !(press.ctrl || press.alt || press.win || function_key) {
        return Err("Add Ctrl, Alt or Win to the key");
    }
    let key = ["Key", "Digit", "Arrow"].iter().find_map(|prefix| code.strip_prefix(prefix)).unwrap_or(code);
    if key.is_empty() {
        return Err("This key cannot be used");
    }
    let held = [(press.ctrl, "Ctrl"), (press.alt, "Alt"), (press.shift, "Shift"), (press.win, "Super")];
    let parts: Vec<&str> =
        held.into_iter().filter(|(held, _)| *held).map(|(_, name)| name).chain([key]).collect();
    Ok(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(held: &str, code: &str) -> Result<String, &'static str> {
        hotkey(&KeyPress {
            ctrl: held.contains('c'),
            alt: held.contains('a'),
            shift: held.contains('s'),
            win: held.contains('w'),
            code: code.into(),
        })
    }

    #[test]
    fn combinations_are_written_the_usual_way() {
        assert_eq!(press("c", "KeyJ").unwrap(), "Ctrl+J");
        assert_eq!(press("sac", "Digit1").unwrap(), "Ctrl+Alt+Shift+1");
        assert_eq!(press("w", "ArrowUp").unwrap(), "Super+Up");
        assert_eq!(press("", "F9").unwrap(), "F9");
    }

    #[test]
    fn plain_typing_is_refused() {
        for (held, code) in [("", "KeyJ"), ("s", "KeyJ"), ("", "Space"), ("", "F25"), ("", "Fn"), ("c", "")] {
            assert!(press(held, code).is_err(), "{held} {code}");
        }
    }
}
