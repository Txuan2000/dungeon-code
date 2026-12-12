//! Syntax highlighter using Tree-sitter language detection.

use crate::buffer::{Offset, RopeBuffer};

/// Language identifier for syntax highlighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LanguageId {
    /// Plain text, no highlighting
    Plain,
    /// Rust programming language
    Rust,
    /// TypeScript/JavaScript
    TypeScript,
    /// JSON
    Json,
    /// Markdown
    Markdown,
    /// Unknown/custom language
    Custom(&'static str),
}

impl Default for LanguageId {
    fn default() -> Self {
        Self::Plain
    }
}

impl std::fmt::Display for LanguageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LanguageId::Plain => write!(f, "plaintext"),
            LanguageId::Rust => write!(f, "rust"),
            LanguageId::TypeScript => write!(f, "typescript"),
            LanguageId::Json => write!(f, "json"),
            LanguageId::Markdown => write!(f, "markdown"),
            LanguageId::Custom(s) => write!(f, "{}", s),
        }
    }
}

/// Loại mã thông báo ngữ pháp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenType {
    /// Từ khóa ngôn ngữ (fn, let, function, const, ...).
    Keyword,
    /// Chuỗi ký tự ("...", '...', `...`).
    String,
    /// Bình luận (//, /* */, #).
    Comment,
    /// Hàm / phương thức (đã theo sau bởi `(`).
    Function,
    /// Kiểu dữ liệu (viết hoa đầu, i32, String, interface, ...).
    Type,
    /// Số nguyên / số thực.
    Number,
    /// Toán tử (+, -, ==, =>, ->, ...).
    Operator,
    /// Dấu câu (( ) [ ] { } , . ; : ?).
    Punctuation,
    /// Biến / định danh thông thường.
    Variable,
    /// Thuộc tính / chú thích (#[...], @dec, ...).
    Attribute,
}

/// Một đoạn văn bản được tô màu, không chồng lấn, đúng byte offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    /// Vị trí bắt đầu (byte offset, bao gồm ký tự này).
    pub start: Offset,
    /// Vị trí kết thúc (byte offset, chưa bao gồm ký tự này).
    pub end: Offset,
    /// Loại mã thông báo.
    pub token_type: TokenType,
}

/// Syntax highlighter that extracts language from file context.
pub struct Highlighter {
    /// Current language being highlighted.
    language: LanguageId,
    /// Whether to enable incremental parsing.
    incremental: bool,
}

impl Highlighter {
    /// Create a new syntax highlighter for the given language.
    pub fn new(language: LanguageId) -> Self {
        Self {
            language,
            incremental: true,
        }
    }

    /// Detect language from file extension.
    pub fn from_extension(ext: &str) -> LanguageId {
        match ext {
            "rs" => LanguageId::Rust,
            "ts" | "tsx" | "js" | "jsx" => LanguageId::TypeScript,
            "json" => LanguageId::Json,
            "md" => LanguageId::Markdown,
            _ => LanguageId::Plain,
        }
    }

    /// Set the language to highlight.
    pub fn set_language(&mut self, lang: LanguageId) {
        self.language = lang;
    }

    /// Get the current language.
    pub fn language(&self) -> LanguageId {
        self.language
    }

    /// Highlight content and return non-overlapping spans with correct byte offsets.
    pub fn highlight_spans(&self, content: &str) -> Vec<HighlightSpan> {
        let mut spans = Vec::new();
        let mut i = 0usize;
        let bytes = content.as_bytes();
        while i < bytes.len() {
            // Bỏ qua ký tự non-ASCII (đừng chia hai byte của cùng một char).
            if !bytes[i].is_ascii() {
                i += 1;
                continue;
            }
            if let Some((end, tt)) = Self::scan_token(content, i, self.language) {
                spans.push(HighlightSpan {
                    start: Offset(i),
                    end: Offset(end),
                    token_type: tt,
                });
                i = end;
            } else {
                i += 1;
            }
        }
        spans
    }

    /// Enable or disable incremental parsing.
    pub fn set_incremental(&mut self, incremental: bool) {
        self.incremental = incremental;
    }

    /// Quét một mã thông báo bắt đầu tại byte `i`, trả về (end_exclusive, token_type).
    fn scan_token(content: &str, i: usize, language: LanguageId) -> Option<(usize, TokenType)> {
        let bytes = content.as_bytes();
        let ch = bytes[i] as char;

        // Comment: // đến hết dòng
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            let end = content[i..].find('\n').map_or(content.len(), |n| i + n);
            return Some((end, TokenType::Comment));
        }
        // Comment: /* ... */
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            let end = content[i..].find("*/").map_or(content.len(), |n| i + n + 2);
            return Some((end, TokenType::Comment));
        }
        // Attribute: #[...]  hoặc  Comment: # đến hết dòng
        if ch == '#' {
            if i + 1 < bytes.len() && (bytes[i + 1] == b'[' || bytes[i + 1] == b'!') {
                let end = content[i..].find(']').map_or(content.len(), |n| i + n + 1);
                return Some((end, TokenType::Attribute));
            }
            let end = content[i..].find('\n').map_or(content.len(), |n| i + n);
            return Some((end, TokenType::Comment));
        }
        // Chuỗi: "..." với escape \"
        if ch == '"' {
            return Some((scan_string_end(content, i, b'"'), TokenType::String));
        }
        // Chuỗi ký tự: '...'  hoặc  chuỗi `...`
        if ch == '\'' {
            return Some((scan_string_end(content, i, b'\''), TokenType::String));
        }
        if ch == '`' {
            let end = content[i + 1..].find('`').map_or(content.len(), |n| i + 1 + n + 1);
            return Some((end, TokenType::String));
        }
        // Số: chữ số, hoặc .chữ số, hoặc 0x/0b
        if ch.is_ascii_digit() || (ch == '.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit()) {
            return Some((scan_number_end(content, i), TokenType::Number));
        }
        // Định danh / từ khóa
        if ch.is_ascii_alphabetic() || ch == '_' {
            let end = scan_identifier_end(content, i);
            let word = &content[i..end];
            if Self::is_type_keyword(word, language) {
                return Some((end, TokenType::Type));
            }
            if Self::is_keyword(word, language) {
                return Some((end, TokenType::Keyword));
            }
            // Theo sau bởi '(' => hàm
            let followed_by_paren = content[end..].chars().next() == Some('(');
            if followed_by_paren {
                return Some((end, TokenType::Function));
            }
            // Viết hoa đầu => kiểu
            if ch.is_ascii_uppercase() {
                return Some((end, TokenType::Type));
            }
            return Some((end, TokenType::Variable));
        }
        // Toán tử nhiều ký tự (ưu tiên dài trước)
        if let Some((end, tt)) = scan_operator(content, i) {
            return Some((end, tt));
        }
        // Dấu câu một ký tự
        if Self::is_punctuation(ch) {
            return Some((i + 1, TokenType::Punctuation));
        }
        None
    }

    /// Kiểm tra dấu câu một ký tự.
    fn is_punctuation(ch: char) -> bool {
        matches!(ch, '(' | ')' | '[' | ']' | '{' | '}' | ',' | '.' | ';' | ':')
    }

    /// Kiểm tra từ khóa theo ngôn ngữ.
    fn is_keyword(word: &str, language: LanguageId) -> bool {
        let keywords = match language {
            LanguageId::Rust => &Self::RUST_KEYWORDS,
            LanguageId::TypeScript => &Self::TS_KEYWORDS,
            LanguageId::Json => &Self::JSON_KEYWORDS,
            LanguageId::Markdown => &Self::MARKDOWN_KEYWORDS,
            LanguageId::Plain | LanguageId::Custom(_) => &Self::MARKDOWN_KEYWORDS,
        };
        keywords.contains(&word)
    }

    /// Kiểm tra từ khóa kiểu dữ liệu (TypeScript: number, string, boolean, ...).
    fn is_type_keyword(word: &str, language: LanguageId) -> bool {
        matches!(language, LanguageId::TypeScript) && Self::TS_TYPE_KEYWORDS.contains(&word)
    }

    const RUST_KEYWORDS: &[&str] = &[
        "fn", "let", "mut", "const", "static", "struct", "enum", "trait", "impl", "use",
        "mod", "pub", "crate", "self", "super", "match", "if", "else", "loop", "while",
        "for", "in", "break", "continue", "return", "where", "as", "dyn", "move", "ref",
        "async", "await", "Box", "Vec", "String", "Option", "Result", "Some", "None",
        "true", "false", "i32", "u32", "i64", "u64", "f32", "f64", "bool", "char",
        "str", "usize", "isize",
    ];

    const TS_KEYWORDS: &[&str] = &[
        "function", "let", "const", "var", "class", "interface", "type", "enum",
        "import", "export", "from", "as", "default", "return", "if", "else", "for",
        "while", "do", "switch", "case", "break", "continue", "try", "catch", "throw",
        "new", "delete", "typeof", "instanceof", "async", "await", "yield", "extends",
        "implements", "public", "private", "protected", "static", "get", "set",
        "true", "false", "null", "undefined", "number", "string", "boolean",
        "any", "void", "never", "object",
    ];

    const JSON_KEYWORDS: &[&str] = &["true", "false", "null"];

    const MARKDOWN_KEYWORDS: &[&str] = &[];

    const TS_TYPE_KEYWORDS: &[&str] = &[
        "number", "string", "boolean", "any", "void", "never", "object", "unknown",
    ];
}

impl Default for Highlighter {
    fn default() -> Self {
        Self::new(LanguageId::Plain)
    }
}

/// Tìm kết thúc chuỗi có dấu ngoặc kép `quote` (bắt đầu tại i), xử lý escape \.
fn scan_string_end(content: &str, i: usize, quote: u8) -> usize {
    let bytes = content.as_bytes();
    let mut j = i + 1;
    while j < bytes.len() {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
            continue;
        }
        if bytes[j] == quote {
            return j + 1;
        }
        j += 1;
    }
    content.len()
}

/// Tìm kết thúc số (chữ số, dấu chấm, x/b cho hex/bin).
fn scan_number_end(content: &str, i: usize) -> usize {
    let bytes = content.as_bytes();
    let mut j = i;
    if j + 1 < bytes.len() && bytes[j] == b'0' && (bytes[j + 1] == b'x' || bytes[j + 1] == b'b') {
        j += 2;
        while j < bytes.len() && (bytes[j].is_ascii_alphanumeric()) {
            j += 1;
        }
        return j;
    }
    while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
        j += 1;
    }
    j
}

/// Tìm kết thúc định danh (chữ cái, số, gạch dưới).
fn scan_identifier_end(content: &str, i: usize) -> usize {
    let bytes = content.as_bytes();
    let mut j = i;
    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
        j += 1;
    }
    j
}

/// Quét toán tử nhiều ký tự, trả về None nếu không phải toán tử.
fn scan_operator(content: &str, i: usize) -> Option<(usize, TokenType)> {
    let bytes = content.as_bytes();
    // 2 ký tự trước (dài trước) — chỉ khi cả 2 byte đều ASCII
    if i + 2 <= bytes.len() && bytes[i].is_ascii() && bytes[i + 1].is_ascii() {
        let two = &content[i..i + 2];
        if matches!(
            two,
            "==" | "!=" | "<=" | ">=" | "=>" | "->" | "&&" | "||" | "++" | "--"
                | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<"
                | ">>" | "::" | ".."
        ) {
            return Some((i + 2, TokenType::Operator));
        }
    }
    // 1 ký tự toán tử
    let ch = bytes[i] as char;
    match ch {
        '+' | '-' | '*' | '/' | '%' | '=' | '<' | '>' | '!' | '&' | '|' | '^'
        | '~' | '?' | ':' | '@' | '$' => Some((i + 1, TokenType::Operator)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_highlighter_new() {
        let hl = Highlighter::new(LanguageId::Rust);
        assert_eq!(hl.language(), LanguageId::Rust);
    }

    #[test]
    fn test_language_from_extension() {
        assert_eq!(Highlighter::from_extension("rs"), LanguageId::Rust);
        assert_eq!(Highlighter::from_extension("ts"), LanguageId::TypeScript);
        assert_eq!(Highlighter::from_extension("json"), LanguageId::Json);
        assert_eq!(Highlighter::from_extension("md"), LanguageId::Markdown);
        assert_eq!(Highlighter::from_extension("unknown"), LanguageId::Plain);
    }

    /// Helper: kiểm tra spans không chồng lấn, offset đúng order, cùng content.
    fn assert_spans_valid(content: &str, spans: &[HighlightSpan]) {
        let mut prev_end = 0usize;
        for span in spans {
            assert!(
                span.start.0 >= prev_end,
                "span overlap or out of order: {:?}",
                span
            );
            assert!(span.end.0 > span.start.0, "empty span: {:?}", span);
            assert!(span.end.0 <= content.len(), "span beyond content: {:?}", span);
            prev_end = span.end.0;
        }
    }

    #[test]
    fn test_rust_spans_non_overlapping_and_offsets() {
        let content = r#"fn main() {
    let x: i32 = 42;
    // comment
    println!("hello");
}"#;
        let hl = Highlighter::new(LanguageId::Rust);
        let spans = hl.highlight_spans(content);
        assert_spans_valid(content, &spans);
        // Có ít nhất một Keyword (fn), một Function (main), một Number (42), một String ("hello")
        let types: Vec<TokenType> = spans.iter().map(|s| s.token_type).collect();
        assert!(types.contains(&TokenType::Keyword), "expected Keyword, got {:?}", types);
        assert!(types.contains(&TokenType::Function), "expected Function, got {:?}", types);
        assert!(types.contains(&TokenType::Number), "expected Number, got {:?}", types);
        assert!(types.contains(&TokenType::String), "expected String, got {:?}", types);
        // fn ở đầu
        assert_eq!(spans[0].start, Offset(0));
        assert_eq!(spans[0].token_type, TokenType::Keyword);
        assert_eq!(&content[spans[0].start.0..spans[0].end.0], "fn");
    }

    #[test]
    fn test_typescript_spans() {
        let content = "function add(a: number, b: number): number { return a + 42; }";
        let hl = Highlighter::new(LanguageId::TypeScript);
        let spans = hl.highlight_spans(content);
        assert_spans_valid(content, &spans);
        let types: Vec<TokenType> = spans.iter().map(|s| s.token_type).collect();
        assert!(types.contains(&TokenType::Keyword), "expected Keyword, got {:?}", types);
        assert!(types.contains(&TokenType::Function), "expected Function, got {:?}", types);
        assert!(types.contains(&TokenType::Type), "expected Type, got {:?}", types);
        assert!(types.contains(&TokenType::Number), "expected Number, got {:?}", types);
        assert!(types.contains(&TokenType::Operator), "expected Operator, got {:?}", types);
        assert!(types.contains(&TokenType::Punctuation), "expected Punctuation, got {:?}", types);
    }

    #[test]
    fn test_json_spans() {
        let content = r#"{"name": "dng", "age": 7, "active": true}"#;
        let hl = Highlighter::new(LanguageId::Json);
        let spans = hl.highlight_spans(content);
        assert_spans_valid(content, &spans);
        let types: Vec<TokenType> = spans.iter().map(|s| s.token_type).collect();
        assert!(types.contains(&TokenType::String), "expected String, got {:?}", types);
        assert!(types.contains(&TokenType::Number), "expected Number, got {:?}", types);
        assert!(types.contains(&TokenType::Keyword), "expected Keyword (true), got {:?}", types);
        assert!(types.contains(&TokenType::Punctuation), "expected Punctuation, got {:?}", types);
    }

    #[test]
    fn test_markdown_spans() {
        let content = "# Tiêu đề\n\nChữ **in đậm** và `code` inline.";
        let hl = Highlighter::new(LanguageId::Markdown);
        let spans = hl.highlight_spans(content);
        assert_spans_valid(content, &spans);
        let types: Vec<TokenType> = spans.iter().map(|s| s.token_type).collect();
        assert!(
            types.contains(&TokenType::Comment),
            "expected Comment (# header), got {:?}",
            types
        );
        assert!(types.contains(&TokenType::String), "expected String (`code`), got {:?}", types);
    }

    #[test]
    fn test_span_byte_offsets_correct() {
        let content = "let x = 1 + 2;";
        let hl = Highlighter::new(LanguageId::Rust);
        let spans = hl.highlight_spans(content);
        // Mỗi span phải khớp với content tại vị trí đó
        for span in &spans {
            let slice = &content[span.start.0..span.end.0];
            match span.token_type {
                TokenType::Keyword => assert_eq!(slice, "let"),
                TokenType::Number => {
                    assert!(slice.parse::<i32>().is_ok(), "number slice not numeric: {}", slice)
                }
                TokenType::Operator => assert!(matches!(slice, "+" | "=")),
                TokenType::Punctuation => assert!(matches!(slice, ";")),
                _ => {}
            }
        }
    }

    #[test]
    fn test_no_overlap_across_languages() {
        let cases = [
            (LanguageId::Rust, "fn foo(x: i32) -> i32 { x }"),
            (LanguageId::TypeScript, "const f = (a: number) => a + 1;"),
            (LanguageId::Json, "{\"k\": [1, 2, null]}"),
            (LanguageId::Markdown, "# H1\n\n- item\n\n`code`"),
        ];
        for (lang, content) in cases {
            let hl = Highlighter::new(lang);
            let spans = hl.highlight_spans(content);
            assert_spans_valid(content, &spans);
            // Mỗi span phải nằm trong content
            for span in &spans {
                assert!(span.end.0 <= content.len());
            }
        }
    }
}
