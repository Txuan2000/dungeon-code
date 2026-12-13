//! Save hooks for trimming trailing whitespace and ensuring final newline.

/// Prepares text for saving based on settings.
pub fn prepare_for_save(text: &str, trim_trailing: bool, final_newline: bool) -> String {
    if text.is_empty() {
        return String::new();
    }

    if !trim_trailing && !final_newline {
        return text.to_string();
    }

    let is_crlf = text.contains("\r\n");
    let newline = if is_crlf { "\r\n" } else { "\n" };

    // Split lines preserving line content.
    // We can split by \r\n or \n.
    let lines: Vec<&str> = if is_crlf {
        text.split("\r\n").collect()
    } else {
        text.split('\n').collect()
    };

    // Process lines
    let mut processed_lines: Vec<String> = Vec::with_capacity(lines.len());
    for line in lines {
        let trimmed = if trim_trailing {
            line.trim_end_matches(|c| c == ' ' || c == '\t')
        } else {
            line
        };
        processed_lines.push(trimmed.to_string());
    }

    // If final_newline is true, remove any trailing empty lines if we want to normalize,
    // or rather, standard editor save ensures text ends with exactly one newline.
    // Let's remove trailing empty lines if final_newline is requested, then append one newline.
    if final_newline {
        while let Some(last) = processed_lines.last() {
            if last.is_empty() {
                processed_lines.pop();
            } else {
                break;
            }
        }
        let mut result = processed_lines.join(newline);
        result.push_str(newline);
        result
    } else {
        processed_lines.join(newline)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_changes() {
        let text = "line1   \nline2\n";
        let res = prepare_for_save(text, false, false);
        assert_eq!(res, text);
    }

    #[test]
    fn test_empty_file() {
        let text = "";
        let res = prepare_for_save(text, true, true);
        assert_eq!(res, "");
    }

    #[test]
    fn test_lf_trim_and_newline() {
        let text = "hello   \t\nworld  \n\n\n";
        let res = prepare_for_save(text, true, true);
        assert_eq!(res, "hello\nworld\n");
    }

    #[test]
    fn test_crlf_trim_and_newline() {
        let text = "hello   \r\nworld  \r\n\r\n";
        let res = prepare_for_save(text, true, true);
        assert_eq!(res, "hello\r\nworld\r\n");
    }

    #[test]
    fn test_no_final_newline() {
        let text = "hello   \nworld  ";
        let res = prepare_for_save(text, true, false);
        assert_eq!(res, "hello\nworld");
    }
}
