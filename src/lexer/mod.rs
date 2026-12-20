//! Lexer mirroring `general/lexer/`.

/// Token types mirroring `enum tracey_token_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenType {
    Eof,
    Identifier,
    Integer,
    Floating,
    String,
    KeywordInt,
    KeywordFloat,
    KeywordDouble,
    KeywordCase,
    KeywordDefault,
    KeywordReturn,
    KeywordVoid,
    KeywordBool,
    KeywordChar,
    KeywordTrue,
    KeywordTypedef,
    KeywordFalse,
    KeywordIf,
    KeywordElse,
    KeywordWhile,
    KeywordFor,
    KeywordBreak,
    KeywordContinue,
    KeywordDo,
    KeywordGoto,
    KeywordLong,
    KeywordShort,
    KeywordStruct,
    KeywordSwitch,
    KeywordSizeof,
    KeywordUnsigned,
    KeywordSigned,
    KeywordSizeT,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semicolon,
    Comma,
    Dot,
    Arrow,
    Assign,
    Plus,
    PlusPlus,
    Minus,
    MinusMinus,
    Star,
    Ampersand,
    Slash,
    Percent,
    Bang,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    EqualEqual,
    BangEqual,
    AmpAmp,
    PipePipe,
    Pipe,
    Caret,
    Tilde,
    LessLess,
    GreaterGreater,
    PlusEqual,
    MinusEqual,
    StarEqual,
    SlashEqual,
    PercentEqual,
    LessLessEqual,
    GreaterGreaterEqual,
    AmpersandEqual,
    PipeEqual,
    CaretEqual,
    Question,
    Colon,
    Char,
    Defined,
    Error,
}

/// Error kinds carried by [`TokenType::Error`] tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenError {
    None,
    InvalidCharacter,
    InvalidNumberSuffix,
    InvalidEscape,
    InvalidCharEscape,
    UnterminatedString,
    UnterminatedChar,
    UnterminatedComment,
}

impl TokenError {
    /// Human-readable message matching `tracey_token_error_string`.
    pub fn message(self) -> &'static str {
        match self {
            TokenError::None => "No error",
            TokenError::InvalidCharacter => "Invalid character in source",
            TokenError::InvalidNumberSuffix => "Invalid numeric literal suffix",
            TokenError::InvalidEscape => "Invalid escape sequence in string literal",
            TokenError::InvalidCharEscape => "Invalid escape sequence in character literal",
            TokenError::UnterminatedString => "Unterminated string literal",
            TokenError::UnterminatedChar => "Unterminated character literal",
            TokenError::UnterminatedComment => "Unterminated block comment",
        }
    }
}

/// A lexical token with owned lexeme bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenType,
    pub error: TokenError,
    pub lexeme: Vec<u8>,
    pub line: usize,
    pub column: usize,
}

impl Default for Token {
    fn default() -> Self {
        Token {
            kind: TokenType::Eof,
            error: TokenError::None,
            lexeme: Vec::new(),
            line: 1,
            column: 1,
        }
    }
}

/// Return a stable name for a token type, matching `tracey_token_type_string`.
pub fn token_type_string(kind: TokenType) -> &'static str {
    match kind {
        TokenType::Eof => "EOF",
        TokenType::Identifier => "IDENTIFIER",
        TokenType::Integer => "INTEGER",
        TokenType::Floating => "FLOATING",
        TokenType::String => "STRING",
        TokenType::KeywordInt => "KEYWORD_INT",
        TokenType::KeywordReturn => "KEYWORD_RETURN",
        TokenType::KeywordVoid => "KEYWORD_VOID",
        TokenType::KeywordBool => "KEYWORD_BOOL",
        TokenType::KeywordChar => "KEYWORD_CHAR",
        TokenType::KeywordFloat => "KEYWORD_FLOAT",
        TokenType::KeywordDouble => "KEYWORD_DOUBLE",
        TokenType::KeywordTrue => "KEYWORD_TRUE",
        TokenType::KeywordFalse => "KEYWORD_FALSE",
        TokenType::KeywordIf => "KEYWORD_IF",
        TokenType::KeywordElse => "KEYWORD_ELSE",
        TokenType::KeywordWhile => "KEYWORD_WHILE",
        TokenType::KeywordFor => "KEYWORD_FOR",
        TokenType::KeywordBreak => "KEYWORD_BREAK",
        TokenType::KeywordContinue => "KEYWORD_CONTINUE",
        TokenType::KeywordGoto => "KEYWORD_GOTO",
        TokenType::KeywordLong => "KEYWORD_LONG",
        TokenType::KeywordShort => "KEYWORD_SHORT",
        TokenType::KeywordUnsigned => "KEYWORD_UNSIGNED",
        TokenType::KeywordSigned => "KEYWORD_SIGNED",
        TokenType::KeywordSizeT => "KEYWORD_SIZE_T",
        TokenType::LParen => "LPAREN",
        TokenType::RParen => "RPAREN",
        TokenType::LBrace => "LBRACE",
        TokenType::RBrace => "RBRACE",
        TokenType::LBracket => "LBRACKET",
        TokenType::RBracket => "RBRACKET",
        TokenType::Semicolon => "SEMICOLON",
        TokenType::Comma => "COMMA",
        TokenType::Dot => "DOT",
        TokenType::Arrow => "ARROW",
        TokenType::Assign => "ASSIGN",
        TokenType::Plus => "PLUS",
        TokenType::Minus => "MINUS",
        TokenType::Star => "STAR",
        TokenType::Slash => "SLASH",
        TokenType::Percent => "PERCENT",
        TokenType::Bang => "BANG",
        TokenType::Less => "LESS",
        TokenType::Greater => "GREATER",
        TokenType::LessEqual => "LESS_EQUAL",
        TokenType::GreaterEqual => "GREATER_EQUAL",
        TokenType::EqualEqual => "EQUAL_EQUAL",
        TokenType::BangEqual => "BANG_EQUAL",
        TokenType::AmpAmp => "AMP_AMP",
        TokenType::Ampersand => "AMPERSAND",
        TokenType::PipePipe => "PIPE_PIPE",
        TokenType::Pipe => "PIPE",
        TokenType::Caret => "CARET",
        TokenType::Tilde => "TILDE",
        TokenType::LessLess => "LESS_LESS",
        TokenType::GreaterGreater => "GREATER_GREATER",
        TokenType::PlusEqual => "PLUS_EQUAL",
        TokenType::MinusEqual => "MINUS_EQUAL",
        TokenType::StarEqual => "STAR_EQUAL",
        TokenType::SlashEqual => "SLASH_EQUAL",
        TokenType::PercentEqual => "PERCENT_EQUAL",
        TokenType::LessLessEqual => "LESS_LESS_EQUAL",
        TokenType::GreaterGreaterEqual => "GREATER_GREATER_EQUAL",
        TokenType::AmpersandEqual => "AMPERSAND_EQUAL",
        TokenType::PipeEqual => "PIPE_EQUAL",
        TokenType::CaretEqual => "CARET_EQUAL",
        TokenType::Question => "QUESTION",
        TokenType::Colon => "COLON",
        TokenType::Char => "CHAR",
        TokenType::Defined => "DEFINED",
        TokenType::Error => "ERROR",
        _ => "UNKNOWN",
    }
}

/// Human-readable error message matching `tracey_token_error_string`.
pub fn token_error_string(error: TokenError) -> &'static str {
    error.message()
}

/// Report whether a token represents a lexer error.
pub fn token_is_error(token: &Token) -> bool {
    token.kind == TokenType::Error
}

/// Render a diagnostic for an error token, matching `tracey_token_print_error`.
pub fn token_print_error(token: &Token, path: Option<&str>) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let path = path.unwrap_or("<input>");
    out.extend_from_slice(b"Error: ");
    out.extend_from_slice(path.as_bytes());
    out.extend_from_slice(format!(":{}:{}: ", token.line, token.column).as_bytes());
    out.extend_from_slice(token.error.message().as_bytes());
    if !token.lexeme.is_empty() {
        out.extend_from_slice(b" near '");
        for &byte in &token.lexeme {
            match byte {
                b'\n' => out.extend_from_slice(b"\\n"),
                b'\t' => out.extend_from_slice(b"\\t"),
                b'\r' => out.extend_from_slice(b"\\r"),
                0x20..=0x7e => out.push(byte),
                _ => out.extend_from_slice(format!("\\x{byte:02X}").as_bytes()),
            }
        }
        out.push(b'\'');
    }
    out.push(b'\n');
    out
}

/// Render token debug information, matching `tracey_token_print_debug`.
pub fn token_print_debug(token: &Token) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(
        format!(
            "Token(type={}, line={}, column={}, lexeme=\"",
            token_type_string(token.kind),
            token.line,
            token.column
        )
        .as_bytes(),
    );
    out.extend_from_slice(&token.lexeme);
    out.extend_from_slice(b"\")\n");
    out
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_uppercase() || c == b'_'
}

fn is_ident_cont(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit()
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

fn is_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn is_valid_escape(c: u8) -> bool {
    matches!(c, b'n' | b't' | b'r' | b'\\' | b'"' | b'0' | b'\'')
}

fn check_keyword(text: &[u8]) -> TokenType {
    const KEYWORDS: &[(&[u8], TokenType)] = &[
        (b"bool", TokenType::KeywordBool),
        (b"break", TokenType::KeywordBreak),
        (b"case", TokenType::KeywordCase),
        (b"char", TokenType::KeywordChar),
        (b"continue", TokenType::KeywordContinue),
        (b"default", TokenType::KeywordDefault),
        (b"do", TokenType::KeywordDo),
        (b"double", TokenType::KeywordDouble),
        (b"else", TokenType::KeywordElse),
        (b"false", TokenType::KeywordFalse),
        (b"float", TokenType::KeywordFloat),
        (b"for", TokenType::KeywordFor),
        (b"goto", TokenType::KeywordGoto),
        (b"if", TokenType::KeywordIf),
        (b"int", TokenType::KeywordInt),
        (b"long", TokenType::KeywordLong),
        (b"return", TokenType::KeywordReturn),
        (b"short", TokenType::KeywordShort),
        (b"struct", TokenType::KeywordStruct),
        (b"switch", TokenType::KeywordSwitch),
        (b"signed", TokenType::KeywordSigned),
        (b"size_t", TokenType::KeywordSizeT),
        (b"sizeof", TokenType::KeywordSizeof),
        (b"true", TokenType::KeywordTrue),
        (b"typedef", TokenType::KeywordTypedef),
        (b"unsigned", TokenType::KeywordUnsigned),
        (b"void", TokenType::KeywordVoid),
        (b"while", TokenType::KeywordWhile),
    ];
    for (kw, kind) in KEYWORDS {
        if *kw == text {
            return *kind;
        }
    }
    TokenType::Identifier
}

fn is_int_suffix_text(text: &[u8]) -> bool {
    if text.is_empty() || text.len() >= 16 {
        return false;
    }
    let lowered: Vec<u8> = text
        .iter()
        .map(|c| {
            if c.is_ascii_uppercase() {
                c - b'A' + b'a'
            } else {
                *c
            }
        })
        .collect();
    matches!(
        lowered.as_slice(),
        b"u" | b"l" | b"ul" | b"lu" | b"ll" | b"ull" | b"llu"
    )
}

#[inline]
fn slice(s: &[u8], start: usize, end: usize) -> &[u8] {
    s.get(start..end).unwrap_or(&[])
}

#[inline]
fn byte_at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

/// A cursor position that can be restored with `Lexer::rewind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexerState {
    position: usize,
    line: usize,
    column: usize,
    has_peeked: bool,
}

/// Movable cursor over a source buffer with one-token lookahead.
#[derive(Debug, Clone)]
pub struct Lexer<'a> {
    content: &'a [u8],
    position: usize,
    line: usize,
    column: usize,
    peeked: Token,
    has_peeked: bool,
    error_seen: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(content: &'a [u8]) -> Self {
        Lexer {
            content,
            position: 0,
            line: 1,
            column: 1,
            peeked: Token::default(),
            has_peeked: false,
            error_seen: false,
        }
    }

    /// Captures the cursor so speculative scanning can be undone.
    pub fn state(&self) -> LexerState {
        LexerState {
            position: self.position,
            line: self.line,
            column: self.column,
            has_peeked: self.has_peeked,
        }
    }

    /// Restores a cursor captured with `Lexer::state`.
    ///
    /// The peek slot is dropped rather than restored: its token is rescanned
    /// from `state.position`, which yields the same token with the same span.
    pub fn rewind(&mut self, state: LexerState) {
        self.position = state.position;
        self.line = state.line;
        self.column = state.column;
        self.peeked = Token::default();
        self.has_peeked = false;
    }

    pub fn is_at_end(&self) -> bool {
        self.position >= self.content.len()
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn line(&self) -> usize {
        self.line
    }

    pub fn column(&self) -> usize {
        self.column
    }

    pub fn had_error(&self) -> bool {
        self.error_seen
    }

    fn current(&self) -> u8 {
        byte_at(self.content, self.position)
    }

    fn current_next(&self) -> u8 {
        byte_at(self.content, self.position.saturating_add(1))
    }

    fn advance(&mut self) -> u8 {
        if self.is_at_end() {
            return 0;
        }
        let c = self.current();
        self.position += 1;
        if c == b'\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        c
    }

    fn match_byte(&mut self, expected: u8) -> bool {
        if self.is_at_end() {
            return false;
        }
        if self.current() != expected {
            return false;
        }
        self.advance();
        true
    }

    /// Consume and return the next token.
    pub fn next_token(&mut self) -> Token {
        if self.has_peeked {
            self.has_peeked = false;
            return self.peeked.clone();
        }
        self.scan_token()
    }

    /// Return the next token without consuming it.
    pub fn peek_token(&mut self) -> &Token {
        if !self.has_peeked {
            self.peeked = self.scan_token();
            self.has_peeked = true;
        }
        &self.peeked
    }

    fn make_token(
        &self,
        kind: TokenType,
        start_pos: usize,
        length: usize,
        line: usize,
        column: usize,
    ) -> Token {
        Token {
            kind,
            error: TokenError::None,
            lexeme: slice(self.content, start_pos, start_pos.saturating_add(length)).to_vec(),
            line,
            column,
        }
    }

    fn make_error_token(
        &mut self,
        error: TokenError,
        start_pos: usize,
        length: usize,
        line: usize,
        column: usize,
    ) -> Token {
        self.error_seen = true;
        let mut token = self.make_token(TokenType::Error, start_pos, length, line, column);
        token.error = error;
        token
    }

    fn skip_whitespace(&mut self) {
        while !self.is_at_end() && is_whitespace(self.current()) {
            self.advance();
        }
    }

    fn skip_line_comment(&mut self) {
        self.advance();
        self.advance();
        while !self.is_at_end() && self.current() != b'\n' {
            self.advance();
        }
    }

    fn skip_block_comment(&mut self) -> bool {
        self.advance();
        self.advance();
        while !self.is_at_end() {
            if self.current() == b'*' && self.current_next() == b'/' {
                self.advance();
                self.advance();
                return true;
            }
            self.advance();
        }
        false
    }

    fn scan_identifier(
        &mut self,
        start_pos: usize,
        start_line: usize,
        start_column: usize,
    ) -> Token {
        while !self.is_at_end() && is_ident_cont(self.current()) {
            self.advance();
        }
        let length = self.position - start_pos;
        let kind = check_keyword(slice(
            self.content,
            start_pos,
            start_pos.saturating_add(length),
        ));
        self.make_token(kind, start_pos, length, start_line, start_column)
    }

    fn scan_number(&mut self, start_pos: usize, start_line: usize, start_column: usize) -> Token {
        let mut is_float = false;
        let mut is_hex = false;
        let mut is_bin = false;

        if !self.is_at_end() {
            let next = self.current();
            if next == b'x' || next == b'X' {
                is_hex = true;
                self.advance();
            } else if next == b'b' || next == b'B' {
                is_bin = true;
                self.advance();
            }
        }

        while !self.is_at_end() {
            let c = self.current();
            let mut digit = is_digit(c);
            if is_hex {
                digit = digit || (b'a'..=b'f').contains(&c) || (b'A'..=b'F').contains(&c);
            } else if is_bin {
                digit = c == b'0' || c == b'1';
            }
            if !digit {
                break;
            }
            self.advance();
        }

        if !self.is_at_end() && self.current() == b'.' {
            is_float = true;
            self.advance();
            while !self.is_at_end() && is_digit(self.current()) {
                self.advance();
            }
        }

        if !self.is_at_end() && (self.current() == b'e' || self.current() == b'E') {
            is_float = true;
            self.advance();
            if !self.is_at_end() && (self.current() == b'+' || self.current() == b'-') {
                self.advance();
            }
            while !self.is_at_end() && is_digit(self.current()) {
                self.advance();
            }
        }

        if !self.is_at_end() && (self.current() == b'f' || self.current() == b'F') {
            is_float = true;
            self.advance();
        }

        if !is_float && !self.is_at_end() {
            let c = self.current();
            if c == b'u' || c == b'U' || c == b'l' || c == b'L' {
                let suffix_start = self.position;
                while !self.is_at_end() {
                    let cc = self.current();
                    if cc == b'u' || cc == b'U' || cc == b'l' || cc == b'L' {
                        self.advance();
                    } else {
                        break;
                    }
                }
                let suffix = slice(self.content, suffix_start, self.position);
                if !is_int_suffix_text(suffix)
                    || (!self.is_at_end() && is_ident_cont(self.current()))
                {
                    while !self.is_at_end() && is_ident_cont(self.current()) {
                        self.advance();
                    }
                    return self.make_error_token(
                        TokenError::InvalidNumberSuffix,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
            }
        }

        if !self.is_at_end() && is_ident_start(self.current()) {
            while !self.is_at_end() && is_ident_cont(self.current()) {
                self.advance();
            }
            return self.make_error_token(
                TokenError::InvalidNumberSuffix,
                start_pos,
                self.position - start_pos,
                start_line,
                start_column,
            );
        }

        let length = self.position - start_pos;
        self.make_token(
            if is_float {
                TokenType::Floating
            } else {
                TokenType::Integer
            },
            start_pos,
            length,
            start_line,
            start_column,
        )
    }

    fn scan_string(&mut self, start_pos: usize, start_line: usize, start_column: usize) -> Token {
        let mut bad_escape_pos = 0usize;
        let mut bad_escape_line = 0usize;
        let mut bad_escape_column = 0usize;
        let mut has_bad_escape = false;

        while !self.is_at_end() {
            let c = self.current();

            if c == b'"' {
                self.advance();
                if has_bad_escape {
                    return self.make_error_token(
                        TokenError::InvalidEscape,
                        bad_escape_pos,
                        2,
                        bad_escape_line,
                        bad_escape_column,
                    );
                }
                return self.make_token(
                    TokenType::String,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                );
            }

            if c == b'\n' {
                break;
            }

            if c == b'\\' {
                let escape_pos = self.position;
                let escape_line = self.line;
                let escape_column = self.column;
                self.advance();
                if self.is_at_end() || self.current() == b'\n' {
                    break;
                }
                if !has_bad_escape && !is_valid_escape(self.current()) {
                    has_bad_escape = true;
                    bad_escape_pos = escape_pos;
                    bad_escape_line = escape_line;
                    bad_escape_column = escape_column;
                }
                self.advance();
                continue;
            }

            self.advance();
        }

        self.make_error_token(
            TokenError::UnterminatedString,
            start_pos,
            self.position - start_pos,
            start_line,
            start_column,
        )
    }

    fn scan_char(&mut self, start_pos: usize, start_line: usize, start_column: usize) -> Token {
        let mut bad_escape_pos = 0usize;
        let mut bad_escape_line = 0usize;
        let mut bad_escape_column = 0usize;
        let mut has_bad_escape = false;

        while !self.is_at_end() {
            let c = self.current();

            if c == b'\'' {
                self.advance();
                if has_bad_escape {
                    return self.make_error_token(
                        TokenError::InvalidCharEscape,
                        bad_escape_pos,
                        2,
                        bad_escape_line,
                        bad_escape_column,
                    );
                }
                return self.make_token(
                    TokenType::Char,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                );
            }

            if c == b'\n' {
                break;
            }

            if c == b'\\' {
                let escape_pos = self.position;
                let escape_line = self.line;
                let escape_column = self.column;
                self.advance();
                if self.is_at_end() || self.current() == b'\n' {
                    break;
                }
                if !has_bad_escape && !is_valid_escape(self.current()) {
                    has_bad_escape = true;
                    bad_escape_pos = escape_pos;
                    bad_escape_line = escape_line;
                    bad_escape_column = escape_column;
                }
                self.advance();
                continue;
            }

            self.advance();
        }

        self.make_error_token(
            TokenError::UnterminatedChar,
            start_pos,
            self.position - start_pos,
            start_line,
            start_column,
        )
    }

    fn scan_token(&mut self) -> Token {
        loop {
            self.skip_whitespace();
            if self.is_at_end() {
                break;
            }

            if self.current() == b'/' && self.current_next() == b'/' {
                self.skip_line_comment();
                continue;
            }
            if self.current() == b'/' && self.current_next() == b'*' {
                let comment_pos = self.position;
                let comment_line = self.line;
                let comment_column = self.column;
                if !self.skip_block_comment() {
                    return self.make_error_token(
                        TokenError::UnterminatedComment,
                        comment_pos,
                        self.position - comment_pos,
                        comment_line,
                        comment_column,
                    );
                }
                continue;
            }
            break;
        }

        let start_pos = self.position;
        let start_line = self.line;
        let start_column = self.column;

        if self.is_at_end() {
            return self.make_token(TokenType::Eof, start_pos, 0, start_line, start_column);
        }

        let c = self.advance();

        match c {
            b'(' => self.make_token(TokenType::LParen, start_pos, 1, start_line, start_column),
            b')' => self.make_token(TokenType::RParen, start_pos, 1, start_line, start_column),
            b'{' => self.make_token(TokenType::LBrace, start_pos, 1, start_line, start_column),
            b'}' => self.make_token(TokenType::RBrace, start_pos, 1, start_line, start_column),
            b'[' => self.make_token(TokenType::LBracket, start_pos, 1, start_line, start_column),
            b']' => self.make_token(TokenType::RBracket, start_pos, 1, start_line, start_column),
            b';' => self.make_token(TokenType::Semicolon, start_pos, 1, start_line, start_column),
            b',' => self.make_token(TokenType::Comma, start_pos, 1, start_line, start_column),
            b'.' => self.make_token(TokenType::Dot, start_pos, 1, start_line, start_column),
            b'+' => {
                if self.match_byte(b'+') {
                    return self.make_token(
                        TokenType::PlusPlus,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                let kind = if self.match_byte(b'=') {
                    TokenType::PlusEqual
                } else {
                    TokenType::Plus
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'-' => {
                if self.match_byte(b'>') {
                    return self.make_token(
                        TokenType::Arrow,
                        start_pos,
                        2,
                        start_line,
                        start_column,
                    );
                }
                if self.match_byte(b'-') {
                    return self.make_token(
                        TokenType::MinusMinus,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                let kind = if self.match_byte(b'=') {
                    TokenType::MinusEqual
                } else {
                    TokenType::Minus
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'*' => {
                let kind = if self.match_byte(b'=') {
                    TokenType::StarEqual
                } else {
                    TokenType::Star
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'%' => {
                let kind = if self.match_byte(b'=') {
                    TokenType::PercentEqual
                } else {
                    TokenType::Percent
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'/' => {
                let kind = if self.match_byte(b'=') {
                    TokenType::SlashEqual
                } else {
                    TokenType::Slash
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'=' => {
                let kind = if self.match_byte(b'=') {
                    TokenType::EqualEqual
                } else {
                    TokenType::Assign
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'!' => {
                let kind = if self.match_byte(b'=') {
                    TokenType::BangEqual
                } else {
                    TokenType::Bang
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'<' => {
                if self.match_byte(b'<') {
                    if self.match_byte(b'=') {
                        return self.make_token(
                            TokenType::LessLessEqual,
                            start_pos,
                            self.position - start_pos,
                            start_line,
                            start_column,
                        );
                    }
                    return self.make_token(
                        TokenType::LessLess,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                let kind = if self.match_byte(b'=') {
                    TokenType::LessEqual
                } else {
                    TokenType::Less
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'>' => {
                if self.match_byte(b'>') {
                    if self.match_byte(b'=') {
                        return self.make_token(
                            TokenType::GreaterGreaterEqual,
                            start_pos,
                            self.position - start_pos,
                            start_line,
                            start_column,
                        );
                    }
                    return self.make_token(
                        TokenType::GreaterGreater,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                let kind = if self.match_byte(b'=') {
                    TokenType::GreaterEqual
                } else {
                    TokenType::Greater
                };
                self.make_token(
                    kind,
                    start_pos,
                    self.position - start_pos,
                    start_line,
                    start_column,
                )
            }
            b'&' => {
                if self.match_byte(b'&') {
                    return self.make_token(
                        TokenType::AmpAmp,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                if self.match_byte(b'=') {
                    return self.make_token(
                        TokenType::AmpersandEqual,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                self.make_token(TokenType::Ampersand, start_pos, 1, start_line, start_column)
            }
            b'|' => {
                if self.match_byte(b'|') {
                    return self.make_token(
                        TokenType::PipePipe,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                if self.match_byte(b'=') {
                    return self.make_token(
                        TokenType::PipeEqual,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                self.make_token(TokenType::Pipe, start_pos, 1, start_line, start_column)
            }
            b'^' => {
                if self.match_byte(b'=') {
                    return self.make_token(
                        TokenType::CaretEqual,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    );
                }
                self.make_token(TokenType::Caret, start_pos, 1, start_line, start_column)
            }
            b'~' => self.make_token(TokenType::Tilde, start_pos, 1, start_line, start_column),
            b'?' => self.make_token(TokenType::Question, start_pos, 1, start_line, start_column),
            b':' => self.make_token(TokenType::Colon, start_pos, 1, start_line, start_column),
            b'\'' => self.scan_char(start_pos, start_line, start_column),
            b'"' => self.scan_string(start_pos, start_line, start_column),
            _ => {
                if is_digit(c) {
                    self.scan_number(start_pos, start_line, start_column)
                } else if is_ident_start(c) {
                    self.scan_identifier(start_pos, start_line, start_column)
                } else {
                    self.make_error_token(
                        TokenError::InvalidCharacter,
                        start_pos,
                        self.position - start_pos,
                        start_line,
                        start_column,
                    )
                }
            }
        }
    }
}
