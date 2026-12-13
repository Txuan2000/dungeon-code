//! Parse "Go to Line" inputs (e.g. "12", "12:5", ":12", "12,5", " 12 ", "150").

/// Parse go-to-line input string into (line, col) 1-based, clamped to line_count and min 1.
pub fn parse_goto(input: &str, line_count: usize) -> Option<(usize, usize)> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }

    // Handle leading colon: ":12" -> "12"
    let s = if let Some(stripped) = s.strip_prefix(':') {
        stripped.trim()
    } else {
        s
    };
    if s.is_empty() {
        return None;
    }

    // Check for separators ':' or ','
    let mut parts = s.split(|c| c == ':' || c == ',');
    let first = parts.next()?;
    let second = parts.next();
    if parts.next().is_some() {
        // More than one separator
        return None;
    }

    let line_str = first.trim();
    if line_str.is_empty() {
        return None;
    }
    let line_val: usize = line_str.parse().ok()?;
    if line_val == 0 {
        return None;
    }

    let col_val = if let Some(sec) = second {
        let col_str = sec.trim();
        if col_str.is_empty() {
            return None;
        }
        let c: usize = col_str.parse().ok()?;
        if c == 0 {
            return None;
        }
        c
    } else {
        1
    };

    let final_line = if line_val > line_count {
        if line_count == 0 { 1 } else { line_count }
    } else {
        line_val
    };

    Some((final_line, col_val))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_goto() {
        let lc = 100;
        assert_eq!(parse_goto("12", lc), Some((12, 1)));
        assert_eq!(parse_goto("12:5", lc), Some((12, 5)));
        assert_eq!(parse_goto(":12", lc), Some((12, 1)));
        assert_eq!(parse_goto("12,5", lc), Some((12, 5)));
        assert_eq!(parse_goto(" 12 ", lc), Some((12, 1)));
        assert_eq!(parse_goto("150", lc), Some((100, 1)));

        // Additional edge cases
        assert_eq!(parse_goto("", lc), None);
        assert_eq!(parse_goto("abc", lc), None);
        assert_eq!(parse_goto("0", lc), None);
        assert_eq!(parse_goto("12:0", lc), None);
        assert_eq!(parse_goto("12:5:1", lc), None);
        assert_eq!(parse_goto(":", lc), None);
    }
}
