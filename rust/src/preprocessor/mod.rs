//! Text preprocessor mirroring `general/preprocessor/`.

use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Configuration for preprocessing one source text.
#[derive(Debug, Clone)]
pub struct PreprocessConfig<'a> {
    pub include_paths: &'a [String],
    pub base_dir: Option<&'a str>,
    pub defines: &'a [String],
}

/// Result of preprocessing: expanded bytes and whether an error occurred.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreprocessResult {
    pub content: Vec<u8>,
    pub had_error: bool,
}

#[derive(Debug, Clone)]
struct Macro {
    name: Vec<u8>,
    replacement: Vec<u8>,
    params: Vec<Vec<u8>>,
    function_like: bool,
    variadic: bool,
}

#[derive(Debug, Default)]
struct MacroTable {
    items: Vec<Macro>,
}

impl MacroTable {
    fn find(&self, name: &[u8]) -> Option<usize> {
        self.items.iter().position(|m| m.name == name)
    }

    fn undef(&mut self, name: &[u8]) {
        if let Some(idx) = self.find(name) {
            self.items.remove(idx);
        }
    }

    fn define(&mut self, new_macro: Macro) {
        if let Some(idx) = self.find(&new_macro.name) {
            if let Some(slot) = self.items.get_mut(idx) {
                *slot = new_macro;
            }
        } else {
            self.items.push(new_macro);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct IfEntry {
    active: bool,
    parent_on: bool,
    saw_true: bool,
}

#[derive(Debug, Default)]
struct IfStack {
    items: Vec<IfEntry>,
}

impl IfStack {
    fn active(&self) -> bool {
        match self.items.last() {
            Some(entry) => entry.active,
            None => true,
        }
    }

    fn push(&mut self, condition: bool, parent_active: bool) {
        self.items.push(IfEntry {
            active: parent_active && condition,
            parent_on: parent_active,
            saw_true: condition,
        });
    }

    fn pop(&mut self) {
        self.items.pop();
    }
}

#[inline]
fn slice(s: &[u8], start: usize, end: usize) -> &[u8] {
    s.get(start..end).unwrap_or(&[])
}

#[inline]
fn byte_at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

fn is_id_start(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_uppercase() || c == b'_'
}

fn is_id_cont(c: u8) -> bool {
    is_id_start(c) || c.is_ascii_digit()
}

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | 0x0b | 0x0c)
}

fn trim_bytes(s: &[u8]) -> Vec<u8> {
    let mut start = 0usize;
    let mut end = s.len();
    while start < end && is_space(byte_at(s, start)) {
        start += 1;
    }
    while end > start && is_space(byte_at(s, end - 1)) {
        end -= 1;
    }
    slice(s, start, end).to_vec()
}

fn write_err(err: &mut dyn Write, bytes: &[u8]) {
    let _ = err.write_all(bytes);
}

/* ------------------------------------------------------------------ */
/* Path helpers                                                       */
/* ------------------------------------------------------------------ */

fn join_path(dir: &[u8], name: &[u8]) -> Vec<u8> {
    if dir.is_empty() {
        return name.to_vec();
    }
    let mut out = dir.to_vec();
    if out.last() != Some(&b'/') {
        out.push(b'/');
    }
    out.extend_from_slice(name);
    out
}

fn path_from_bytes(path: &[u8]) -> &Path {
    Path::new(std::ffi::OsStr::from_bytes(path))
}

fn file_exists(path: &[u8]) -> bool {
    std::fs::File::open(path_from_bytes(path)).is_ok()
}

fn read_file_all(path: &[u8]) -> Option<Vec<u8>> {
    let data = std::fs::read(path_from_bytes(path)).ok()?;
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    Some(slice(&data, 0, end).to_vec())
}

fn dirname_dup(path: &[u8]) -> Vec<u8> {
    match path.iter().rposition(|&b| b == b'/') {
        Some(pos) => slice(path, 0, pos).to_vec(),
        None => b".".to_vec(),
    }
}

/* ------------------------------------------------------------------ */
/* Macro expansion                                                    */
/* ------------------------------------------------------------------ */

fn split_macro_args(text: &[u8], open_paren: usize) -> (Vec<Vec<u8>>, usize) {
    let len = text.len();
    let mut i = open_paren.saturating_add(1);
    let mut depth = 1i32;
    let mut args: Vec<Vec<u8>> = Vec::new();
    let mut seg_start = i;

    while i < len && depth > 0 {
        let c = byte_at(text, i);
        if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                args.push(slice(text, seg_start, i).to_vec());
                i = i.saturating_add(1);
                break;
            }
        } else if c == b',' && depth == 1 {
            args.push(slice(text, seg_start, i).to_vec());
            seg_start = i.saturating_add(1);
        }
        i = i.saturating_add(1);
    }

    if depth > 0 {
        args.push(slice(text, seg_start, len).to_vec());
        i = len;
    }

    (args, i)
}

fn instantiate_function_macro(macro_def: &Macro, args: &[Vec<u8>]) -> Vec<u8> {
    let param_count = macro_def.params.len();
    let argc = args.len();
    let mut argvals: Vec<Vec<u8>> = vec![Vec::new(); param_count];

    if macro_def.variadic && param_count > 0 {
        let variadic_index = param_count - 1;
        if argc > param_count {
            let mut joined = Vec::new();
            for (k, arg) in args.iter().enumerate().skip(variadic_index) {
                if k > variadic_index {
                    joined.extend_from_slice(b", ");
                }
                let trimmed = trim_bytes(arg);
                joined.extend_from_slice(&trimmed);
            }
            for i in 0..variadic_index {
                if let Some(a) = args.get(i)
                    && let Some(slot) = argvals.get_mut(i)
                {
                    *slot = trim_bytes(a);
                }
            }
            if let Some(slot) = argvals.get_mut(variadic_index) {
                *slot = trim_bytes(&joined);
            }
        } else {
            for i in 0..param_count {
                if let Some(slot) = argvals.get_mut(i) {
                    *slot = match args.get(i) {
                        Some(a) => trim_bytes(a),
                        None => Vec::new(),
                    };
                }
            }
        }
    } else {
        for i in 0..param_count {
            if let Some(slot) = argvals.get_mut(i) {
                *slot = match args.get(i) {
                    Some(a) => trim_bytes(a),
                    None => Vec::new(),
                };
            }
        }
    }

    let repl = macro_def.replacement.as_slice();
    let rlen = repl.len();
    let mut out: Vec<u8> = Vec::new();
    let mut k = 0usize;
    let mut paste_pending = false;

    while k < rlen {
        let c = byte_at(repl, k);

        if c == b'#' {
            if k + 1 < rlen && byte_at(repl, k + 1) == b'#' {
                while out.last().is_some_and(|&b| is_space(b)) {
                    out.pop();
                }
                paste_pending = true;
                k += 2;
                while k < rlen && is_space(byte_at(repl, k)) {
                    k += 1;
                }
                continue;
            }

            let mut j = k + 1;
            while j < rlen && is_space(byte_at(repl, j)) {
                j += 1;
            }
            if j < rlen && is_id_start(byte_at(repl, j)) {
                let start = j;
                while j < rlen && is_id_cont(byte_at(repl, j)) {
                    j += 1;
                }
                let pname = slice(repl, start, j);
                let pidx = macro_def
                    .params
                    .iter()
                    .position(|p| p.as_slice() == pname);
                if let Some(pidx) = pidx {
                    out.push(b'"');
                    if let Some(arg) = argvals.get(pidx) {
                        for &ch in arg {
                            match ch {
                                b'\\' | b'"' => {
                                    out.push(b'\\');
                                    out.push(ch);
                                }
                                b'\n' => out.extend_from_slice(b"\\n"),
                                _ => out.push(ch),
                            }
                        }
                    }
                    out.push(b'"');
                    k = j;
                    paste_pending = false;
                    continue;
                }
            }

            out.push(b'#');
            k += 1;
            paste_pending = false;
            continue;
        }

        if is_space(c) {
            if paste_pending {
                k += 1;
                continue;
            }
            out.push(b' ');
            k += 1;
            continue;
        }

        if is_id_start(c) {
            let start = k;
            while k < rlen && is_id_cont(byte_at(repl, k)) {
                k += 1;
            }
            let name = slice(repl, start, k);
            let pidx = macro_def
                .params
                .iter()
                .position(|p| p.as_slice() == name);
            match pidx {
                Some(pidx) => {
                    if let Some(arg) = argvals.get(pidx) {
                        out.extend_from_slice(arg);
                    }
                }
                None => out.extend_from_slice(name),
            }
            paste_pending = false;
            continue;
        }

        out.push(c);
        k += 1;
        paste_pending = false;
    }

    out
}

fn expand_macros(text: &[u8], table: &MacroTable, depth: &mut i32) -> Vec<u8> {
    let len = text.len();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;

    *depth += 1;
    if *depth > 64 {
        return text.to_vec();
    }

    while i < len {
        let c = byte_at(text, i);

        if c == b'"' || c == b'\'' {
            let quote = c;
            out.push(byte_at(text, i));
            i += 1;
            while i < len {
                out.push(byte_at(text, i));
                if byte_at(text, i) == b'\\' && i + 1 < len {
                    i += 1;
                    out.push(byte_at(text, i));
                } else if byte_at(text, i) == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if is_id_start(c) {
            let start = i;
            while i < len && is_id_cont(byte_at(text, i)) {
                i += 1;
            }
            let name = slice(text, start, i);
            let midx = table.find(name);

            if let Some(m) = midx.and_then(|idx| table.items.get(idx)) {
                if m.function_like {
                    let mut j = i;
                    while j < len && is_space(byte_at(text, j)) {
                        j += 1;
                    }
                    if j < len && byte_at(text, j) == b'(' {
                        let (args, end_pos) = split_macro_args(text, j);
                        let instantiated = instantiate_function_macro(m, &args);
                        let expanded = expand_macros(&instantiated, table, depth);
                        out.extend_from_slice(&expanded);
                        i = end_pos;
                        continue;
                    }
                }
                if !m.function_like {
                    let replacement = m.replacement.clone();
                    let expanded = expand_macros(&replacement, table, depth);
                    out.extend_from_slice(&expanded);
                    continue;
                }
            }

            out.extend_from_slice(slice(text, start, i));
            continue;
        }

        out.push(c);
        i += 1;
    }

    *depth -= 1;
    out
}

/* ------------------------------------------------------------------ */
/* Directive evaluation                                               */
/* ------------------------------------------------------------------ */

fn is_defined_builtin(name: &[u8]) -> bool {
    matches!(
        name,
        b"__GNUC__" | b"__GNUC_MINOR__" | b"__GNUC_PATCHLEVEL__" | b"__SIZE_TYPE__"
    )
}

fn eval_defined(name: &[u8], table: &MacroTable) -> bool {
    table.find(name).is_some() || is_defined_builtin(name)
}

fn replace_defined(text: &[u8], table: &MacroTable) -> Vec<u8> {
    let len = text.len();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;

    while i < len {
        if is_id_start(byte_at(text, i)) {
            let start = i;
            while i < len && is_id_cont(byte_at(text, i)) {
                i += 1;
            }
            let name = slice(text, start, i);
            if name == b"defined" {
                while i < len && is_space(byte_at(text, i)) {
                    i += 1;
                }
                let mname: Vec<u8>;
                if i < len && byte_at(text, i) == b'(' {
                    i += 1;
                    while i < len && is_space(byte_at(text, i)) {
                        i += 1;
                    }
                    let nstart = i;
                    while i < len && is_id_cont(byte_at(text, i)) {
                        i += 1;
                    }
                    mname = slice(text, nstart, i).to_vec();
                    while i < len && is_space(byte_at(text, i)) {
                        i += 1;
                    }
                    if i < len && byte_at(text, i) == b')' {
                        i += 1;
                    }
                } else {
                    let nstart = i;
                    while i < len && is_id_cont(byte_at(text, i)) {
                        i += 1;
                    }
                    mname = slice(text, nstart, i).to_vec();
                }
                let val: &[u8] = if eval_defined(&mname, table) {
                    b"1"
                } else {
                    b"0"
                };
                out.extend_from_slice(val);
                continue;
            }
            out.extend_from_slice(name);
            continue;
        }
        out.push(byte_at(text, i));
        i += 1;
    }
    out
}

struct CondParser<'a> {
    text: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> CondParser<'a> {
    fn new(text: &'a [u8]) -> Self {
        CondParser {
            text,
            pos: 0,
            depth: 0,
        }
    }

    fn at(&self, pos: usize) -> u8 {
        byte_at(self.text, pos)
    }

    fn skip_ws(&mut self) {
        loop {
            let c = self.at(self.pos);
            if c != 0 && is_space(c) {
                self.pos += 1;
                continue;
            }
            if c == b'/' && self.at(self.pos + 1) == b'/' {
                self.pos += 2;
                while self.at(self.pos) != 0 && self.at(self.pos) != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if c == b'/' && self.at(self.pos + 1) == b'*' {
                self.pos += 2;
                while self.at(self.pos) != 0
                    && !(self.at(self.pos) == b'*' && self.at(self.pos + 1) == b'/')
                {
                    self.pos += 1;
                }
                if self.at(self.pos) != 0 {
                    self.pos += 2;
                }
                continue;
            }
            break;
        }
    }

    fn parse_escape(&mut self) -> i64 {
        let c = self.at(self.pos);
        if c == 0 {
            return 0;
        }
        self.pos += 1;
        match c {
            b'n' => b'\n' as i64,
            b't' => b'\t' as i64,
            b'r' => b'\r' as i64,
            b'0' => 0,
            b'a' => 0x07,
            b'b' => 0x08,
            b'f' => 0x0c,
            b'v' => 0x0b,
            b'\\' => b'\\' as i64,
            b'\'' => b'\'' as i64,
            b'"' => b'"' as i64,
            b'x' => {
                let mut value: i64 = 0;
                let mut digits = 0;
                while digits < 2 {
                    let h = self.at(self.pos);
                    let d = if h.is_ascii_digit() {
                        Some(h - b'0')
                    } else if (b'a'..=b'f').contains(&h) {
                        Some(h - b'a' + 10)
                    } else if (b'A'..=b'F').contains(&h) {
                        Some(h - b'A' + 10)
                    } else {
                        None
                    };
                    let Some(d) = d else { break };
                    value = value * 16 + d as i64;
                    self.pos += 1;
                    digits += 1;
                }
                value
            }
            _ => c as i64,
        }
    }

    fn parse_char(&mut self) -> i64 {
        let mut value: i64 = 0;
        self.pos += 1;
        if self.at(self.pos) == b'\\' {
            self.pos += 1;
            value = self.parse_escape();
        } else if self.at(self.pos) != 0 && self.at(self.pos) != b'\'' {
            value = self.at(self.pos) as i64;
            self.pos += 1;
        }
        while self.at(self.pos) != 0 && self.at(self.pos) != b'\'' {
            self.pos += 1;
        }
        if self.at(self.pos) == b'\'' {
            self.pos += 1;
        }
        value
    }

    fn parse_number(&mut self) -> i64 {
        let len = self.text.len();
        let start = self.pos;
        if start >= len {
            self.pos = self.pos.saturating_add(1);
            return 0;
        }
        let first = self.at(start);
        let mut base: u64 = 10;
        let mut pos = start;
        if first == b'0' {
            let second = self.at(start + 1);
            let third = self.at(start + 2);
            let third_hex = third.is_ascii_digit()
                || (b'a'..=b'f').contains(&third)
                || (b'A'..=b'F').contains(&third);
            if (second == b'x' || second == b'X') && third_hex {
                base = 16;
                pos = start + 2;
            } else {
                base = 8;
                pos = start + 1;
            }
        }

        let mut value: u64 = 0;
        let mut saturated = false;
        let mut digits = 0usize;
        loop {
            let ch = self.at(pos);
            let d = match base {
                10 => {
                    if ch.is_ascii_digit() {
                        Some((ch - b'0') as u64)
                    } else {
                        None
                    }
                }
                8 => {
                    if (b'0'..=b'7').contains(&ch) {
                        Some((ch - b'0') as u64)
                    } else {
                        None
                    }
                }
                16 => {
                    if ch.is_ascii_digit() {
                        Some((ch - b'0') as u64)
                    } else if (b'a'..=b'f').contains(&ch) {
                        Some((ch - b'a' + 10) as u64)
                    } else if (b'A'..=b'F').contains(&ch) {
                        Some((ch - b'A' + 10) as u64)
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some(d) = d else { break };
            if !saturated {
                match value.checked_mul(base).and_then(|v| v.checked_add(d)) {
                    Some(v) => value = v,
                    None => {
                        saturated = true;
                        value = u64::MAX;
                    }
                }
            }
            digits += 1;
            pos += 1;
        }

        if digits == 0 && base == 10 {
            self.pos = self.pos.saturating_add(1);
            return 0;
        }

        self.pos = pos.min(len);
        while matches!(self.at(self.pos), b'u' | b'U' | b'l' | b'L') {
            self.pos += 1;
        }
        value as i64
    }

    fn parse_primary(&mut self) -> i64 {
        self.depth += 1;
        let result = if self.depth > 256 {
            if self.pos < self.text.len() {
                self.pos += 1;
            }
            0
        } else {
            self.parse_primary_inner()
        };
        self.depth -= 1;
        result
    }

    fn parse_primary_inner(&mut self) -> i64 {
        self.skip_ws();
        let c = self.at(self.pos);

        if c == b'(' {
            self.pos += 1;
            let value = self.parse_or();
            self.skip_ws();
            if self.at(self.pos) == b')' {
                self.pos += 1;
            }
            return value;
        }
        if c == b'!' {
            self.pos += 1;
            return i64::from(self.parse_primary() == 0);
        }
        if c == b'~' {
            self.pos += 1;
            return !self.parse_primary();
        }
        if c == b'-' {
            self.pos += 1;
            return self.parse_primary().wrapping_neg();
        }
        if c == b'+' {
            self.pos += 1;
            return self.parse_primary();
        }
        if c == b'\'' {
            return self.parse_char();
        }
        if c.is_ascii_digit() {
            return self.parse_number();
        }
        if is_id_start(c) {
            while is_id_cont(self.at(self.pos)) {
                self.pos += 1;
            }
            return 0;
        }
        if c != 0 {
            self.pos += 1;
        }
        0
    }

    fn parse_mul(&mut self) -> i64 {
        let mut value = self.parse_primary();
        loop {
            self.skip_ws();
            let c = self.at(self.pos);
            if c == b'*' {
                self.pos += 1;
                value = value.wrapping_mul(self.parse_primary());
            } else if c == b'/' {
                self.pos += 1;
                let rhs = self.parse_primary();
                value = if rhs == 0 || (value == i64::MIN && rhs == -1) {
                    0
                } else {
                    value / rhs
                };
            } else if c == b'%' {
                self.pos += 1;
                let rhs = self.parse_primary();
                value = if rhs == 0 || (value == i64::MIN && rhs == -1) {
                    0
                } else {
                    value % rhs
                };
            } else {
                break;
            }
        }
        value
    }

    fn parse_add(&mut self) -> i64 {
        let mut value = self.parse_mul();
        loop {
            self.skip_ws();
            let c = self.at(self.pos);
            if c == b'+' {
                self.pos += 1;
                value = value.wrapping_add(self.parse_mul());
            } else if c == b'-' {
                self.pos += 1;
                value = value.wrapping_sub(self.parse_mul());
            } else {
                break;
            }
        }
        value
    }

    fn shift_left(a: i64, b: i64) -> i64 {
        if !(0..64).contains(&b) {
            0
        } else {
            ((a as u64) << (b as u32)) as i64
        }
    }

    fn shift_right(a: i64, b: i64) -> i64 {
        if b < 0 {
            0
        } else if b >= 64 {
            if a < 0 { -1 } else { 0 }
        } else {
            a >> (b as u32)
        }
    }

    fn parse_shift(&mut self) -> i64 {
        let mut value = self.parse_add();
        loop {
            self.skip_ws();
            let c = self.at(self.pos);
            if c == b'<' && self.at(self.pos + 1) == b'<' {
                self.pos += 2;
                let rhs = self.parse_add();
                value = Self::shift_left(value, rhs);
            } else if c == b'>' && self.at(self.pos + 1) == b'>' {
                self.pos += 2;
                let rhs = self.parse_add();
                value = Self::shift_right(value, rhs);
            } else {
                break;
            }
        }
        value
    }

    fn parse_relational(&mut self) -> i64 {
        let mut value = self.parse_shift();
        loop {
            self.skip_ws();
            let c = self.at(self.pos);
            if c == b'<' && self.at(self.pos + 1) == b'=' {
                self.pos += 2;
                value = i64::from(value <= self.parse_shift());
            } else if c == b'>' && self.at(self.pos + 1) == b'=' {
                self.pos += 2;
                value = i64::from(value >= self.parse_shift());
            } else if c == b'<' && self.at(self.pos + 1) != b'<' {
                self.pos += 1;
                value = i64::from(value < self.parse_shift());
            } else if c == b'>' && self.at(self.pos + 1) != b'>' {
                self.pos += 1;
                value = i64::from(value > self.parse_shift());
            } else {
                break;
            }
        }
        value
    }

    fn parse_equality(&mut self) -> i64 {
        let mut value = self.parse_relational();
        loop {
            self.skip_ws();
            let c = self.at(self.pos);
            if c == b'=' && self.at(self.pos + 1) == b'=' {
                self.pos += 2;
                value = i64::from(value == self.parse_relational());
            } else if c == b'!' && self.at(self.pos + 1) == b'=' {
                self.pos += 2;
                value = i64::from(value != self.parse_relational());
            } else {
                break;
            }
        }
        value
    }

    fn parse_bit_and(&mut self) -> i64 {
        let mut value = self.parse_equality();
        loop {
            self.skip_ws();
            if self.at(self.pos) == b'&' && self.at(self.pos + 1) != b'&' {
                self.pos += 1;
                value &= self.parse_equality();
            } else {
                break;
            }
        }
        value
    }

    fn parse_bit_xor(&mut self) -> i64 {
        let mut value = self.parse_bit_and();
        loop {
            self.skip_ws();
            if self.at(self.pos) == b'^' {
                self.pos += 1;
                value ^= self.parse_bit_and();
            } else {
                break;
            }
        }
        value
    }

    fn parse_bit_or(&mut self) -> i64 {
        let mut value = self.parse_bit_xor();
        loop {
            self.skip_ws();
            if self.at(self.pos) == b'|' && self.at(self.pos + 1) != b'|' {
                self.pos += 1;
                value |= self.parse_bit_xor();
            } else {
                break;
            }
        }
        value
    }

    fn parse_and(&mut self) -> i64 {
        let mut value = self.parse_bit_or();
        loop {
            self.skip_ws();
            if self.at(self.pos) == b'&' && self.at(self.pos + 1) == b'&' {
                self.pos += 2;
                value = i64::from(value != 0 && self.parse_bit_or() != 0);
            } else {
                break;
            }
        }
        value
    }

    fn parse_or(&mut self) -> i64 {
        let mut value = self.parse_and();
        loop {
            self.skip_ws();
            if self.at(self.pos) == b'|' && self.at(self.pos + 1) == b'|' {
                self.pos += 2;
                value = i64::from(value != 0 || self.parse_and() != 0);
            } else {
                break;
            }
        }
        value
    }
}

fn eval_simple_cond(text: &[u8]) -> bool {
    let mut parser = CondParser::new(text);
    parser.parse_or() != 0
}

/* ------------------------------------------------------------------ */
/* Directive handling                                                 */
/* ------------------------------------------------------------------ */

struct Ctx<'a, 'b> {
    include_paths: &'a [String],
    visited: &'b mut Vec<Vec<u8>>,
    table: &'b mut MacroTable,
    if_stack: &'b mut IfStack,
    out: &'b mut Vec<u8>,
    had_error: &'b mut bool,
    err: &'b mut dyn Write,
}

fn handle_include(ctx: &mut Ctx<'_, '_>, line: &[u8], base_dir: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && (byte_at(line, i) == b' ' || byte_at(line, i) == b'\t') {
        i += 1;
    }

    if line_len.saturating_sub(i) < 8 || slice(line, i, i + 8) != b"#include" {
        return false;
    }

    i += 8;
    while i < line_len && (byte_at(line, i) == b' ' || byte_at(line, i) == b'\t') {
        i += 1;
    }

    let mut name_start = 0usize;
    let mut name_end = 0usize;
    let mut is_system = false;

    if i < line_len && byte_at(line, i) == b'<' {
        name_start = i + 1;
        is_system = true;
        let mut k = name_start;
        while k < line_len {
            if byte_at(line, k) == b'>' {
                name_end = k;
                break;
            }
            k += 1;
        }
    } else if i < line_len && byte_at(line, i) == b'"' {
        name_start = i + 1;
        let mut k = name_start;
        while k < line_len {
            if byte_at(line, k) == b'"' {
                name_end = k;
                break;
            }
            k += 1;
        }
    }

    if name_end <= name_start {
        return false;
    }

    let incname = slice(line, name_start, name_end).to_vec();
    let mut found: Option<Vec<u8>> = None;

    if !is_system {
        let cand = join_path(base_dir, &incname);
        if file_exists(&cand) {
            found = Some(cand);
        }
    }

    if found.is_none() {
        for path in ctx.include_paths {
            let cand = join_path(path.as_bytes(), &incname);
            if file_exists(&cand) {
                found = Some(cand);
                break;
            }
        }
    }

    if found.is_none() && is_system {
        for sysdir in [b"lib".as_slice(), b"include".as_slice()] {
            let cand = join_path(sysdir, &incname);
            if file_exists(&cand) {
                found = Some(cand);
                break;
            }
        }
    }

    let Some(found) = found else {
        write_err(ctx.err, b"Error: cannot find included file '");
        write_err(ctx.err, &incname);
        write_err(ctx.err, b"'\n");
        write_err(
            ctx.err,
            b"\x1b[1;34mnote:\x1b[0m verify the include search paths and file name\n",
        );
        *ctx.had_error = true;
        return true;
    };

    if ctx.visited.iter().any(|v| v.as_slice() == found.as_slice()) {
        return true;
    }
    ctx.visited.push(found.clone());

    match read_file_all(&found) {
        Some(inc_content) => {
            let inc_dir = dirname_dup(&found);
            preprocess_recursive(
                &inc_content,
                &inc_dir,
                ctx.include_paths,
                ctx.visited,
                ctx.table,
                ctx.if_stack,
                ctx.out,
                ctx.had_error,
                ctx.err,
            );
            ctx.out.push(b'\n');
        }
        None => {
            write_err(ctx.err, b"Error: failed to read included file '");
            write_err(ctx.err, &found);
            write_err(ctx.err, b"'\n");
            *ctx.had_error = true;
        }
    }

    true
}

fn handle_define(ctx: &mut Ctx<'_, '_>, line: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;

    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 7 || slice(line, i, i + 7) != b"#define" {
        return false;
    }

    i += 7;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }

    if i >= line_len || !is_id_start(byte_at(line, i)) {
        return false;
    }
    let name_start = i;
    while i < line_len && is_id_cont(byte_at(line, i)) {
        i += 1;
    }
    let name = slice(line, name_start, i).to_vec();

    let mut function_like = false;
    let mut variadic = false;
    let mut params: Vec<Vec<u8>> = Vec::new();

    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }

    if i < line_len && byte_at(line, i) == b'(' {
        function_like = true;
        i += 1;
        while i < line_len && byte_at(line, i) != b')' {
            while i < line_len && is_space(byte_at(line, i)) {
                i += 1;
            }
            if i >= line_len || byte_at(line, i) == b')' {
                break;
            }

            if i + 2 < line_len
                && byte_at(line, i) == b'.'
                && byte_at(line, i + 1) == b'.'
                && byte_at(line, i + 2) == b'.'
            {
                variadic = true;
                params.push(b"__VA_ARGS__".to_vec());
                i += 3;
                while i < line_len && is_space(byte_at(line, i)) {
                    i += 1;
                }
                break;
            }

            let pstart = i;
            while i < line_len && is_id_cont(byte_at(line, i)) {
                i += 1;
            }
            if pstart == i {
                break;
            }

            {
                let mut j = i;
                while j < line_len && is_space(byte_at(line, j)) {
                    j += 1;
                }
                if j + 2 < line_len
                    && byte_at(line, j) == b'.'
                    && byte_at(line, j + 1) == b'.'
                    && byte_at(line, j + 2) == b'.'
                {
                    variadic = true;
                    i = j + 3;
                }
            }

            let end = i.saturating_sub(if variadic { 3 } else { 0 });
            let mut param = slice(line, pstart, end).to_vec();
            if variadic {
                while param.last() == Some(&b'.') {
                    param.pop();
                }
            }
            params.push(param);

            while i < line_len && is_space(byte_at(line, i)) {
                i += 1;
            }
            if i < line_len && byte_at(line, i) == b',' {
                i += 1;
            }
        }
        if i < line_len && byte_at(line, i) == b')' {
            i += 1;
        }
    }

    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }

    let replacement = slice(line, i, line_len).to_vec();
    ctx.table.define(Macro {
        name,
        replacement,
        params,
        function_like,
        variadic,
    });
    true
}

fn handle_undef(ctx: &mut Ctx<'_, '_>, line: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 6 || slice(line, i, i + 6) != b"#undef" {
        return false;
    }
    i += 6;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    let name_start = i;
    while i < line_len && is_id_cont(byte_at(line, i)) {
        i += 1;
    }
    if i > name_start {
        let name = slice(line, name_start, i).to_vec();
        ctx.table.undef(&name);
    }
    true
}

fn handle_error_directive(ctx: &mut Ctx<'_, '_>, line: &[u8], warning: bool) -> bool {
    let directive: &[u8] = if warning { b"#warning" } else { b"#error" };
    let dlen = directive.len();
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < dlen || slice(line, i, i + dlen) != directive {
        return false;
    }
    i += dlen;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    let msg_start = i;
    let mut msg_end = line_len;
    while msg_end > msg_start && is_space(byte_at(line, msg_end - 1)) {
        msg_end -= 1;
    }
    write_err(ctx.err, if warning { b"warning: " } else { b"error: " });
    if msg_end > msg_start {
        write_err(ctx.err, slice(line, msg_start, msg_end));
    }
    write_err(ctx.err, b"\n");
    if !warning {
        *ctx.had_error = true;
    }
    true
}

fn handle_ifdef(
    ctx: &mut Ctx<'_, '_>,
    line: &[u8],
    parent_active: bool,
    ifndef_mode: bool,
) -> bool {
    let directive: &[u8] = if ifndef_mode { b"#ifndef" } else { b"#ifdef" };
    let dlen = directive.len();
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < dlen || slice(line, i, i + dlen) != directive {
        return false;
    }
    i += dlen;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    let name_start = i;
    while i < line_len && is_id_cont(byte_at(line, i)) {
        i += 1;
    }
    let name = slice(line, name_start, i);
    let defined = eval_defined(name, ctx.table);
    let condition = if ifndef_mode { !defined } else { defined };
    ctx.if_stack.push(condition, parent_active);
    true
}

fn handle_if(ctx: &mut Ctx<'_, '_>, line: &[u8], parent_active: bool) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 3 || slice(line, i, i + 3) != b"#if" {
        return false;
    }
    i += 3;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    let cond_raw = slice(line, i, line_len);
    let cond_defined = replace_defined(cond_raw, ctx.table);
    let mut depth = 0;
    let cond_expanded = expand_macros(&cond_defined, ctx.table, &mut depth);
    let condition = eval_simple_cond(&cond_expanded);
    ctx.if_stack.push(condition, parent_active);
    true
}

fn handle_else(ctx: &mut Ctx<'_, '_>, line: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 5 || slice(line, i, i + 5) != b"#else" {
        return false;
    }
    if let Some(top) = ctx.if_stack.items.last_mut() {
        if !top.parent_on || top.saw_true {
            top.active = false;
        } else {
            top.active = true;
            top.saw_true = true;
        }
    }
    true
}

fn handle_elif(ctx: &mut Ctx<'_, '_>, line: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 5 || slice(line, i, i + 5) != b"#elif" {
        return false;
    }
    let Some(top) = ctx.if_stack.items.last_mut() else {
        return true;
    };
    if !top.saw_true {
        i += 5;
        while i < line_len && is_space(byte_at(line, i)) {
            i += 1;
        }
        let cond_raw = slice(line, i, line_len).to_vec();
        let cond_defined = replace_defined(&cond_raw, ctx.table);
        let mut cdepth = 0;
        let cond_expanded = expand_macros(&cond_defined, ctx.table, &mut cdepth);
        let condition = eval_simple_cond(&cond_expanded);
        if top.parent_on && condition {
            top.active = true;
            top.saw_true = true;
        } else {
            top.active = false;
        }
    } else {
        top.active = false;
    }
    true
}

fn handle_endif(ctx: &mut Ctx<'_, '_>, line: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 6 || slice(line, i, i + 6) != b"#endif" {
        return false;
    }
    ctx.if_stack.pop();
    true
}

fn handle_defined_directive(ctx: &mut Ctx<'_, '_>, line: &[u8]) -> bool {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if line_len.saturating_sub(i) < 8 || slice(line, i, i + 8) != b"#defined" {
        return false;
    }
    i += 8;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }
    if i >= line_len || !is_id_start(byte_at(line, i)) {
        return false;
    }
    let name_start = i;
    while i < line_len && is_id_cont(byte_at(line, i)) {
        i += 1;
    }
    let name = slice(line, name_start, i).to_vec();
    if is_defined_builtin(&name) {
        ctx.table.define(Macro {
            name,
            replacement: b"1".to_vec(),
            params: Vec::new(),
            function_like: false,
            variadic: false,
        });
    }
    true
}

/* ------------------------------------------------------------------ */
/* Recursive preprocessing                                            */
/* ------------------------------------------------------------------ */

fn apply_command_line_defines(
    table: &mut MacroTable,
    defines: &[String],
    err: &mut dyn Write,
) {
    for def in defines {
        let bytes = def.as_bytes();
        let eq = bytes.iter().position(|&b| b == b'=');
        let name_len = eq.unwrap_or(bytes.len());

        let malformed = name_len == 0
            || !is_id_start(byte_at(bytes, 0))
            || !(1..name_len).all(|j| is_id_cont(byte_at(bytes, j)));
        if malformed {
            write_err(err, b"warning: ignoring malformed macro definition '");
            write_err(err, bytes);
            write_err(err, b"'\n");
            continue;
        }

        let name = slice(bytes, 0, name_len).to_vec();
        let value = match eq {
            Some(pos) => slice(bytes, pos + 1, bytes.len()).to_vec(),
            None => b"1".to_vec(),
        };
        table.define(Macro {
            name,
            replacement: value,
            params: Vec::new(),
            function_like: false,
            variadic: false,
        });
    }
}

fn handle_line(ctx: &mut Ctx<'_, '_>, line: &[u8], base_dir: &[u8]) {
    let line_len = line.len();
    let mut i = 0usize;
    while i < line_len && is_space(byte_at(line, i)) {
        i += 1;
    }

    if i < line_len && byte_at(line, i) == b'#' {
        let active = ctx.if_stack.active();
        let rest = slice(line, i, line_len);

        if handle_include(ctx, rest, base_dir) {
            return;
        }
        if active && handle_define(ctx, rest) {
            return;
        }
        if active && handle_undef(ctx, rest) {
            return;
        }
        if active && handle_error_directive(ctx, rest, false) {
            return;
        }
        if active && handle_error_directive(ctx, rest, true) {
            return;
        }
        if handle_ifdef(ctx, rest, active, false) {
            return;
        }
        if handle_ifdef(ctx, rest, active, true) {
            return;
        }
        if handle_if(ctx, rest, active) {
            return;
        }
        if handle_else(ctx, rest) {
            return;
        }
        if handle_elif(ctx, rest) {
            return;
        }
        if handle_endif(ctx, rest) {
            return;
        }
        if active && handle_defined_directive(ctx, rest) {
            return;
        }
        return;
    }

    if !ctx.if_stack.active() {
        return;
    }

    let end = line.iter().position(|&b| b == 0).unwrap_or(line_len);
    let effective = slice(line, 0, end);
    let mut depth = 0;
    let expanded = expand_macros(effective, ctx.table, &mut depth);
    ctx.out.extend_from_slice(&expanded);
    ctx.out.push(b'\n');
}

#[allow(clippy::too_many_arguments)]
fn preprocess_recursive(
    content: &[u8],
    base_dir: &[u8],
    include_paths: &[String],
    visited: &mut Vec<Vec<u8>>,
    table: &mut MacroTable,
    if_stack: &mut IfStack,
    out: &mut Vec<u8>,
    had_error: &mut bool,
    err: &mut dyn Write,
) {
    let mut i = 0usize;
    while i < content.len() {
        let line_start = i;
        while i < content.len() && byte_at(content, i) != b'\n' {
            i += 1;
        }
        let line_end = i;
        if i < content.len() && byte_at(content, i) == b'\n' {
            i += 1;
        }
        let line = slice(content, line_start, line_end);
        let mut ctx = Ctx {
            include_paths,
            visited,
            table,
            if_stack,
            out,
            had_error,
            err,
        };
        handle_line(&mut ctx, line, base_dir);
    }
}

/// Preprocess `source` applying `#include`, `#define` and conditionals.
pub fn preprocess(
    source: &[u8],
    config: &PreprocessConfig<'_>,
    err: &mut dyn Write,
) -> PreprocessResult {
    let mut visited: Vec<Vec<u8>> = Vec::new();
    let mut table = MacroTable::default();
    let mut if_stack = IfStack::default();
    let mut out: Vec<u8> = Vec::new();
    let mut had_error = false;

    let base_dir = config.base_dir.unwrap_or(".");

    apply_command_line_defines(&mut table, config.defines, err);

    preprocess_recursive(
        source,
        base_dir.as_bytes(),
        config.include_paths,
        &mut visited,
        &mut table,
        &mut if_stack,
        &mut out,
        &mut had_error,
        err,
    );

    PreprocessResult {
        content: out,
        had_error,
    }
}
