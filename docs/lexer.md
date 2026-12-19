# Lexer

The lexer lives in `src/lexer/`. This document defines the accepted tokens and lexical errors. When a rule changes, update `tests/lexer.rs` in the same commit.

## Model

- Input is a byte slice produced by the preprocessor. The lexer is byte-oriented: bytes at or above `0x80` are invalid characters; UTF-8 identifiers are not supported yet.
- Each `Token` owns its lexeme as `Vec<u8>`.
- Positions are 1-based. `line` counts `\n`; `column` counts bytes on the current line. Tabs advance the column by one. `\r` is whitespace, so CRLF input works.
- A token start position is captured before its first byte is consumed.
- `peek_token()` scans at most one token ahead and caches it. `next_token()` consumes the cache before scanning. `is_at_end()` reports whether bytes remain, not whether the next token is EOF.
- An empty line produces no bytes and passes through as an empty line.

## Trivia

Trivia produces no tokens, but positions remain accurate.

| Item | Rule |
|------|------|
| Whitespace | Space, tab, LF, CR, VT (`\v`), FF (`\f`) |
| Line comment | `//` through the end of the line |
| Block comment | `/*` ... `*/`; not nested; may span lines |

An unterminated block comment is an error anchored at its opening `/*`, not at end of input.

## Tokens

### Keywords

```text
bool     break  case   char   continue default
do       double else   false  float    for
goto     if     int    long   return   short
signed   size_t sizeof struct switch   true
typedef  unsigned void  while
```

A keyword must match the full identifier text. `intx`, `return0`, and `_int` are identifiers.

### Identifiers

Identifiers match `[A-Za-z_][A-Za-z0-9_]*`.

### Integers

Decimal literals match `[0-9]+`. The lexer also accepts hexadecimal (`0x`/`0X`) and binary (`0b`/`0B`) prefixes. Leading zeros are allowed (`007` is one token).

A letter or underscore immediately after the digits is an error (`invalid_number_suffix`). The lexer consumes the full run so the diagnostic shows it; `123abc` is reported instead of splitting into `123` and `abc`.

Integer suffixes are part of the lexeme:

- `u`/`U`: unsigned
- `l`/`L`: long
- `ul`, `lu`, `UL`, `LU`, and case variants: unsigned long
- `ll`/`LL`: long long
- `ull`, `llu`, and case variants: unsigned long long

The parser decodes decimal, hexadecimal, and binary literals, selecting the base from the prefix.

### Floating point

Decimal forms include `1.5`, `1e3`, and `2.5f`. The `f`/`F` suffix selects single precision.

### Characters

Character literals are single-quoted and single-line, for example `'a'`. Character escapes follow string escapes. Multi-character constants have no special handling.

### Strings

String literals are double-quoted and single-line. The raw lexeme includes both quotes; the parser decodes escapes. Accepted escapes:

```text
\n  \t  \r  \\  \"  \0  \'
```

An invalid escape is an error anchored at the offending backslash. The lexer still consumes through the closing quote so scanning can continue. A newline or end of input before the closing quote produces an `UnterminatedString` error anchored at the opening quote.

### Punctuation and operators

| Lexeme | Token kind | Lexeme | Token kind |
|--------|------------|--------|------------|
| `(` | `LPAREN` | `)` | `RPAREN` |
| `{` | `LBRACE` | `}` | `RBRACE` |
| `[` | `LBRACKET` | `]` | `RBRACKET` |
| `;` | `SEMICOLON` | `,` | `COMMA` |
| `.` | `DOT` | `->` | `ARROW` |
| `=` | `ASSIGN` | `+` | `PLUS` |
| `-` | `MINUS` | `*` | `STAR` |
| `/` | `SLASH` | `%` | `PERCENT` |
| `!` | `BANG` | `<` | `LESS` |
| `>` | `GREATER` | `==` | `EQUAL_EQUAL` |
| `!=` | `BANG_EQUAL` | `<=` | `LESS_EQUAL` |
| `>=` | `GREATER_EQUAL` | `&&` | `AMP_AMP` |
| `\|\|` | `PIPE_PIPE` | `&` | `AMPERSAND` |
| `\|` | `PIPE` | `^` | `CARET` |
| `~` | `TILDE` | `<<` | `LESS_LESS` |
| `>>` | `GREATER_GREATER` | `?` | `QUESTION` |
| `:` | `COLON` | `++` | `PLUS_PLUS` |
| `--` | `MINUS_MINUS` | `+=` | `PLUS_EQUAL` |
| `-=` | `MINUS_EQUAL` | `*=` | `STAR_EQUAL` |
| `/=` | `SLASH_EQUAL` | `%=` | `PERCENT_EQUAL` |
| `<<=` | `LESS_LESS_EQUAL` | `>>=` | `GREATER_GREATER_EQUAL` |
| `&=` | `AMPERSAND_EQUAL` | `\|=` | `PIPE_EQUAL` |
| `^=` | `CARET_EQUAL` | `#defined` | `DEFINED` |

A slash starts a comment when followed by `/` or `*`; otherwise it is division. A lone `&` or `|` is a bitwise operator.

### Not implemented

Character literals wider than one byte and hexadecimal floating-point literals are not supported.

## Errors and recovery

The lexer reports errors as tokens with `TokenType::Error` and a `TokenError` value. Scanning continues after every error. Each token consumes at least one byte, so the scan always terminates.

| Error kind | Reported at | Lexeme |
|------------|-------------|--------|
| `InvalidCharacter` | Offending byte | That byte |
| `InvalidNumberSuffix` | First digit | Digits and suffix |
| `InvalidEscape` | Backslash | Backslash and escaped byte |
| `InvalidCharEscape` | Backslash | Backslash and escaped byte |
| `UnterminatedString` | Opening quote | Quote through line end |
| `UnterminatedChar` | Opening quote | Quote through line end |
| `UnterminatedComment` | Opening `/*` | Comment through EOF |

`traceyc` renders each error through the diagnostic engine:

```text
path/to/file.trc:3:14: error Invalid character in source
    ...
    ^
```

The driver stops after `MAX_LEXER_ERRORS` (10) errors per file and exits with status 1 if any lexical error was reported.

## Testing

`tests/lexer.rs` covers token shapes, positions, errors, and a deterministic fuzz-lite case over arbitrary bytes.

```bash
cargo test --test lexer
```
