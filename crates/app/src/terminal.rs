//! UI-free helpers for the integrated terminal: key encoding and the ANSI palette.

/// Bytes a terminal sends for a key press (`key` uses GPUI key names), or `None` for bare modifiers.
pub fn key_bytes(key: &str, key_char: Option<&str>, ctrl: bool, alt: bool, shift: bool, app_cursor: bool) -> Option<Vec<u8>> {
    let arrow = |c: char| if app_cursor { format!("\x1bO{c}") } else { format!("\x1b[{c}") };
    let s = match key {
        "enter" => "\r".to_string(),
        "backspace" => if ctrl { "\x17".into() } else { "\x7f".into() },
        "tab" => if shift { "\x1b[Z".into() } else { "\t".into() },
        "escape" => "\x1b".into(),
        "up" => arrow('A'),
        "down" => arrow('B'),
        "right" => arrow('C'),
        "left" => arrow('D'),
        "home" => "\x1b[H".into(),
        "end" => "\x1b[F".into(),
        "delete" => "\x1b[3~".into(),
        "insert" => "\x1b[2~".into(),
        "pageup" => "\x1b[5~".into(),
        "pagedown" => "\x1b[6~".into(),
        "f1" => "\x1bOP".into(),
        "f2" => "\x1bOQ".into(),
        "f3" => "\x1bOR".into(),
        "f4" => "\x1bOS".into(),
        k if ctrl && k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() => {
            // Ctrl+letter -> control code (Ctrl+C = 0x03).
            return Some(vec![k.as_bytes()[0].to_ascii_lowercase() & 0x1f]);
        }
        _ => {
            let text = key_char?.to_string();
            if alt { format!("\x1b{text}") } else { text }
        }
    };
    Some(s.into_bytes())
}

/// 0xRRGGBB for ANSI color `index`: VS Code's dark palette (0-15), the xterm cube and grays.
pub fn ansi_rgb(index: usize, dark: bool) -> u32 {
    const DARK: [u32; 16] = [
        0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5,
        0x666666, 0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
    ];
    // VS Code's light ANSI palette: darker yellow/cyan and gray "white" stay readable on light glass.
    const LIGHT: [u32; 16] = [
        0x000000, 0xcd3131, 0x00bc00, 0x949800, 0x0451a5, 0xbc05bc, 0x0598bc, 0x555555,
        0x666666, 0xcd3131, 0x14ce14, 0xb5ba00, 0x0451a5, 0xbc05bc, 0x0598bc, 0xa5a5a5,
    ];
    match index {
        0..=15 => if dark { DARK[index] } else { LIGHT[index] },
        16..=231 => {
            let i = index - 16;
            let v = |x: usize| if x == 0 { 0 } else { 55 + x as u32 * 40 };
            (v(i / 36) << 16) | (v((i / 6) % 6) << 8) | v(i % 6)
        }
        _ => {
            let g = 8 + (index.min(255) - 232) as u32 * 10;
            (g << 16) | (g << 8) | g
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_to_terminal_bytes() {
        assert_eq!(key_bytes("enter", None, false, false, false, false), Some(b"\r".to_vec()));
        assert_eq!(key_bytes("c", Some("c"), true, false, false, false), Some(vec![3]));
        assert_eq!(key_bytes("up", None, false, false, false, true), Some(b"\x1bOA".to_vec()));
        assert_eq!(key_bytes("up", None, false, false, false, false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_bytes("a", Some("ă"), false, false, false, false), Some("ă".as_bytes().to_vec()));
        assert_eq!(key_bytes("shift", None, false, false, true, false), None);
    }

    #[test]
    fn palette() {
        assert_eq!(ansi_rgb(1, true), 0xcd3131);
        assert_eq!(ansi_rgb(3, false), 0x949800);
        assert_eq!(ansi_rgb(16, true), 0x000000);
        assert_eq!(ansi_rgb(231, true), 0xffffff);
        assert_eq!(ansi_rgb(232, true), 0x080808);
    }
}
