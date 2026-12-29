//! Recursive-descent parser mirroring `general/parser/`.

use crate::ast::{
    BinaryOp, Expr, ExprKind, FuncSig, FunctionDecl, GlobalDecl, Param, Program, Stmt, StmtKind,
    SwitchCase, TypeKind, UnaryOp, pointer_to,
};
use crate::diagnostics::{DiagnosticEngine, Severity, Span};
use crate::lexer::{Lexer, Token, TokenType, token_type_string};

const MAX_PARSE_ERRORS: usize = 100;
const MAX_MEMBER_BYTES: usize = 1024 * 1024;
const MAX_STRUCT_BYTES: usize = 1024 * 1024;
const MAX_LOCAL_ARRAY_BYTES: usize = 1024 * 1024;
const MAX_NESTING: usize = 128;

#[derive(Debug, Clone)]
struct Typedef {
    name: String,
    ty: TypeKind,
    fn_sig: Option<Box<FuncSig>>,
    struct_id: i32,
    array_size: i32,
}

#[derive(Debug, Clone)]
struct TypeParse {
    ty: TypeKind,
    struct_id: i32,
    fn_sig: Option<Box<FuncSig>>,
    array_size: i32,
}

impl Default for TypeParse {
    fn default() -> Self {
        TypeParse {
            ty: TypeKind::Int,
            struct_id: -1,
            fn_sig: None,
            array_size: 0,
        }
    }
}

#[inline]
fn byte_at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

#[inline]
fn slice(s: &[u8], start: usize, end: usize) -> &[u8] {
    s.get(start..end).unwrap_or(&[])
}

fn token_text(tok: &Token) -> String {
    String::from_utf8_lossy(&tok.lexeme).into_owned()
}

fn token_loc(tok: &Token) -> Span {
    Span {
        line: tok.line,
        column: tok.column,
        end_line: tok.line,
        end_column: tok.column + tok.lexeme.len(),
    }
}

fn is_pointer_kind(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::CharPtr
            | TypeKind::BoolPtr
            | TypeKind::IntPtr
            | TypeKind::UnsignedIntPtr
            | TypeKind::ShortPtr
            | TypeKind::UnsignedShortPtr
            | TypeKind::LongPtr
            | TypeKind::UnsignedLongPtr
            | TypeKind::LongLongPtr
            | TypeKind::UnsignedLongLongPtr
            | TypeKind::SizeTPtr
            | TypeKind::FloatPtr
            | TypeKind::DoublePtr
            | TypeKind::StructPtr
            | TypeKind::FuncPtr
            | TypeKind::PtrPtr
    )
}

/// Decode an INTEGER token's magnitude (wrapping modulo 2^64).
pub fn parse_int_literal(tok: &Token) -> Option<u64> {
    let lex = tok.lexeme.as_slice();
    let len = lex.len();
    if len == 0 {
        return None;
    }
    let mut base: u64 = 10;
    let mut i = 0usize;
    if len >= 2 && byte_at(lex, 0) == b'0' && matches!(byte_at(lex, 1), b'x' | b'X') {
        base = 16;
        i = 2;
    } else if len >= 2 && byte_at(lex, 0) == b'0' && matches!(byte_at(lex, 1), b'b' | b'B') {
        base = 2;
        i = 2;
    }
    if i >= len {
        return None;
    }
    let digits_start = i;
    let mut v: u64 = 0;
    while i < len {
        let c = byte_at(lex, i);
        if matches!(c, b'u' | b'U' | b'l' | b'L') {
            break;
        }
        let d: u64 = if c.is_ascii_digit() {
            (c - b'0') as u64
        } else if (b'a'..=b'f').contains(&c) {
            (c - b'a') as u64 + 10
        } else if (b'A'..=b'F').contains(&c) {
            (c - b'A') as u64 + 10
        } else {
            return None;
        };
        if d >= base {
            return None;
        }
        v = v.wrapping_mul(base).wrapping_add(d);
        i += 1;
    }
    if i == digits_start {
        return None;
    }
    Some(v)
}

/// Determine the type implied by an integer literal's suffix.
pub fn int_literal_type(tok: &Token) -> TypeKind {
    let lex = tok.lexeme.as_slice();
    let len = lex.len();
    if len == 0 {
        return TypeKind::Int;
    }
    let mut base: u64 = 10;
    let mut i = 0usize;
    if len >= 2 && byte_at(lex, 0) == b'0' && matches!(byte_at(lex, 1), b'x' | b'X') {
        base = 16;
        i = 2;
    } else if len >= 2 && byte_at(lex, 0) == b'0' && matches!(byte_at(lex, 1), b'b' | b'B') {
        base = 2;
        i = 2;
    }
    let digits_start = i;
    if base == 16 {
        while i < len {
            let c = byte_at(lex, i);
            if c.is_ascii_hexdigit() {
                i += 1;
            } else {
                break;
            }
        }
    } else if base == 2 {
        while i < len && matches!(byte_at(lex, i), b'0' | b'1') {
            i += 1;
        }
    } else {
        while i < len && byte_at(lex, i).is_ascii_digit() {
            i += 1;
        }
    }
    if i == digits_start {
        return TypeKind::Int;
    }
    let suf_len = len - i;
    if suf_len == 0 || suf_len >= 16 {
        return TypeKind::Int;
    }
    let mut lowered = Vec::with_capacity(suf_len);
    for k in 0..suf_len {
        let c = byte_at(lex, i + k);
        lowered.push(if c.is_ascii_uppercase() {
            c - b'A' + b'a'
        } else {
            c
        });
    }
    match lowered.as_slice() {
        b"u" => TypeKind::UnsignedInt,
        b"l" => TypeKind::Long,
        b"ul" | b"lu" => TypeKind::UnsignedLong,
        b"ll" => TypeKind::LongLong,
        b"ull" | b"llu" => TypeKind::UnsignedLongLong,
        _ => TypeKind::Int,
    }
}

pub struct Parser<'a, 's> {
    lexer: &'a mut Lexer<'s>,
    diag: &'a mut DiagnosticEngine,
    had_error: bool,
    error_count: usize,
    too_many_errors: bool,
    token_index: usize,
    current: Token,
    has_current: bool,
    previous: Token,
    has_previous: bool,
    program: Program,
    typedefs: Vec<Typedef>,
    expr_depth: usize,
    stmt_depth: usize,
}

/// Parse a translation unit from `lexer`, emitting diagnostics into `diag`.
pub fn parse_program(lexer: &mut Lexer<'_>, diag: &mut DiagnosticEngine) -> Program {
    Parser::new(lexer, diag).parse()
}

impl<'a, 's> Parser<'a, 's> {
    pub fn new(lexer: &'a mut Lexer<'s>, diag: &'a mut DiagnosticEngine) -> Self {
        let mut parser = Parser {
            lexer,
            diag,
            had_error: false,
            error_count: 0,
            too_many_errors: false,
            token_index: 0,
            current: Token::default(),
            has_current: false,
            previous: Token::default(),
            has_previous: false,
            program: Program::default(),
            typedefs: Vec::new(),
            expr_depth: 0,
            stmt_depth: 0,
        };
        parser.advance();
        parser
    }

    fn advance(&mut self) {
        if self.has_current {
            self.previous = self.current.clone();
            self.has_previous = true;
        }
        self.current = self.lexer.next_token();
        self.has_current = true;
        self.token_index += 1;
    }

    fn check(&self, kind: TokenType) -> bool {
        self.has_current && self.current.kind == kind
    }

    fn match_tok(&mut self, kind: TokenType) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn error_loc(
        &mut self,
        msg: &str,
        line: usize,
        column: usize,
        end_line: usize,
        end_column: usize,
    ) {
        if self.error_count >= MAX_PARSE_ERRORS {
            if !self.too_many_errors {
                self.too_many_errors = true;
                self.diag.emit(
                    Severity::Error,
                    None,
                    Span {
                        line,
                        column,
                        end_line,
                        end_column,
                    },
                    "too many parse errors; stopping",
                );
            }
            return;
        }
        self.diag.emit(
            Severity::Error,
            None,
            Span {
                line,
                column,
                end_line,
                end_column,
            },
            msg,
        );
        self.had_error = true;
        self.error_count += 1;
    }

    fn error(&mut self, msg: &str, tok: &Token) {
        let loc = token_loc(tok);
        self.error_loc(msg, loc.line, loc.column, loc.end_line, loc.end_column);
    }

    fn expect(&mut self, kind: TokenType, msg: &str) -> bool {
        if self.check(kind) {
            self.advance();
            return true;
        }
        if kind == TokenType::Semicolon && self.has_previous {
            let current_name = if !self.current.lexeme.is_empty() {
                let copy_len = self.current.lexeme.len().min(63);
                String::from_utf8_lossy(slice(&self.current.lexeme, 0, copy_len)).into_owned()
            } else {
                token_type_string(self.current.kind).to_string()
            };
            let mut text = format!("expected ';' before '{current_name}'");
            if text.len() > 255 {
                text = String::from_utf8_lossy(slice(text.as_bytes(), 0, 255)).into_owned();
            }
            let end_col = self.previous.column + self.previous.lexeme.len();
            self.error_loc(
                &text,
                self.previous.line,
                self.previous.column,
                self.previous.line,
                end_col,
            );
            return false;
        }
        let tok = self.current.clone();
        self.error(msg, &tok);
        false
    }

    fn synchronize(&mut self) {
        while self.has_current && self.current.kind != TokenType::Eof {
            if self.current.kind == TokenType::Semicolon {
                self.advance();
                return;
            }
            if self.current.kind == TokenType::RBrace {
                return;
            }
            if matches!(
                self.current.kind,
                TokenType::LBrace
                    | TokenType::KeywordIf
                    | TokenType::KeywordWhile
                    | TokenType::KeywordDo
                    | TokenType::KeywordFor
                    | TokenType::KeywordSwitch
                    | TokenType::KeywordBreak
                    | TokenType::KeywordContinue
                    | TokenType::KeywordGoto
                    | TokenType::KeywordReturn
                    | TokenType::KeywordInt
                    | TokenType::KeywordBool
                    | TokenType::KeywordVoid
                    | TokenType::KeywordChar
                    | TokenType::KeywordFloat
                    | TokenType::KeywordDouble
                    | TokenType::KeywordLong
                    | TokenType::KeywordShort
                    | TokenType::KeywordSigned
                    | TokenType::KeywordUnsigned
                    | TokenType::KeywordSizeT
                    | TokenType::KeywordStruct
            ) {
                return;
            }
            self.advance();
        }
    }

    fn recover(&mut self) {
        let before = self.token_index;
        self.synchronize();
        if self.token_index == before
            && self.has_current
            && self.current.kind != TokenType::Eof
            && self.current.kind != TokenType::RBrace
        {
            self.advance();
        }
    }

    fn is_typedef_alias(&self) -> bool {
        if !self.has_current || self.current.kind != TokenType::Identifier {
            return false;
        }
        let lex = self.current.lexeme.as_slice();
        self.typedefs.iter().any(|td| td.name.as_bytes() == lex)
    }

    /* ------------------------------------------------------------------ */
    /* Type parsing                                                       */
    /* ------------------------------------------------------------------ */

    fn parse_type_ex(&mut self) -> TypeParse {
        self.parse_type_full()
    }

    fn parse_type_full(&mut self) -> TypeParse {
        let mut out = TypeParse::default();

        if self.check(TokenType::KeywordStruct) {
            self.advance();
            if !self.check(TokenType::Identifier) {
                let tok = self.current.clone();
                self.error("Expected struct tag name", &tok);
                return out;
            }
            let tag = token_text(&self.current);
            self.advance();
            let sid = self.program.find_struct_id(&tag);
            if sid < 0 {
                let msg = format!("Unknown struct type '{tag}'");
                let tok = self.current.clone();
                self.error(&msg, &tok);
            }
            if self.check(TokenType::Star) {
                let mut stars = 0usize;
                while self.check(TokenType::Star) {
                    self.advance();
                    stars += 1;
                }
                out.struct_id = sid;
                out.ty = if stars >= 2 {
                    TypeKind::PtrPtr
                } else {
                    TypeKind::StructPtr
                };
                return out;
            }
            out.struct_id = sid;
            out.ty = TypeKind::Struct;
            return out;
        }

        if self.check(TokenType::Identifier) {
            let lex = self.current.lexeme.clone();
            if let Some(td) = self.typedefs.iter().find(|t| t.name.as_bytes() == lex) {
                let td = td.clone();
                self.advance();
                if let Some(sig) = &td.fn_sig {
                    out.fn_sig = Some(sig.clone());
                }
                if td.struct_id >= 0 {
                    out.struct_id = td.struct_id;
                }
                out.array_size = td.array_size;
                if self.check(TokenType::Star) {
                    let mut stars = 0usize;
                    let base_was_pointer = is_pointer_kind(td.ty);
                    while self.check(TokenType::Star) {
                        self.advance();
                        stars += 1;
                    }
                    out.array_size = 0;
                    out.ty = if base_was_pointer || stars >= 2 {
                        TypeKind::PtrPtr
                    } else {
                        pointer_to(td.ty).unwrap_or(td.ty)
                    };
                    return out;
                }
                out.ty = td.ty;
                return out;
            }
        }

        let mut is_unsigned = false;
        let mut long_count = 0usize;
        let mut is_short = false;

        loop {
            if self.check(TokenType::KeywordUnsigned) {
                is_unsigned = true;
                self.advance();
                continue;
            }
            if self.check(TokenType::KeywordSigned) {
                self.advance();
                continue;
            }
            if self.check(TokenType::KeywordLong) {
                if long_count < 2 {
                    long_count += 1;
                    self.advance();
                    continue;
                }
                break;
            }
            if self.check(TokenType::KeywordShort) {
                if !is_short {
                    is_short = true;
                    self.advance();
                    continue;
                }
                break;
            }
            break;
        }

        let mut base = TypeKind::Int;
        if self.check(TokenType::KeywordInt) {
            self.advance();
            base = TypeKind::Int;
        } else if self.check(TokenType::KeywordChar) {
            self.advance();
            base = TypeKind::Char;
        } else if self.check(TokenType::KeywordFloat) {
            self.advance();
            base = TypeKind::Float;
        } else if self.check(TokenType::KeywordDouble) {
            self.advance();
            base = TypeKind::Double;
        } else if self.check(TokenType::KeywordBool) {
            self.advance();
            base = TypeKind::Bool;
        } else if self.check(TokenType::KeywordVoid) {
            self.advance();
            base = TypeKind::Void;
        } else if self.check(TokenType::KeywordSizeT) {
            self.advance();
            base = TypeKind::SizeT;
        }

        let mut pointer_stars = 0usize;
        while self.check(TokenType::Star) {
            self.advance();
            pointer_stars += 1;
        }

        let scalar = if long_count == 2 {
            if is_unsigned {
                TypeKind::UnsignedLongLong
            } else {
                TypeKind::LongLong
            }
        } else if long_count == 1 {
            if is_unsigned {
                TypeKind::UnsignedLong
            } else {
                TypeKind::Long
            }
        } else if is_short {
            if is_unsigned {
                TypeKind::UnsignedShort
            } else {
                TypeKind::Short
            }
        } else if is_unsigned {
            TypeKind::UnsignedInt
        } else {
            base
        };
        if pointer_stars == 0 {
            out.ty = scalar;
            return out;
        }

        out.ty = if pointer_stars >= 2 {
            TypeKind::PtrPtr
        } else {
            pointer_to(scalar).unwrap_or(TypeKind::IntPtr)
        };
        out
    }

    fn parse_struct_definition(&mut self) -> bool {
        self.advance();
        if !self.check(TokenType::Identifier) {
            let tok = self.current.clone();
            self.error("Expected struct tag name", &tok);
            return false;
        }
        let tag = token_text(&self.current);
        self.advance();

        if !self.parse_struct_body(&tag) {
            return false;
        }
        self.expect(TokenType::Semicolon, "expected ';' after struct definition")
    }

    /// True when the current `struct` token starts an inline definition such
    /// as `struct Point { ... }` or `struct { ... }`, rather than a reference
    /// to an existing tag.
    fn starts_inline_struct_definition(&self) -> bool {
        if !self.check(TokenType::KeywordStruct) {
            return false;
        }
        let mut probe = self.lexer.clone();
        let first = probe.next_token();
        if first.kind == TokenType::LBrace {
            return true;
        }
        if first.kind == TokenType::Identifier {
            let second = probe.next_token();
            return second.kind == TokenType::LBrace;
        }
        false
    }

    /// Parses `struct [Tag] { members }` starting at the `struct` keyword.
    fn parse_inline_struct_type(&mut self) -> TypeParse {
        self.advance(); /* struct */
        let tag = if self.check(TokenType::Identifier) {
            let tag = token_text(&self.current);
            self.advance();
            tag
        } else {
            let idx = self.program.structs.len();
            format!("__anon_struct_{idx}")
        };
        let mut out = TypeParse {
            ty: TypeKind::Struct,
            struct_id: -1,
            fn_sig: None,
            array_size: 0,
        };
        if self.parse_struct_body(&tag) {
            out.struct_id = self.program.find_struct_id(&tag);
        }
        out
    }

    /// Parses a struct body from `{` through `}`, leaving the cursor after
    /// the closing brace.
    fn parse_struct_body(&mut self, tag: &str) -> bool {
        if !self.expect(TokenType::LBrace, "expected '{'") {
            return false;
        }

        let sid = self.program.add_struct(tag);
        if sid < 0 {
            return false;
        }

        while self.has_current
            && self.current.kind != TokenType::RBrace
            && self.current.kind != TokenType::Eof
        {
            if self.check(TokenType::Semicolon) {
                self.advance();
                continue;
            }

            let member_type = self.parse_type_ex();
            let mt = member_type.ty;
            let member_sid = member_type.struct_id;
            if !self.check(TokenType::Identifier) {
                let tok = self.current.clone();
                self.error("Expected struct member name", &tok);
                self.recover();
                continue;
            }
            let name_tok = self.current.clone();
            let mname = token_text(&name_tok);
            let mut mcount: usize = 1;
            let mut msize: usize = 8;
            let mut malign: usize = 8;
            let mut marray = false;

            match mt {
                TypeKind::Char | TypeKind::Bool => {
                    msize = 1;
                    malign = 1;
                }
                TypeKind::Short | TypeKind::UnsignedShort => {
                    msize = 2;
                    malign = 2;
                }
                TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float => {
                    msize = 4;
                    malign = 4;
                }
                TypeKind::Struct => {
                    if member_sid >= 0
                        && let Some(def) = self.program.structs.get(member_sid as usize)
                    {
                        msize = def.size;
                        malign = def.alignment;
                        if malign == 0 {
                            malign = 1;
                        }
                    }
                }
                _ => {
                    msize = 8;
                    malign = 8;
                }
            }

            self.advance(); /* member name */
            if self.check(TokenType::LBracket) {
                self.advance();
                if !self.check(TokenType::Integer) {
                    let tok = self.current.clone();
                    self.error("Expected array size", &tok);
                    self.recover();
                    continue;
                }
                let count = match parse_int_literal(&self.current) {
                    Some(v) if v != 0 => v,
                    _ => {
                        let tok = self.current.clone();
                        self.error("Expected array size", &tok);
                        self.recover();
                        continue;
                    }
                };
                self.advance();
                if !self.expect(TokenType::RBracket, "expected ']' after array size") {
                    self.recover();
                    continue;
                }
                if mt == TypeKind::Bool {
                    self.error("bool array members are not supported", &name_tok);
                    self.recover();
                    continue;
                }
                if is_pointer_kind(mt) {
                    self.error("Array members cannot have pointer elements", &name_tok);
                    self.recover();
                    continue;
                }
                let limit = (usize::MAX / 8) as u64;
                if count > limit {
                    self.error("Array size is too large", &name_tok);
                    self.recover();
                    continue;
                }
                mcount = count as usize;
                marray = true;
                if mt == TypeKind::Struct {
                    if msize == 0 || count > (usize::MAX / msize) as u64 {
                        self.error("Array size is too large", &name_tok);
                        self.recover();
                        continue;
                    }
                    msize *= mcount;
                } else {
                    msize = match mcount.checked_mul(8) {
                        Some(v) => v,
                        None => {
                            self.error("Array size is too large", &name_tok);
                            self.recover();
                            continue;
                        }
                    };
                    malign = 8;
                }
            }

            if msize > MAX_MEMBER_BYTES {
                self.error("Struct member is too large", &name_tok);
                self.recover();
                continue;
            }

            {
                let (p_size, p_align) = match self.program.structs.get(sid as usize) {
                    Some(def) => (def.size, def.alignment),
                    None => (0, 1),
                };
                let new_alignment = p_align.max(malign);
                let mut member_offset = p_size;
                if !member_offset.is_multiple_of(malign) {
                    member_offset += malign - (member_offset % malign);
                }
                let total = member_offset as u128 + msize as u128;
                let limit = usize::MAX as u128 - (new_alignment as u128 - 1);
                if msize > usize::MAX - member_offset || total > limit {
                    self.error("Struct is too large", &name_tok);
                    self.recover();
                    continue;
                }
                let mut new_size = total as usize;
                if !new_size.is_multiple_of(new_alignment) {
                    new_size += new_alignment - (new_size % new_alignment);
                }
                if new_size > MAX_STRUCT_BYTES {
                    self.error("Struct is too large", &name_tok);
                    self.recover();
                    continue;
                }
            }

            let added = match self.program.structs.get_mut(sid as usize) {
                Some(def) => def.add_member(&mname, mt, member_sid, marray, mcount, msize, malign),
                None => false,
            };
            if !added {
                let msg = format!("Duplicate struct member '{mname}'");
                self.error(&msg, &name_tok);
            }
            if !self.expect(TokenType::Semicolon, "expected ';' after member") {
                self.recover();
            }
        }

        self.expect(TokenType::RBrace, "expected '}'")
    }

    fn array_element_bytes(&self, ty: TypeKind, struct_id: i32) -> usize {
        if ty == TypeKind::Struct
            && struct_id >= 0
            && let Some(def) = self.program.structs.get(struct_id as usize)
            && def.size != 0
        {
            return def.size;
        }
        8
    }

    fn validate_array_size(
        &mut self,
        count: u64,
        ty: TypeKind,
        struct_id: i32,
        tok: &Token,
    ) -> Option<usize> {
        let element_bytes = self.array_element_bytes(ty, struct_id) as u128;
        let total = u128::from(count).checked_mul(element_bytes);
        let count_usize = usize::try_from(count).ok();
        match (total, count_usize) {
            (Some(bytes), Some(value))
                if count == 0
                    || (bytes <= MAX_LOCAL_ARRAY_BYTES as u128 && value <= i32::MAX as usize) =>
            {
                Some(value)
            }
            _ => {
                self.error("Array size is too large", tok);
                None
            }
        }
    }

    fn parse_typedef(&mut self) -> bool {
        self.advance(); /* typedef */
        let tp = if self.starts_inline_struct_definition() {
            self.parse_inline_struct_type()
        } else {
            self.parse_type_full()
        };
        let mut t = tp.ty;
        let struct_id = tp.struct_id;
        let mut array_size = tp.array_size;
        let mut fn_sig: Option<Box<FuncSig>> = None;
        let name_tok: Token;

        if self.check(TokenType::LParen) {
            let pk = self.lexer.peek_token().clone();
            if pk.kind == TokenType::Star {
                self.advance(); /* '(' */
                self.advance(); /* '*' */
                if !self.check(TokenType::Identifier) {
                    let tok = self.current.clone();
                    self.error("Expected typedef name", &tok);
                    return false;
                }
                name_tok = self.current.clone();
                self.advance();
                if !self.expect(TokenType::RParen, "expected ')'") {
                    return false;
                }
                if !self.expect(TokenType::LParen, "expected '('") {
                    return false;
                }
                let mut sig = FuncSig {
                    return_type: t,
                    param_types: Vec::new(),
                };
                if !self.check(TokenType::RParen) {
                    loop {
                        if self.check(TokenType::Dot) {
                            self.match_tok(TokenType::Dot);
                            self.match_tok(TokenType::Dot);
                            self.match_tok(TokenType::Dot);
                            break;
                        }
                        let pt = self.parse_type_ex();
                        if self.check(TokenType::Identifier) {
                            self.advance();
                        }
                        sig.param_types.push(pt.ty);
                        if !self.match_tok(TokenType::Comma) {
                            break;
                        }
                    }
                }
                if !self.expect(TokenType::RParen, "expected ')'") {
                    return false;
                }
                fn_sig = Some(Box::new(sig));
                t = TypeKind::FuncPtr;
            } else {
                if !self.check(TokenType::Identifier) {
                    let tok = self.current.clone();
                    self.error("Expected typedef name", &tok);
                    return false;
                }
                name_tok = self.current.clone();
            }
        } else {
            if !self.check(TokenType::Identifier) {
                let tok = self.current.clone();
                self.error("Expected typedef name", &tok);
                return false;
            }
            name_tok = self.current.clone();
        }

        if fn_sig.is_none() {
            self.advance(); /* name */
            if self.check(TokenType::LBracket) {
                self.advance();
                if self.check(TokenType::Integer) {
                    let sztok = self.current.clone();
                    let sv = match parse_int_literal(&sztok) {
                        Some(v) => v,
                        None => {
                            self.error("Invalid array size", &sztok);
                            0
                        }
                    };
                    let validated = self.validate_array_size(sv, t, struct_id, &name_tok);
                    array_size = validated.map_or(0, |value| value as i32);
                    self.advance();
                } else {
                    let tok = self.current.clone();
                    self.error("Expected array size", &tok);
                }
                if !self.expect(TokenType::RBracket, "expected ']'") {
                    return false;
                }
            }
        }

        let nm = token_text(&name_tok);
        self.typedefs.push(Typedef {
            name: nm,
            ty: t,
            fn_sig,
            struct_id,
            array_size,
        });
        self.expect(TokenType::Semicolon, "expected ';'")
    }

    /* ------------------------------------------------------------------ */
    /* Declarations                                                       */
    /* ------------------------------------------------------------------ */

    fn parse_function(&mut self) -> bool {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        let tp = self.parse_type_ex();
        let mut rt = tp.ty;
        let return_sid = tp.struct_id;
        let mut return_fn_sig = tp.fn_sig;
        let mut name_tok: Option<Token>;
        let mut is_func_ptr_return = false;

        let mut early_name: Option<Token> = None;
        if self.check(TokenType::LParen) {
            let pk = self.lexer.peek_token().clone();
            if pk.kind == TokenType::Star {
                self.advance(); /* '(' */
                self.advance(); /* '*' */
                if !self.check(TokenType::Identifier) {
                    let tok = self.current.clone();
                    self.error("Expected function name", &tok);
                    return false;
                }
                early_name = Some(self.current.clone());
                self.advance();
                is_func_ptr_return = true;
            }
        }
        name_tok = early_name;

        if !is_func_ptr_return {
            if !self.check(TokenType::Identifier) {
                let tok = self.current.clone();
                self.error("Expected function name", &tok);
                return false;
            }
            name_tok = Some(self.current.clone());
            self.advance();
        }
        if !self.expect(TokenType::LParen, "expected '('") {
            return false;
        }

        let Some(name_tok) = name_tok else {
            return false;
        };
        let mut params: Vec<Param> = Vec::new();
        let mut variadic = false;

        if !self.check(TokenType::RParen) {
            'params: loop {
                if self.check(TokenType::Dot) {
                    self.match_tok(TokenType::Dot);
                    self.match_tok(TokenType::Dot);
                    self.match_tok(TokenType::Dot);
                    variadic = true;
                    break 'params;
                }
                let ptp = self.parse_type_ex();
                let mut pt = ptp.ty;
                let psid = ptp.struct_id;
                let mut psig = ptp.fn_sig;
                let mut pname_tok: Option<Token> = None;
                let mut name_consumed = false;

                if self.check(TokenType::LParen) {
                    let pk = self.lexer.peek_token().clone();
                    if pk.kind == TokenType::Star {
                        self.advance(); /* '(' */
                        self.advance(); /* '*' */
                        if !self.check(TokenType::Identifier) {
                            let tok = self.current.clone();
                            self.error("Expected parameter name", &tok);
                            break 'params;
                        }
                        pname_tok = Some(self.current.clone());
                        self.advance();
                        name_consumed = true;
                        if !self.expect(TokenType::RParen, "expected ')'") {
                            break 'params;
                        }
                        if !self.expect(TokenType::LParen, "expected '('") {
                            break 'params;
                        }
                        let mut new_sig = FuncSig {
                            return_type: pt,
                            param_types: Vec::new(),
                        };
                        if !self.check(TokenType::RParen) {
                            loop {
                                if self.check(TokenType::Dot) {
                                    self.match_tok(TokenType::Dot);
                                    self.match_tok(TokenType::Dot);
                                    self.match_tok(TokenType::Dot);
                                    break;
                                }
                                let ppt = self.parse_type_ex();
                                if self.check(TokenType::Identifier) {
                                    self.advance();
                                }
                                new_sig.param_types.push(ppt.ty);
                                if !self.match_tok(TokenType::Comma) {
                                    break;
                                }
                            }
                        }
                        if !self.expect(TokenType::RParen, "expected ')'") {
                            break 'params;
                        }
                        psig = Some(Box::new(new_sig));
                        pt = TypeKind::FuncPtr;
                    }
                }

                if pt == TypeKind::Void && !self.check(TokenType::Identifier) && psig.is_none() {
                    if !params.is_empty() || variadic {
                        let tok = self.current.clone();
                        self.error("Void parameter must be the only parameter", &tok);
                    }
                    break 'params;
                }
                if psig.is_none() {
                    if !self.check(TokenType::Identifier) {
                        let tok = self.current.clone();
                        self.error("Expected parameter name", &tok);
                        break 'params;
                    }
                    pname_tok = Some(self.current.clone());
                } else if !name_consumed && self.check(TokenType::Identifier) {
                    pname_tok = Some(self.current.clone());
                }
                let name = match &pname_tok {
                    Some(tok) => token_text(tok),
                    None => String::new(),
                };
                params.push(Param {
                    ty: pt,
                    struct_id: psid,
                    fn_sig: psig,
                    name,
                });
                if !name_consumed && pname_tok.is_some() {
                    self.advance();
                }
                if !self.match_tok(TokenType::Comma) {
                    break 'params;
                }
            }
        }
        if !self.expect(TokenType::RParen, "expected ')'") {
            return false;
        }

        if is_func_ptr_return && !self.expect(TokenType::RParen, "expected ')'") {
            return false;
        }

        if is_func_ptr_return {
            if !self.expect(TokenType::LParen, "expected '('") {
                return false;
            }
            let mut sig = FuncSig {
                return_type: rt,
                param_types: Vec::new(),
            };
            if !self.check(TokenType::RParen) {
                loop {
                    if self.check(TokenType::Dot) {
                        self.match_tok(TokenType::Dot);
                        self.match_tok(TokenType::Dot);
                        self.match_tok(TokenType::Dot);
                        break;
                    }
                    let ppt = self.parse_type_ex();
                    if self.check(TokenType::Identifier) {
                        self.advance();
                    }
                    sig.param_types.push(ppt.ty);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                }
            }
            if !self.expect(TokenType::RParen, "expected ')'") {
                return false;
            }
            rt = TypeKind::FuncPtr;
            return_fn_sig = Some(Box::new(sig));
        }

        let body = if self.check(TokenType::Semicolon) {
            self.advance();
            None
        } else {
            match self.parse_block() {
                Some(stmt) => Some(Box::new(stmt)),
                None => return false,
            }
        };

        let fn_decl = FunctionDecl {
            return_type: rt,
            return_struct_id: return_sid,
            return_fn_sig,
            name: token_text(&name_tok),
            params,
            variadic,
            body,
            loc,
        };
        self.program.functions.push(fn_decl);
        true
    }

    /// True when the current token can start a top-level declaration.
    fn top_level_starts_declaration(&self) -> bool {
        matches!(
            self.current.kind,
            TokenType::Identifier
                | TokenType::KeywordInt
                | TokenType::KeywordChar
                | TokenType::KeywordFloat
                | TokenType::KeywordDouble
                | TokenType::KeywordBool
                | TokenType::KeywordVoid
                | TokenType::KeywordSizeT
                | TokenType::KeywordStruct
                | TokenType::KeywordUnsigned
                | TokenType::KeywordSigned
                | TokenType::KeywordLong
                | TokenType::KeywordShort
                | TokenType::LParen
        )
    }

    /// Decide whether the top-level item starting at `current` is a function
    /// definition/declaration rather than a global variable declaration.
    fn top_level_is_function(&mut self) -> bool {
        let mut probe = self.lexer.clone();
        let mut toks: Vec<Token> = vec![self.current.clone()];
        loop {
            let tok = probe.next_token();
            if tok.kind == TokenType::Eof || toks.len() >= 4096 {
                break;
            }
            toks.push(tok);
        }
        for i in 0..toks.len() {
            let kind = toks.get(i).map(|t| t.kind);
            match kind {
                Some(TokenType::Semicolon)
                | Some(TokenType::Assign)
                | Some(TokenType::LBracket)
                | Some(TokenType::LBrace) => return false,
                Some(TokenType::LParen) => {
                    let next = toks.get(i + 1).map(|t| t.kind);
                    if next == Some(TokenType::Star) {
                        let after = toks.get(i + 2).map(|t| t.kind);
                        let close = toks.get(i + 3).map(|t| t.kind);
                        if after == Some(TokenType::Identifier) && close == Some(TokenType::RParen)
                        {
                            return false;
                        }
                    }
                    return true;
                }
                Some(TokenType::Identifier)
                    if toks.get(i + 1).map(|t| t.kind) == Some(TokenType::LParen) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Parse the whole translation unit and return the resulting program.
    pub fn parse(mut self) -> Program {
        while self.has_current && self.current.kind != TokenType::Eof {
            if self.too_many_errors {
                while self.has_current && self.current.kind != TokenType::Eof {
                    self.advance();
                }
                break;
            }
            if self.check(TokenType::KeywordTypedef) {
                if !self.parse_typedef() {
                    self.recover();
                    if self.check(TokenType::Semicolon) {
                        self.advance();
                    }
                }
                continue;
            }
            let mut is_struct_def = false;
            if self.check(TokenType::KeywordStruct) {
                let mut probe = self.lexer.clone();
                let tag = probe.next_token();
                let next = probe.next_token();
                if tag.kind == TokenType::Identifier && next.kind == TokenType::LBrace {
                    is_struct_def = true;
                }
            }
            if is_struct_def {
                if !self.parse_struct_definition() {
                    self.recover();
                    if self.check(TokenType::Semicolon) {
                        self.advance();
                    }
                }
                continue;
            }
            if self.current.kind == TokenType::Error {
                let tok = self.current.clone();
                self.error("Unexpected lexer error", &tok);
                self.advance();
                continue;
            }
            if self.top_level_starts_declaration() && !self.top_level_is_function() {
                match self.parse_var_decl_as_stmt() {
                    Some(stmt) => {
                        if let StmtKind::VarDecl {
                            ty,
                            struct_id,
                            fn_sig,
                            name,
                            array_size,
                            init,
                        } = stmt.kind
                        {
                            self.program.globals.push(GlobalDecl {
                                ty,
                                struct_id,
                                fn_sig,
                                name,
                                array_size,
                                init,
                                loc: stmt.loc,
                            });
                        }
                        if !self.expect(
                            TokenType::Semicolon,
                            "expected ';' after global declaration",
                        ) {
                            self.recover();
                        }
                    }
                    None => {
                        self.recover();
                        if self.check(TokenType::Semicolon) {
                            self.advance();
                        }
                    }
                }
                continue;
            }
            if !self.parse_function() {
                self.recover();
                if self.check(TokenType::Semicolon) {
                    self.advance();
                }
                if self.check(TokenType::RBrace) {
                    self.advance();
                }
            }
        }
        self.program
    }

    /* ------------------------------------------------------------------ */
    /* Statements                                                         */
    /* ------------------------------------------------------------------ */

    fn parse_block(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        if !self.expect(TokenType::LBrace, "expected '{'") {
            return None;
        }
        let mut statements: Vec<Stmt> = Vec::new();
        while self.has_current
            && self.current.kind != TokenType::RBrace
            && self.current.kind != TokenType::Eof
        {
            match self.parse_statement() {
                Some(stmt) => statements.push(stmt),
                None => {
                    self.synchronize();
                    if self.check(TokenType::Semicolon) {
                        self.advance();
                    }
                }
            }
        }
        self.expect(TokenType::RBrace, "expected '}'");
        Some(Stmt::new(StmtKind::Block { statements }, loc))
    }

    fn parse_if(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.expect(TokenType::LParen, "expected '('") {
            return None;
        }
        let condition = self.parse_expression()?;
        if !self.expect(TokenType::RParen, "expected ')'") {
            return None;
        }
        let then_branch = self.parse_statement()?;
        let else_branch = if self.match_tok(TokenType::KeywordElse) {
            Some(Box::new(self.parse_statement()?))
        } else {
            None
        };
        Some(Stmt::new(
            StmtKind::If {
                condition: Box::new(condition),
                then_branch: Box::new(then_branch),
                else_branch,
            },
            loc,
        ))
    }

    fn parse_while(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.expect(TokenType::LParen, "expected '('") {
            return None;
        }
        let condition = self.parse_expression()?;
        if !self.expect(TokenType::RParen, "expected ')'") {
            return None;
        }
        let body = self.parse_statement()?;
        Some(Stmt::new(
            StmtKind::While {
                condition: Box::new(condition),
                body: Box::new(body),
            },
            loc,
        ))
    }

    fn parse_do(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        let body = self.parse_statement()?;
        if !self.expect(TokenType::KeywordWhile, "expected 'while'") {
            return None;
        }
        if !self.expect(TokenType::LParen, "expected '('") {
            return None;
        }
        let condition = self.parse_expression()?;
        if !self.expect(TokenType::RParen, "expected ')'") {
            return None;
        }
        if !self.expect(TokenType::Semicolon, "expected ';'") {
            return None;
        }
        Some(Stmt::new(
            StmtKind::DoWhile {
                body: Box::new(body),
                condition: Box::new(condition),
            },
            loc,
        ))
    }

    fn parse_switch(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.expect(TokenType::LParen, "expected '('") {
            return None;
        }
        let condition = self.parse_expression()?;
        if !self.expect(TokenType::RParen, "expected ')'") {
            return None;
        }
        if !self.expect(TokenType::LBrace, "expected '{'") {
            return None;
        }

        let mut cases: Vec<SwitchCase> = Vec::new();
        let mut default_body: Option<Box<Stmt>> = None;

        while self.has_current
            && self.current.kind != TokenType::RBrace
            && self.current.kind != TokenType::Eof
        {
            if self.check(TokenType::KeywordCase) {
                self.advance();
                if self.check(TokenType::Integer) {
                    let cvtok = self.current.clone();
                    let cv = match parse_int_literal(&cvtok) {
                        Some(v) => v,
                        None => {
                            self.error("Invalid case label", &cvtok);
                            0
                        }
                    };
                    self.advance();
                    if self.check(TokenType::Colon) {
                        self.advance();
                    }
                    let mut body_statements: Vec<Stmt> = Vec::new();
                    while self.has_current
                        && self.current.kind != TokenType::RBrace
                        && self.current.kind != TokenType::KeywordCase
                        && self.current.kind != TokenType::KeywordDefault
                        && self.current.kind != TokenType::Eof
                    {
                        match self.parse_statement() {
                            Some(stmt) => body_statements.push(stmt),
                            None => {
                                self.synchronize();
                                if self.check(TokenType::Semicolon) {
                                    self.advance();
                                }
                            }
                        }
                    }
                    cases.push(SwitchCase {
                        value: cv as i64,
                        has_value: true,
                        body: Some(Box::new(Stmt::new(
                            StmtKind::Block {
                                statements: body_statements,
                            },
                            loc,
                        ))),
                    });
                } else {
                    return None;
                }
            } else if self.check(TokenType::KeywordDefault) {
                self.advance();
                if self.check(TokenType::Colon) {
                    self.advance();
                }
                let mut body_statements: Vec<Stmt> = Vec::new();
                while self.has_current
                    && self.current.kind != TokenType::RBrace
                    && self.current.kind != TokenType::KeywordCase
                    && self.current.kind != TokenType::Eof
                {
                    match self.parse_statement() {
                        Some(stmt) => body_statements.push(stmt),
                        None => {
                            self.synchronize();
                            if self.check(TokenType::Semicolon) {
                                self.advance();
                            }
                        }
                    }
                }
                default_body = Some(Box::new(Stmt::new(
                    StmtKind::Block {
                        statements: body_statements,
                    },
                    loc,
                )));
            } else {
                break;
            }
        }
        self.expect(TokenType::RBrace, "expected '}'");
        Some(Stmt::new(
            StmtKind::Switch {
                condition: Box::new(condition),
                cases,
                default_body,
            },
            loc,
        ))
    }

    fn parse_var_decl_as_stmt(&mut self) -> Option<Stmt> {
        let tp = self.parse_type_full();
        let mut t = tp.ty;
        let mut struct_id = tp.struct_id;
        let mut fn_sig = tp.fn_sig;
        let typedef_array_size = tp.array_size;
        let mut name_tok: Option<Token> = None;
        let mut have_name = false;

        if self.check(TokenType::LParen) {
            let peek = self.lexer.peek_token().clone();
            if peek.kind == TokenType::Star {
                self.advance(); /* '(' */
                self.advance(); /* '*' */
                if !self.check(TokenType::Identifier) {
                    let tok = self.current.clone();
                    self.error("Expected function pointer name", &tok);
                    return None;
                }
                name_tok = Some(self.current.clone());
                have_name = true;
                self.advance();
                if !self.expect(TokenType::RParen, "expected ')'") {
                    return None;
                }
                if !self.expect(TokenType::LParen, "expected '('") {
                    return None;
                }
                let mut sig = FuncSig {
                    return_type: t,
                    param_types: Vec::new(),
                };
                if !self.check(TokenType::RParen) {
                    if self.check(TokenType::KeywordVoid) {
                        self.advance();
                        if !self.expect(TokenType::RParen, "expected ')' after 'void'") {
                            return None;
                        }
                    } else {
                        loop {
                            if self.check(TokenType::Dot) {
                                self.match_tok(TokenType::Dot);
                                self.match_tok(TokenType::Dot);
                                self.match_tok(TokenType::Dot);
                                break;
                            }
                            let pt = self.parse_type_ex();
                            if self.check(TokenType::Identifier) {
                                self.advance();
                            }
                            sig.param_types.push(pt.ty);
                            if !self.match_tok(TokenType::Comma) {
                                break;
                            }
                        }
                    }
                }
                if !self.expect(TokenType::RParen, "expected ')'") {
                    return None;
                }
                fn_sig = Some(Box::new(sig));
                t = TypeKind::FuncPtr;
                struct_id = -1;
            }
        }

        if name_tok.is_none() {
            if !self.check(TokenType::Identifier) {
                let tok = self.current.clone();
                self.error("Expected variable name", &tok);
                return None;
            }
            name_tok = Some(self.current.clone());
        }
        let name_tok = name_tok?;
        let loc = Span {
            line: name_tok.line,
            column: name_tok.column,
            end_line: 0,
            end_column: 0,
        };

        let mut array_size = usize::try_from(typedef_array_size)
            .ok()
            .filter(|size| *size > 0)
            .unwrap_or(0);
        if !have_name {
            self.advance();
        }
        if self.check(TokenType::LBracket) {
            self.advance();
            if self.check(TokenType::Integer) {
                let sztok = self.current.clone();
                let sv = match parse_int_literal(&sztok) {
                    Some(v) => v,
                    None => {
                        self.error("Invalid array size", &sztok);
                        0
                    }
                };
                let validated = self.validate_array_size(sv, t, struct_id, &name_tok);
                array_size = validated.unwrap_or(0);
                self.advance();
            }
            if !self.expect(TokenType::RBracket, "expected ']'") {
                return None;
            }
        } else if array_size > 0
            && let Some(validated) =
                self.validate_array_size(array_size as u64, t, struct_id, &name_tok)
        {
            array_size = validated;
        } else if array_size > 0 {
            array_size = 0;
        }
        let mut init: Option<Box<Expr>> = None;
        if self.match_tok(TokenType::Assign) {
            if self.check(TokenType::LBrace) {
                let il_loc = Span {
                    line: self.current.line,
                    column: self.current.column,
                    end_line: self.current.line,
                    end_column: self.current.column + self.current.lexeme.len(),
                };
                self.advance();
                let mut items: Vec<Expr> = Vec::new();
                if !self.check(TokenType::RBrace) {
                    loop {
                        let item = self.parse_expression()?;
                        items.push(item);
                        if !self.match_tok(TokenType::Comma) {
                            break;
                        }
                        if self.check(TokenType::RBrace) {
                            break;
                        }
                    }
                }
                if !self.expect(TokenType::RBrace, "expected '}'") {
                    return None;
                }
                init = Some(Box::new(Expr::new(ExprKind::InitList { items }, il_loc)));
            } else {
                let expr = self.parse_expression()?;
                init = Some(Box::new(expr));
            }
        }

        Some(Stmt::new(
            StmtKind::VarDecl {
                ty: t,
                struct_id,
                fn_sig,
                name: token_text(&name_tok),
                array_size,
                init,
            },
            loc,
        ))
    }

    fn parse_for(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.expect(TokenType::LParen, "expected '('") {
            return None;
        }

        let init: Option<Box<Stmt>> = if self.check(TokenType::Semicolon) {
            None
        } else if self.check(TokenType::KeywordInt)
            || self.check(TokenType::KeywordBool)
            || self.check(TokenType::KeywordChar)
            || self.check(TokenType::KeywordLong)
            || self.check(TokenType::KeywordShort)
            || self.check(TokenType::KeywordUnsigned)
            || self.check(TokenType::KeywordSigned)
            || self.check(TokenType::KeywordFloat)
            || self.check(TokenType::KeywordDouble)
            || self.check(TokenType::KeywordVoid)
            || self.check(TokenType::KeywordSizeT)
            || self.check(TokenType::KeywordStruct)
        {
            Some(Box::new(self.parse_var_decl_as_stmt()?))
        } else {
            let e = self.parse_expression()?;
            let iloc = e.loc;
            Some(Box::new(Stmt::new(
                StmtKind::Expr {
                    expression: Box::new(e),
                },
                iloc,
            )))
        };

        if !self.expect(TokenType::Semicolon, "expected ';' after for init") {
            return None;
        }

        let condition = if self.check(TokenType::Semicolon) {
            None
        } else {
            let cond = self.parse_expression()?;
            if !self.expect(TokenType::Semicolon, "expected ';' after for condition") {
                return None;
            }
            Some(Box::new(cond))
        };

        let update = if self.check(TokenType::RParen) {
            None
        } else {
            Some(Box::new(self.parse_expression()?))
        };

        if !self.expect(TokenType::RParen, "expected ')' after for update") {
            return None;
        }
        let body = self.parse_statement()?;
        Some(Stmt::new(
            StmtKind::For {
                init,
                condition,
                update,
                body: Box::new(body),
            },
            loc,
        ))
    }

    fn parse_break(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.expect(TokenType::Semicolon, "expected ';'") {
            return None;
        }
        Some(Stmt::new(StmtKind::Break, loc))
    }

    fn parse_continue(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.expect(TokenType::Semicolon, "expected ';'") {
            return None;
        }
        Some(Stmt::new(StmtKind::Continue, loc))
    }

    fn parse_goto(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        if !self.check(TokenType::Identifier) {
            let tok = self.current.clone();
            self.error("Expected label name after 'goto'", &tok);
            return None;
        }
        let label = token_text(&self.current);
        self.advance();
        if !self.expect(TokenType::Semicolon, "expected ';'") {
            return None;
        }
        Some(Stmt::new(StmtKind::Goto { label }, loc))
    }

    fn parse_return(&mut self) -> Option<Stmt> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        self.advance();
        let value = if self.check(TokenType::Semicolon) {
            None
        } else {
            Some(Box::new(self.parse_expression()?))
        };
        if !self.expect(TokenType::Semicolon, "expected ';'") {
            return None;
        }
        Some(Stmt::new(StmtKind::Return { value }, loc))
    }

    fn parse_statement(&mut self) -> Option<Stmt> {
        self.stmt_depth += 1;
        let result = if self.stmt_depth > MAX_NESTING {
            let tok = self.current.clone();
            self.error("Statement nesting too deep", &tok);
            if self.has_current
                && self.current.kind != TokenType::Eof
                && self.current.kind != TokenType::RBrace
            {
                self.advance();
            }
            None
        } else {
            self.parse_statement_inner()
        };
        self.stmt_depth -= 1;
        result
    }

    fn parse_statement_inner(&mut self) -> Option<Stmt> {
        if self.check(TokenType::Identifier) {
            let next = self.lexer.peek_token().clone();
            if next.kind == TokenType::Colon {
                let name_tok = self.current.clone();
                self.advance();
                self.advance();
                let loc = Span {
                    line: name_tok.line,
                    column: name_tok.column,
                    end_line: 0,
                    end_column: 0,
                };
                let label = token_text(&name_tok);
                let stmt = self.parse_statement()?;
                return Some(Stmt::new(
                    StmtKind::Label {
                        label,
                        stmt: Some(Box::new(stmt)),
                    },
                    loc,
                ));
            }
        }

        if self.check(TokenType::LBrace) {
            return self.parse_block();
        }
        if self.check(TokenType::KeywordIf) {
            return self.parse_if();
        }
        if self.check(TokenType::KeywordWhile) {
            return self.parse_while();
        }
        if self.check(TokenType::KeywordDo) {
            return self.parse_do();
        }
        if self.check(TokenType::KeywordSwitch) {
            return self.parse_switch();
        }
        if self.check(TokenType::KeywordFor) {
            return self.parse_for();
        }
        if self.check(TokenType::KeywordBreak) {
            return self.parse_break();
        }
        if self.check(TokenType::KeywordContinue) {
            return self.parse_continue();
        }
        if self.check(TokenType::KeywordGoto) {
            return self.parse_goto();
        }
        if self.check(TokenType::KeywordReturn) {
            return self.parse_return();
        }
        if self.check(TokenType::KeywordInt)
            || self.check(TokenType::KeywordBool)
            || self.check(TokenType::KeywordVoid)
            || self.check(TokenType::KeywordChar)
            || self.check(TokenType::KeywordFloat)
            || self.check(TokenType::KeywordDouble)
            || self.check(TokenType::KeywordLong)
            || self.check(TokenType::KeywordShort)
            || self.check(TokenType::KeywordUnsigned)
            || self.check(TokenType::KeywordSigned)
            || self.check(TokenType::KeywordSizeT)
            || self.check(TokenType::KeywordStruct)
            || self.is_typedef_alias()
        {
            let vd = self.parse_var_decl_as_stmt()?;
            if !self.expect(TokenType::Semicolon, "expected ';'") {
                return None;
            }
            return Some(vd);
        }
        if self.check(TokenType::Semicolon) {
            self.advance();
            return Some(Stmt::new(
                StmtKind::Block {
                    statements: Vec::new(),
                },
                Span {
                    line: 1,
                    column: 1,
                    end_line: 0,
                    end_column: 0,
                },
            ));
        }
        let expr = self.parse_expression()?;
        if !self.expect(TokenType::Semicolon, "expected ';'") {
            return None;
        }
        let loc = expr.loc;
        Some(Stmt::new(
            StmtKind::Expr {
                expression: Box::new(expr),
            },
            loc,
        ))
    }

    /* ------------------------------------------------------------------ */
    /* Expressions                                                        */
    /* ------------------------------------------------------------------ */

    fn is_assignable(expr: &Expr) -> bool {
        matches!(
            expr.kind,
            ExprKind::Ident { .. }
                | ExprKind::Index { .. }
                | ExprKind::Deref { .. }
                | ExprKind::Member { .. }
        )
    }

    fn make_binary(&self, left: Expr, op: BinaryOp, right: Expr) -> Expr {
        let loc = left.loc;
        Expr::new(
            ExprKind::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            },
            loc,
        )
    }

    fn parse_expression(&mut self) -> Option<Expr> {
        self.expr_depth += 1;
        let result = if self.expr_depth > MAX_NESTING {
            let tok = self.current.clone();
            self.error("Expression nesting too deep", &tok);
            None
        } else {
            self.parse_assignment()
        };
        self.expr_depth -= 1;
        result
    }

    fn parse_assignment(&mut self) -> Option<Expr> {
        let left = self.parse_ternary()?;
        if Self::is_assignable(&left) {
            let op = match self.current.kind {
                TokenType::Assign => Some(BinaryOp::Assign),
                TokenType::PlusEqual => Some(BinaryOp::AddAssign),
                TokenType::MinusEqual => Some(BinaryOp::SubAssign),
                TokenType::StarEqual => Some(BinaryOp::MulAssign),
                TokenType::SlashEqual => Some(BinaryOp::DivAssign),
                TokenType::PercentEqual => Some(BinaryOp::ModAssign),
                TokenType::LessLessEqual => Some(BinaryOp::ShlAssign),
                TokenType::GreaterGreaterEqual => Some(BinaryOp::ShrAssign),
                TokenType::AmpersandEqual => Some(BinaryOp::AndAssign),
                TokenType::PipeEqual => Some(BinaryOp::OrAssign),
                TokenType::CaretEqual => Some(BinaryOp::XorAssign),
                _ => None,
            };
            if let Some(op) = op {
                self.advance();
                let right = self.parse_assignment()?;
                return Some(self.make_binary(left, op, right));
            }
        }
        Some(left)
    }

    fn parse_ternary(&mut self) -> Option<Expr> {
        let cond = self.parse_logical_or()?;
        if self.match_tok(TokenType::Question) {
            let then_branch = self.parse_expression()?;
            if !self.expect(TokenType::Colon, "expected ':'") {
                return None;
            }
            let else_branch = self.parse_expression()?;
            let loc = cond.loc;
            return Some(Expr::new(
                ExprKind::Ternary {
                    condition: Box::new(cond),
                    then_branch: Box::new(then_branch),
                    else_branch: Box::new(else_branch),
                },
                loc,
            ));
        }
        Some(cond)
    }

    fn parse_logical_or(&mut self) -> Option<Expr> {
        let mut left = self.parse_logical_and()?;
        while self.check(TokenType::PipePipe) {
            self.advance();
            let right = self.parse_logical_and()?;
            left = self.make_binary(left, BinaryOp::LogOr, right);
        }
        Some(left)
    }

    fn parse_logical_and(&mut self) -> Option<Expr> {
        let mut left = self.parse_bitwise_or()?;
        while self.check(TokenType::AmpAmp) {
            self.advance();
            let right = self.parse_bitwise_or()?;
            left = self.make_binary(left, BinaryOp::LogAnd, right);
        }
        Some(left)
    }

    fn parse_bitwise_or(&mut self) -> Option<Expr> {
        let mut left = self.parse_bitwise_xor()?;
        while self.check(TokenType::Pipe) {
            self.advance();
            let right = self.parse_bitwise_xor()?;
            left = self.make_binary(left, BinaryOp::BitOr, right);
        }
        Some(left)
    }

    fn parse_bitwise_xor(&mut self) -> Option<Expr> {
        let mut left = self.parse_bitwise_and()?;
        while self.check(TokenType::Caret) {
            self.advance();
            let right = self.parse_bitwise_and()?;
            left = self.make_binary(left, BinaryOp::BitXor, right);
        }
        Some(left)
    }

    fn parse_bitwise_and(&mut self) -> Option<Expr> {
        let mut left = self.parse_equality()?;
        while self.check(TokenType::Ampersand) {
            self.advance();
            let right = self.parse_equality()?;
            left = self.make_binary(left, BinaryOp::BitAnd, right);
        }
        Some(left)
    }

    fn parse_equality(&mut self) -> Option<Expr> {
        let mut left = self.parse_relational()?;
        while self.check(TokenType::EqualEqual) || self.check(TokenType::BangEqual) {
            let op = if self.check(TokenType::EqualEqual) {
                BinaryOp::Eq
            } else {
                BinaryOp::Ne
            };
            self.advance();
            let right = self.parse_relational()?;
            left = self.make_binary(left, op, right);
        }
        Some(left)
    }

    fn parse_relational(&mut self) -> Option<Expr> {
        let mut left = self.parse_shift()?;
        while self.check(TokenType::Less)
            || self.check(TokenType::Greater)
            || self.check(TokenType::LessEqual)
            || self.check(TokenType::GreaterEqual)
        {
            let op = if self.check(TokenType::Less) {
                BinaryOp::Lt
            } else if self.check(TokenType::Greater) {
                BinaryOp::Gt
            } else if self.check(TokenType::LessEqual) {
                BinaryOp::Le
            } else {
                BinaryOp::Ge
            };
            self.advance();
            let right = self.parse_shift()?;
            left = self.make_binary(left, op, right);
        }
        Some(left)
    }

    fn parse_shift(&mut self) -> Option<Expr> {
        let mut left = self.parse_additive()?;
        while self.check(TokenType::LessLess) || self.check(TokenType::GreaterGreater) {
            let op = if self.check(TokenType::LessLess) {
                BinaryOp::ShiftLeft
            } else {
                BinaryOp::ShiftRight
            };
            self.advance();
            let right = self.parse_additive()?;
            left = self.make_binary(left, op, right);
        }
        Some(left)
    }

    fn parse_additive(&mut self) -> Option<Expr> {
        let mut left = self.parse_multiplicative()?;
        while self.check(TokenType::Plus) || self.check(TokenType::Minus) {
            let op = if self.check(TokenType::Plus) {
                BinaryOp::Add
            } else {
                BinaryOp::Sub
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            left = self.make_binary(left, op, right);
        }
        Some(left)
    }

    fn parse_multiplicative(&mut self) -> Option<Expr> {
        let mut left = self.parse_unary()?;
        while self.check(TokenType::Star)
            || self.check(TokenType::Slash)
            || self.check(TokenType::Percent)
        {
            let op = if self.check(TokenType::Star) {
                BinaryOp::Mul
            } else if self.check(TokenType::Slash) {
                BinaryOp::Div
            } else {
                BinaryOp::Mod
            };
            self.advance();
            let right = self.parse_unary()?;
            left = self.make_binary(left, op, right);
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<Expr> {
        self.expr_depth += 1;
        let result = if self.expr_depth > MAX_NESTING {
            let tok = self.current.clone();
            self.error("Expression nesting too deep", &tok);
            None
        } else {
            self.parse_unary_inner()
        };
        self.expr_depth -= 1;
        result
    }

    /// Recognises a leading type keyword, or a typedef/struct tag name.
    fn looks_like_type(&self) -> bool {
        if self.check(TokenType::KeywordStruct)
            || self.check(TokenType::KeywordInt)
            || self.check(TokenType::KeywordChar)
            || self.check(TokenType::KeywordShort)
            || self.check(TokenType::KeywordLong)
            || self.check(TokenType::KeywordFloat)
            || self.check(TokenType::KeywordDouble)
            || self.check(TokenType::KeywordBool)
            || self.check(TokenType::KeywordVoid)
            || self.check(TokenType::KeywordUnsigned)
            || self.check(TokenType::KeywordSigned)
            || self.check(TokenType::KeywordSizeT)
        {
            return true;
        }
        if self.check(TokenType::Identifier) {
            if self.is_typedef_alias() {
                return true;
            }
            let tag = token_text(&self.current);
            return self.program.find_struct_id(&tag) >= 0;
        }
        false
    }

    /// Tries `( type ) unary-expression`; may commit only after closing `)`.
    fn parse_cast(&mut self) -> Option<Expr> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: 0,
            end_column: 0,
        };
        let saved = self.lexer.state();
        let saved_index = self.token_index;
        let saved_current = self.current.clone();
        let saved_previous = self.previous.clone();
        let saved_has_previous = self.has_previous;
        let saved_error_count = self.error_count;
        let saved_had_error = self.had_error;

        self.advance();
        if !self.looks_like_type() {
            self.lexer.rewind(saved);
            self.token_index = saved_index;
            self.current = saved_current;
            self.previous = saved_previous;
            self.has_previous = saved_has_previous;
            return None;
        }
        let tp = self.parse_type_ex();
        if !self.check(TokenType::RParen) {
            self.lexer.rewind(saved);
            self.token_index = saved_index;
            self.current = saved_current;
            self.previous = saved_previous;
            self.has_previous = saved_has_previous;
            self.error_count = saved_error_count;
            self.had_error = saved_had_error;
            return None;
        }
        self.advance();
        let operand = self.parse_unary()?;
        Some(Expr::new(
            ExprKind::Cast {
                ty: tp.ty,
                struct_id: tp.struct_id,
                operand: Box::new(operand),
            },
            loc,
        ))
    }

    fn parse_unary_inner(&mut self) -> Option<Expr> {
        if self.check(TokenType::LParen)
            && let Some(cast) = self.parse_cast()
        {
            return Some(cast);
        }
        if self.check(TokenType::KeywordSizeof) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            if self.check(TokenType::LParen) {
                self.advance();
                let looks_type = self.looks_like_type();
                let kind = if looks_type {
                    let tp = self.parse_type_ex();
                    ExprKind::Sizeof {
                        is_type: true,
                        ty: tp.ty,
                        struct_id: tp.struct_id,
                        fn_sig: None,
                        operand: None,
                    }
                } else {
                    let inner = self.parse_expression()?;
                    ExprKind::Sizeof {
                        is_type: false,
                        ty: TypeKind::Void,
                        struct_id: -1,
                        fn_sig: None,
                        operand: Some(Box::new(inner)),
                    }
                };
                if !self.expect(TokenType::RParen, "expected ')'") {
                    return None;
                }
                return Some(Expr::new(kind, loc));
            } else {
                let inner = self.parse_unary()?;
                return Some(Expr::new(
                    ExprKind::Sizeof {
                        is_type: false,
                        ty: TypeKind::Void,
                        struct_id: -1,
                        fn_sig: None,
                        operand: Some(Box::new(inner)),
                    },
                    loc,
                ));
            }
        }

        if self.check(TokenType::PlusPlus) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::PreInc,
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }
        if self.check(TokenType::MinusMinus) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::PreDec,
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }
        if self.check(TokenType::Minus) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }
        if self.check(TokenType::Bang) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::LogNot,
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }
        if self.check(TokenType::Tilde) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::BitNot,
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }
        if self.check(TokenType::Ampersand) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Addr {
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }
        if self.check(TokenType::Star) {
            let loc = Span {
                line: self.current.line,
                column: self.current.column,
                end_line: 0,
                end_column: 0,
            };
            self.advance();
            let opnd = self.parse_unary()?;
            return Some(Expr::new(
                ExprKind::Deref {
                    operand: Box::new(opnd),
                },
                loc,
            ));
        }

        let mut primary = self.parse_primary()?;
        while self.check(TokenType::LBracket)
            || self.check(TokenType::Dot)
            || self.check(TokenType::Arrow)
        {
            if self.check(TokenType::LBracket) {
                self.advance();
                let idx = self.parse_expression()?;
                if !self.expect(TokenType::RBracket, "expected ']'") {
                    return None;
                }
                let loc = primary.loc;
                primary = Expr::new(
                    ExprKind::Index {
                        base: Box::new(primary),
                        index: Box::new(idx),
                    },
                    loc,
                );
            } else {
                let arrow = self.check(TokenType::Arrow);
                self.advance();
                if !self.check(TokenType::Identifier) {
                    let tok = self.current.clone();
                    self.error(
                        if arrow {
                            "Expected member name after '->'"
                        } else {
                            "Expected member name after '.'"
                        },
                        &tok,
                    );
                    return None;
                }
                if arrow {
                    let deref_loc = primary.loc;
                    primary = Expr::new(
                        ExprKind::Deref {
                            operand: Box::new(primary),
                        },
                        deref_loc,
                    );
                }
                let loc = primary.loc;
                let field = token_text(&self.current);
                self.advance();
                primary = Expr::new(
                    ExprKind::Member {
                        base: Box::new(primary),
                        field,
                    },
                    loc,
                );
            }
        }
        if self.check(TokenType::PlusPlus) {
            let loc = primary.loc;
            self.advance();
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::PostInc,
                    operand: Box::new(primary),
                },
                loc,
            ));
        }
        if self.check(TokenType::MinusMinus) {
            let loc = primary.loc;
            self.advance();
            return Some(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::PostDec,
                    operand: Box::new(primary),
                },
                loc,
            ));
        }
        Some(primary)
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        let loc = Span {
            line: self.current.line,
            column: self.current.column,
            end_line: self.current.line,
            end_column: self.current.column + self.current.lexeme.len(),
        };

        if self.check(TokenType::Integer) {
            let tok = self.current.clone();
            self.advance();
            let v = match parse_int_literal(&tok) {
                Some(v) => v,
                None => {
                    self.error("Invalid integer literal", &tok);
                    0
                }
            };
            return Some(Expr::new(
                ExprKind::Int {
                    value: v as i64,
                    ty: int_literal_type(&tok),
                },
                token_loc(&tok),
            ));
        }
        if self.check(TokenType::Floating) {
            let tok = self.current.clone();
            self.advance();
            let text = token_text(&tok);
            let mut is_float = false;
            let mut parse_text = text;
            if let Some(last) = parse_text.as_bytes().last()
                && (*last == b'f' || *last == b'F')
            {
                is_float = true;
                parse_text.pop();
            }
            let value = parse_text.parse::<f64>().unwrap_or(0.0);
            return Some(Expr::new(
                ExprKind::Real { value, is_float },
                token_loc(&tok),
            ));
        }
        if self.check(TokenType::String) {
            let tok = self.current.clone();
            self.advance();
            let lex = tok.lexeme.as_slice();
            let len = lex.len();
            let mut start = 0usize;
            let mut end = len;
            if len >= 2 && byte_at(lex, 0) == b'"' && byte_at(lex, len - 1) == b'"' {
                start = 1;
                end = len - 1;
            }
            let mut out: Vec<u8> = Vec::new();
            let mut i = start;
            while i < end {
                let b = byte_at(lex, i);
                if b == b'\\' && i + 1 < end {
                    let c = byte_at(lex, i + 1);
                    match c {
                        b'n' => {
                            out.push(b'\n');
                            i += 2;
                            continue;
                        }
                        b't' => {
                            out.push(b'\t');
                            i += 2;
                            continue;
                        }
                        b'r' => {
                            out.push(b'\r');
                            i += 2;
                            continue;
                        }
                        b'0' => {
                            out.push(0);
                            i += 2;
                            continue;
                        }
                        b'\\' => {
                            out.push(b'\\');
                            i += 2;
                            continue;
                        }
                        b'"' => {
                            out.push(b'"');
                            i += 2;
                            continue;
                        }
                        _ => {
                            out.push(b);
                            i += 1;
                        }
                    }
                } else {
                    out.push(b);
                    i += 1;
                }
            }
            let value = String::from_utf8_lossy(&out).into_owned();
            return Some(Expr::new(ExprKind::String { value }, token_loc(&tok)));
        }
        if self.check(TokenType::KeywordTrue) {
            self.advance();
            return Some(Expr::new(ExprKind::Bool { value: true }, loc));
        }
        if self.check(TokenType::KeywordFalse) {
            self.advance();
            return Some(Expr::new(ExprKind::Bool { value: false }, loc));
        }
        if self.check(TokenType::Char) {
            let tok = self.current.clone();
            self.advance();
            let lex = tok.lexeme.as_slice();
            let len = lex.len();
            let mut v: i32 = 0;
            if len >= 3 && byte_at(lex, 0) == b'\'' && byte_at(lex, len - 1) == b'\'' {
                if byte_at(lex, 1) == b'\\' && len >= 4 {
                    v = match byte_at(lex, 2) {
                        b'n' => b'\n' as i32,
                        b't' => b'\t' as i32,
                        b'r' => b'\r' as i32,
                        b'0' => 0,
                        b'\\' => b'\\' as i32,
                        b'\'' => b'\'' as i32,
                        b'"' => b'"' as i32,
                        other => other as i32,
                    };
                } else {
                    v = byte_at(lex, 1) as i32;
                }
            }
            return Some(Expr::new(ExprKind::Char { value: v }, token_loc(&tok)));
        }
        if self.check(TokenType::Identifier) {
            let tok = self.current.clone();
            let name = token_text(&tok);
            self.advance();
            if self.check(TokenType::LParen) {
                self.advance();
                let mut args: Vec<Expr> = Vec::new();
                if !self.check(TokenType::RParen) {
                    loop {
                        let arg = self.parse_expression()?;
                        args.push(arg);
                        if !self.match_tok(TokenType::Comma) {
                            break;
                        }
                    }
                }
                if !self.expect(TokenType::RParen, "expected ')'") {
                    return None;
                }
                return Some(Expr::new(
                    ExprKind::Call { callee: name, args },
                    token_loc(&tok),
                ));
            }
            return Some(Expr::new(ExprKind::Ident { name }, token_loc(&tok)));
        }
        if self.check(TokenType::LParen) {
            self.advance();
            let e = self.parse_expression()?;
            if !self.expect(TokenType::RParen, "expected ')'") {
                return None;
            }
            return Some(e);
        }

        let tok = self.current.clone();
        self.error("Expected expression", &tok);
        None
    }
}
