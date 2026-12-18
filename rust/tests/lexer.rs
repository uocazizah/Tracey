#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use tracey::lexer::{
    Lexer, Token, TokenError, TokenType, token_error_string, token_is_error, token_print_error,
    token_type_string,
};

fn lex_all(src: &[u8]) -> Vec<Token> {
    let mut lexer = Lexer::new(src);
    let mut tokens = Vec::new();
    let limit = src.len() + 2;
    while tokens.len() < limit {
        let token = lexer.next_token();
        let is_eof = token.kind == TokenType::Eof;
        tokens.push(token);
        if is_eof {
            break;
        }
    }
    tokens
}

fn dump_types(src: &str) -> String {
    let tokens = lex_all(src.as_bytes());
    tokens
        .iter()
        .map(|t| token_type_string(t.kind))
        .collect::<Vec<_>>()
        .join(" ")
}

fn lexeme_is(token: &Token, text: &str) -> bool {
    token.lexeme == text.as_bytes()
}

#[test]
fn basic_program_tokenizes() {
    assert_eq!(
        dump_types("int main() {\n    return 0;\n}"),
        "KEYWORD_INT IDENTIFIER LPAREN RPAREN LBRACE KEYWORD_RETURN INTEGER SEMICOLON RBRACE EOF"
    );
}

#[test]
fn line_and_column_tracking() {
    let tokens = lex_all(b"ab\n  cd\r\nef");
    assert_eq!(tokens.len(), 4);
    assert!(lexeme_is(&tokens[0], "ab"));
    assert_eq!(tokens[0].line, 1);
    assert_eq!(tokens[0].column, 1);
    assert!(lexeme_is(&tokens[1], "cd"));
    assert_eq!(tokens[1].line, 2);
    assert_eq!(tokens[1].column, 3);
    assert!(lexeme_is(&tokens[2], "ef"));
    assert_eq!(tokens[2].line, 3);
    assert_eq!(tokens[2].column, 1);
    assert_eq!(tokens[3].kind, TokenType::Eof);
    assert_eq!(tokens[3].line, 3);
    assert_eq!(tokens[3].column, 3);
}

#[test]
fn tabs_count_as_one_column() {
    let tokens = lex_all(b"\tx");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].column, 2);
}

#[test]
fn empty_and_whitespace_only_input() {
    assert_eq!(dump_types(""), "EOF");
    assert_eq!(dump_types("   \t\r\n  "), "EOF");
    let tokens = lex_all(b"");
    assert_eq!(tokens[0].line, 1);
    assert_eq!(tokens[0].column, 1);
}

#[test]
fn vertical_tab_and_form_feed_are_whitespace() {
    assert_eq!(dump_types("x\x0by"), "IDENTIFIER IDENTIFIER EOF");
    assert_eq!(dump_types("x\x0cy"), "IDENTIFIER IDENTIFIER EOF");
    let tokens = lex_all(b"x\x0by");
    assert_eq!(tokens.len(), 3);
    assert_eq!(tokens[1].column, 3);
}

#[test]
fn keywords() {
    assert_eq!(
        dump_types("int return void bool true false if else while"),
        "KEYWORD_INT KEYWORD_RETURN KEYWORD_VOID KEYWORD_BOOL KEYWORD_TRUE KEYWORD_FALSE KEYWORD_IF KEYWORD_ELSE KEYWORD_WHILE EOF"
    );
    assert_eq!(
        dump_types("intx _int int_ return0 while1"),
        "IDENTIFIER IDENTIFIER IDENTIFIER IDENTIFIER IDENTIFIER EOF"
    );
}

#[test]
fn identifiers() {
    assert_eq!(
        dump_types("abc _x1 A9_z"),
        "IDENTIFIER IDENTIFIER IDENTIFIER EOF"
    );
    let tokens = lex_all(b"abc");
    assert_eq!(tokens.len(), 2);
    assert!(lexeme_is(&tokens[0], "abc"));
}

#[test]
fn integers() {
    assert_eq!(dump_types("0 42 007"), "INTEGER INTEGER INTEGER EOF");
    let tokens = lex_all(b"007");
    assert!(lexeme_is(&tokens[0], "007"));
}

#[test]
fn integer_suffixes_are_lexed_as_integers() {
    let tokens = lex_all(b"1u 2U 3l 4L 5ul 6UL 7lu 8Lu 9ll 10LL 11ull 12LLU");
    assert_eq!(tokens.len(), 13);
    for token in tokens.iter().take(12) {
        assert_eq!(token.kind, TokenType::Integer);
    }
    assert!(lexeme_is(&tokens[0], "1u"));
    assert!(lexeme_is(&tokens[2], "3l"));
    assert!(lexeme_is(&tokens[4], "5ul"));
    assert!(lexeme_is(&tokens[8], "9ll"));
    assert!(lexeme_is(&tokens[10], "11ull"));
    assert_eq!(tokens[12].kind, TokenType::Eof);
}

#[test]
fn integer_with_letter_suffix_is_an_error() {
    assert_eq!(dump_types("123abc"), "ERROR EOF");
    let tokens = lex_all(b"123abc");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].error, TokenError::InvalidNumberSuffix);
    assert!(lexeme_is(&tokens[0], "123abc"));
    assert_eq!(tokens[0].line, 1);
    assert_eq!(tokens[0].column, 1);
}

#[test]
fn hex_literals_are_lexed_as_integers() {
    let tokens = lex_all(b"0x10 0XFF 0b1010 0B1111");
    assert_eq!(tokens.len(), 5);
    assert_eq!(tokens[0].kind, TokenType::Integer);
    assert!(lexeme_is(&tokens[0], "0x10"));
    assert_eq!(tokens[1].kind, TokenType::Integer);
    assert!(lexeme_is(&tokens[1], "0XFF"));
    assert_eq!(tokens[2].kind, TokenType::Integer);
    assert!(lexeme_is(&tokens[2], "0b1010"));
    assert_eq!(tokens[3].kind, TokenType::Integer);
    assert!(lexeme_is(&tokens[3], "0B1111"));
    assert_eq!(tokens[4].kind, TokenType::Eof);
}

#[test]
fn delimiters() {
    assert_eq!(
        dump_types("(){}[];,. "),
        "LPAREN RPAREN LBRACE RBRACE LBRACKET RBRACKET SEMICOLON COMMA DOT EOF"
    );
}

#[test]
fn operators() {
    assert_eq!(
        dump_types("= + - * / % ! < > == != <= >= && ||"),
        "ASSIGN PLUS MINUS STAR SLASH PERCENT BANG LESS GREATER EQUAL_EQUAL BANG_EQUAL LESS_EQUAL GREATER_EQUAL AMP_AMP PIPE_PIPE EOF"
    );
    assert_eq!(dump_types("a==b"), "IDENTIFIER EQUAL_EQUAL IDENTIFIER EOF");
    assert_eq!(dump_types("a!=b"), "IDENTIFIER BANG_EQUAL IDENTIFIER EOF");
    assert_eq!(dump_types("a<=b"), "IDENTIFIER LESS_EQUAL IDENTIFIER EOF");
    assert_eq!(dump_types("a>=b"), "IDENTIFIER GREATER_EQUAL IDENTIFIER EOF");
    assert_eq!(dump_types("a&&b"), "IDENTIFIER AMP_AMP IDENTIFIER EOF");
    assert_eq!(dump_types("a||b"), "IDENTIFIER PIPE_PIPE IDENTIFIER EOF");
}

#[test]
fn lone_pipe_is_bitwise_or_ampersand_is_address_of() {
    assert_eq!(dump_types("&"), "AMPERSAND EOF");
    assert_eq!(dump_types("|"), "PIPE EOF");
    assert_eq!(dump_types("&&&"), "AMP_AMP AMPERSAND EOF");
    assert_eq!(dump_types("&x"), "AMPERSAND IDENTIFIER EOF");
    assert_eq!(dump_types("|x"), "PIPE IDENTIFIER EOF");
    let tokens = lex_all(b"a & b");
    assert_eq!(tokens.len(), 4);
    assert_eq!(tokens[1].kind, TokenType::Ampersand);
    assert!(lexeme_is(&tokens[1], "&"));
    assert_eq!(tokens[1].column, 3);
}

#[test]
fn line_comments() {
    assert_eq!(
        dump_types("x // comment\ny"),
        "IDENTIFIER IDENTIFIER EOF"
    );
    assert_eq!(dump_types("// just a comment"), "EOF");
    assert_eq!(dump_types("x//comment"), "IDENTIFIER EOF");
    let tokens = lex_all(b"x // comment\ny");
    assert_eq!(tokens.len(), 3);
    assert_eq!(tokens[1].line, 2);
    assert_eq!(tokens[1].column, 1);
}

#[test]
fn block_comments() {
    assert_eq!(
        dump_types("x /* one\ntwo */ y"),
        "IDENTIFIER IDENTIFIER EOF"
    );
    assert_eq!(dump_types("/**/"), "EOF");
    assert_eq!(
        dump_types("/* two /* is not nested */ x"),
        "IDENTIFIER EOF"
    );
    let tokens = lex_all(b"x /* one\ntwo */ y");
    assert_eq!(tokens.len(), 3);
    assert_eq!(tokens[1].line, 2);
    assert_eq!(tokens[1].column, 8);
    assert_eq!(
        dump_types("a/* c */+/* c */b"),
        "IDENTIFIER PLUS IDENTIFIER EOF"
    );
}

#[test]
fn unterminated_block_comment() {
    assert_eq!(dump_types("/* nope"), "ERROR EOF");
    assert_eq!(dump_types("x /* nope"), "IDENTIFIER ERROR EOF");
    let tokens = lex_all(b"x\n  /* nope");
    assert_eq!(tokens.len(), 3);
    assert_eq!(tokens[1].error, TokenError::UnterminatedComment);
    assert_eq!(tokens[1].line, 2);
    assert_eq!(tokens[1].column, 3);
}

#[test]
fn slash_without_comment_is_division() {
    assert_eq!(dump_types("a / b"), "IDENTIFIER SLASH IDENTIFIER EOF");
    assert_eq!(dump_types("a/b"), "IDENTIFIER SLASH IDENTIFIER EOF");
}

#[test]
fn string_literals() {
    assert_eq!(dump_types("\"hello\""), "STRING EOF");
    assert_eq!(dump_types("\"\""), "STRING EOF");
    let tokens = lex_all(b"\"hello\"");
    assert_eq!(tokens.len(), 2);
    assert!(lexeme_is(&tokens[0], "\"hello\""));
}

#[test]
fn string_escapes() {
    assert_eq!(dump_types("\"a\\nb\""), "STRING EOF");
    assert_eq!(dump_types("\"a\\tb\""), "STRING EOF");
    assert_eq!(dump_types("\"a\\rb\""), "STRING EOF");
    assert_eq!(dump_types("\"a\\0b\""), "STRING EOF");
    assert_eq!(dump_types("\"a\\\\b\""), "STRING EOF");
    assert_eq!(dump_types("\"a\\\"b\""), "STRING EOF");
}

#[test]
fn invalid_string_escape() {
    assert_eq!(dump_types("\"a\\qb\""), "ERROR EOF");
    let tokens = lex_all(b"\"a\\qb\"");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].error, TokenError::InvalidEscape);
    assert!(lexeme_is(&tokens[0], "\\q"));
    assert_eq!(tokens[0].line, 1);
    assert_eq!(tokens[0].column, 3);
    assert_eq!(dump_types("\"a\\qb\" x"), "ERROR IDENTIFIER EOF");
}

#[test]
fn unterminated_string() {
    assert_eq!(dump_types("\"abc"), "ERROR EOF");
    let tokens = lex_all(b"\"abc");
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].error, TokenError::UnterminatedString);
    assert_eq!(tokens[0].column, 1);
    assert_eq!(dump_types("\"abc\nx"), "ERROR IDENTIFIER EOF");
    let tokens = lex_all(b"\"abc\nx");
    assert_eq!(tokens.len(), 3);
    assert_eq!(tokens[1].line, 2);
    assert_eq!(tokens[1].column, 1);
}

#[test]
fn recovery_continues_after_errors() {
    assert_eq!(
        dump_types("a @ b # c"),
        "IDENTIFIER ERROR IDENTIFIER ERROR IDENTIFIER EOF"
    );
    let tokens = lex_all(b"a @ b # c");
    assert_eq!(tokens.len(), 6);
    assert_eq!(tokens[1].error, TokenError::InvalidCharacter);
    assert!(lexeme_is(&tokens[1], "@"));
    assert_eq!(tokens[1].column, 3);
    assert_eq!(tokens[3].error, TokenError::InvalidCharacter);
    assert!(lexeme_is(&tokens[3], "#"));
    assert_eq!(tokens[3].column, 7);
}

#[test]
fn token_validity_helpers() {
    let tokens = lex_all(b"@");
    assert_eq!(tokens.len(), 2);
    assert!(token_is_error(&tokens[0]));
    assert!(!token_is_error(&tokens[1]));
    assert_eq!(token_error_string(TokenError::None), "No error");
    assert_eq!(
        token_error_string(TokenError::UnterminatedComment),
        "Unterminated block comment"
    );
}

#[test]
fn peek_does_not_consume() {
    let mut lexer = Lexer::new(b"a b");
    let peek1 = lexer.peek_token().clone();
    let peek2 = lexer.peek_token().clone();
    assert_eq!(peek1.kind, TokenType::Identifier);
    assert_eq!(peek2.kind, TokenType::Identifier);
    assert!(lexeme_is(&peek1, "a"));
    assert!(lexeme_is(&peek2, "a"));

    let next1 = lexer.next_token();
    assert_eq!(next1.kind, TokenType::Identifier);
    assert!(lexeme_is(&next1, "a"));

    let peek3 = lexer.peek_token().clone();
    assert!(lexeme_is(&peek3, "b"));

    let next2 = lexer.next_token();
    assert!(lexeme_is(&next2, "b"));

    let next3 = lexer.next_token();
    assert_eq!(next3.kind, TokenType::Eof);
    assert!(lexer.is_at_end());
}

#[test]
fn fuzz_lite_arbitrary_bytes_never_crash_or_escape_source() {
    let mut state: u64 = 0x0DDB1A5E5BAD5EED;
    let mut step = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        state
    };
    for _round in 0..200 {
        let len = ((step() >> 17) % 128) as usize;
        let mut src = vec![0u8; len];
        for b in src.iter_mut() {
            *b = ((step() >> 33) & 0xFF) as u8;
        }
        let mut lexer = Lexer::new(&src);
        let mut produced = 0usize;
        loop {
            let token = lexer.next_token();
            produced += 1;
            if token.kind == TokenType::Eof {
                break;
            }
            assert!(token.lexeme.len() <= src.len());
            assert!(produced <= len + 1);
        }
        let eof = lexer.next_token();
        assert_eq!(eof.kind, TokenType::Eof);
    }
}

#[test]
fn oversized_integer_literal_lexes_without_panic() {
    let digits = "9".repeat(5000);
    let tokens = lex_all(digits.as_bytes());
    assert_eq!(tokens.len(), 2);
    assert_eq!(tokens[0].kind, TokenType::Integer);
    assert_eq!(tokens[0].lexeme.len(), 5000);
    assert_eq!(tokens[1].kind, TokenType::Eof);
}

#[test]
fn nul_byte_is_an_invalid_character() {
    let tokens = lex_all(b"int\0x");
    assert_eq!(tokens.len(), 4);
    assert_eq!(tokens[0].kind, TokenType::KeywordInt);
    assert_eq!(tokens[1].kind, TokenType::Error);
    assert_eq!(tokens[1].error, TokenError::InvalidCharacter);
    assert_eq!(tokens[2].kind, TokenType::Identifier);
    assert_eq!(tokens[3].kind, TokenType::Eof);
}

#[test]
fn token_error_printing_formats_nonprintable_escapes() {
    let tokens = lex_all(b"a\t@");
    let out = token_print_error(&tokens[1], Some("src.trc"));
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("Error: src.trc:1:3: Invalid character in source near '@'\n"));
}
