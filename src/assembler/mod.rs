//! AArch64 assembler mirroring `general/assembler/*`.
//!
//! Translates the restricted assembly dialect emitted by the code generator
//! into machine code, DWARF4 line information and the symbol/relocation data
//! required to build an ELF64 relocatable object.

use std::fmt;
use std::io::Write;

use crate::elf;

/// Base virtual address assumed for the `.text` blob in DWARF output.
const ASM_BASE_ADDR: u64 = 0x401000;
/// Maximum number of comma-separated operands inspected by the encoder.
const ASM_MAX_OPERANDS: usize = 8;
/// `R_AARCH64_CONDBR19` relocation type.
const ASM_RELOC_CONDBR19: i32 = 280;
/// Maximum length of an error diagnostic (C buffer is 512 bytes).
const ASM_ERROR_MAX: usize = 511;

/// AArch64 ELF relocation attached to a byte offset in `.text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsmReloc {
    pub offset: usize,
    pub symbol: String,
    pub r#type: i32,
}

/// Symbol table entry produced by the assembler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsmSymbol {
    pub name: String,
    pub offset: usize,
    pub global: bool,
}

/// Result of one assembly run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AsmResult {
    pub text: Vec<u8>,
    pub debug_line: Vec<u8>,
    pub debug_info: Vec<u8>,
    pub debug_abbrev: Vec<u8>,
    pub symbols: Vec<AsmSymbol>,
    pub relocs: Vec<AsmReloc>,
    pub error: String,
    pub ok: bool,
}

impl AsmResult {
    fn failed(message: String) -> Self {
        AsmResult {
            error: truncate_error(message),
            ok: false,
            ..AsmResult::default()
        }
    }
}

/// Error returned when an ELF object cannot be written.
#[derive(Debug)]
pub enum AssemblerError {
    CannotOpen {
        path: String,
        source: std::io::Error,
    },
    WriteFailed {
        path: String,
        source: std::io::Error,
    },
}

impl fmt::Display for AssemblerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssemblerError::CannotOpen { path, source } => {
                write!(f, "Error: cannot open output object '{}': {}", path, source)
            }
            AssemblerError::WriteFailed { path, source } => {
                write!(
                    f,
                    "Error: failed to write ELF object '{}': {}",
                    path, source
                )
            }
        }
    }
}

impl std::error::Error for AssemblerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            AssemblerError::CannotOpen { source, .. }
            | AssemblerError::WriteFailed { source, .. } => Some(source),
        }
    }
}

#[derive(Debug, Clone)]
struct Label {
    name: String,
    offset: usize,
}

#[derive(Debug, Clone, Copy)]
struct LineEntry {
    addr: usize,
    file: i32,
    line: i32,
}

struct Emit<'a> {
    text: &'a mut Vec<u8>,
    relocs: &'a mut Vec<AsmReloc>,
    labels: &'a [Label],
    off: usize,
    error: String,
}

fn truncate_error(mut s: String) -> String {
    if s.len() <= ASM_ERROR_MAX {
        return s;
    }
    let mut end = ASM_ERROR_MAX;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s
}

fn is_trim(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn sub(s: &[u8], start: usize, count: Option<usize>) -> &[u8] {
    let len = s.len();
    let start = start.min(len);
    let avail = len - start;
    let count = count.map_or(avail, |c| c.min(avail));
    s.get(start..start + count).unwrap_or(&[])
}

fn trim(s: &[u8]) -> &[u8] {
    let first = s.iter().position(|&b| !is_trim(b)).unwrap_or(s.len());
    let last = s
        .iter()
        .rposition(|&b| !is_trim(b))
        .map_or(first, |i| i + 1);
    sub(s, first, Some(last.saturating_sub(first)))
}

fn slice_eq(s: &[u8], lit: &str) -> bool {
    s == lit.as_bytes()
}

fn slice_starts(s: &[u8], prefix: &str) -> bool {
    s.starts_with(prefix.as_bytes())
}

fn find_char(s: &[u8], c: u8) -> Option<usize> {
    s.iter().position(|&b| b == c)
}

fn rfind_char(s: &[u8], c: u8) -> Option<usize> {
    s.iter().rposition(|&b| b == c)
}

fn find_from(s: &[u8], c: u8, from: Option<usize>) -> Option<usize> {
    let from = from?;
    if from >= s.len() {
        return None;
    }
    let tail = s.get(from..)?;
    tail.iter().position(|&b| b == c).map(|i| from + i)
}

fn after_char(s: &[u8], c: u8) -> &[u8] {
    match find_char(s, c) {
        Some(pos) => sub(s, pos + 1, None),
        None => s,
    }
}

fn quoted_payload<'a>(line: &'a [u8], fallback: &'a [u8]) -> &'a [u8] {
    let q1 = find_char(line, b'"');
    let q2 = rfind_char(line, b'"');
    match (q1, q2) {
        (Some(a), Some(b)) if b != a => sub(line, a + 1, Some(b - a - 1)),
        _ => fallback,
    }
}

fn bracket_inside(s: &[u8], lb: Option<usize>, rb: Option<usize>) -> &[u8] {
    let mut start = lb.map_or(0, |v| v + 1);
    if start > s.len() {
        start = s.len();
    }
    let end = match rb {
        Some(r) if r >= start && r <= s.len() => r,
        _ => s.len(),
    };
    sub(s, start, Some(end.saturating_sub(start)))
}

fn parse_u64(s: &[u8]) -> Option<u64> {
    let s = trim(s);
    let mut i = 0usize;
    let mut negative = false;
    if let Some(&c) = s.first()
        && (c == b'-' || c == b'+')
    {
        negative = c == b'-';
        i = 1;
    }
    if !matches!(s.get(i), Some(&c) if c.is_ascii_digit()) {
        return None;
    }
    let mut value: u64 = 0;
    while let Some(&c) = s.get(i) {
        if !c.is_ascii_digit() {
            return None;
        }
        value = value.checked_mul(10)?;
        value = value.checked_add(u64::from(c - b'0'))?;
        i += 1;
    }
    Some(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

fn parse_int(s: &[u8]) -> Option<i32> {
    let mut i = 0usize;
    let mut negative = false;

    while let Some(&c) = s.get(i) {
        if !matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0c | 0x0b) {
            break;
        }
        i += 1;
    }
    if let Some(&c) = s.get(i)
        && (c == b'+' || c == b'-')
    {
        negative = c == b'-';
        i += 1;
    }
    match s.get(i) {
        Some(&c) if c.is_ascii_digit() => {}
        _ => return None,
    }

    let mut v: u64 = 0;
    while let Some(&c) = s.get(i) {
        if !c.is_ascii_digit() {
            break;
        }
        if v <= (u64::MAX - 9) / 10 {
            v = v * 10 + u64::from(c - b'0');
        } else {
            v = u64::MAX;
        }
        i += 1;
    }

    if negative {
        let limit = i64::from(i32::MAX) as u64 + 1;
        if v > limit {
            v = limit;
        }
        Some((-(v as i64)) as i32)
    } else {
        if v > i64::from(i32::MAX) as u64 {
            v = i64::from(i32::MAX) as u64;
        }
        Some(v as i32)
    }
}

fn parse_filtered_int(s: &[u8]) -> Option<i32> {
    let mut filtered: Vec<u8> = Vec::new();
    for &c in s {
        if c == b'-' || c.is_ascii_digit() {
            if filtered.len() + 1 >= 32 {
                break;
            }
            filtered.push(c);
        }
    }
    if filtered.is_empty() {
        return None;
    }
    parse_int(&filtered)
}

fn regnum(r: &[u8]) -> i32 {
    let r = match r.last() {
        Some(&b',') => sub(r, 0, Some(r.len() - 1)),
        _ => r,
    };
    if slice_eq(r, "sp") || slice_eq(r, "xzr") {
        return 31;
    }
    if slice_eq(r, "lr") {
        return 30;
    }
    if matches!(r.first(), Some(&b'x') | Some(&b'w')) {
        return parse_int(sub(r, 1, None)).unwrap_or(-1);
    }
    -1
}

fn fregnum(r: &[u8]) -> Option<i32> {
    let r = match r.last() {
        Some(&b',') => sub(r, 0, Some(r.len() - 1)),
        _ => r,
    };
    if !matches!(r.first(), Some(&b's') | Some(&b'd')) {
        return None;
    }
    let n = parse_int(sub(r, 1, None))?;
    if (0..32).contains(&n) { Some(n) } else { None }
}

fn condcode(c: &[u8]) -> i32 {
    let n = c.len().min(15);
    let lowered: Vec<u8> = c.iter().take(n).map(|b| b.to_ascii_lowercase()).collect();
    match lowered.as_slice() {
        b"eq" => 0,
        b"ne" => 1,
        b"cs" | b"hs" => 2,
        b"cc" | b"lo" => 3,
        b"mi" => 4,
        b"pl" => 5,
        b"vs" => 6,
        b"vc" => 7,
        b"hi" => 8,
        b"ls" => 9,
        b"ge" => 10,
        b"lt" => 11,
        b"gt" => 12,
        b"le" => 13,
        b"al" => 14,
        _ => -1,
    }
}

fn cstr_cut(s: &[u8]) -> &[u8] {
    match find_char(s, 0) {
        Some(pos) => sub(s, 0, Some(pos)),
        None => s,
    }
}

fn bytes_to_string(s: &[u8]) -> String {
    let cut = cstr_cut(s);
    String::from_utf8_lossy(cut).into_owned()
}

fn escaped_length(s: &[u8]) -> usize {
    let mut i = 0usize;
    let mut len = 0usize;
    while i < s.len() {
        if s.get(i) == Some(&b'\\') && i + 1 < s.len() {
            i += 2;
        } else {
            i += 1;
        }
        len += 1;
    }
    len
}

fn split_operands(operands: &[u8]) -> Vec<&[u8]> {
    let mut out: Vec<&[u8]> = Vec::new();
    let n = operands.len();
    let mut count = 0usize;
    let mut start = 0usize;

    for i in 0..=n {
        if i < n && operands.get(i) != Some(&b',') {
            continue;
        }
        if i < n {
            if count < ASM_MAX_OPERANDS {
                out.push(trim(sub(operands, start, Some(i - start))));
            }
            count += 1;
            start = i + 1;
        } else if start < n {
            if count < ASM_MAX_OPERANDS {
                out.push(trim(sub(operands, start, Some(n - start))));
            }
            count += 1;
        }
    }
    if count > ASM_MAX_OPERANDS {
        count = ASM_MAX_OPERANDS;
    }
    out.truncate(count);
    out
}

fn file_index(files: &mut Vec<String>, name: &[u8]) -> i32 {
    let name_string = bytes_to_string(name);
    for (i, existing) in files.iter().enumerate() {
        if existing == &name_string {
            return i as i32 + 1;
        }
    }
    files.push(name_string);
    files.len() as i32
}

fn label_set(labels: &mut Vec<Label>, name: &[u8], offset: usize) {
    let name_string = bytes_to_string(name);
    for existing in labels.iter_mut() {
        if existing.name == name_string {
            existing.offset = offset;
            return;
        }
    }
    labels.push(Label {
        name: name_string,
        offset,
    });
}

fn label_find<'a>(labels: &'a [Label], name: &[u8]) -> Option<&'a Label> {
    let name_bytes = cstr_cut(name);
    labels
        .iter()
        .find(|label| label.name.as_bytes() == name_bytes)
}

fn align8(value: usize) -> usize {
    value.saturating_add(7) & !7usize
}

fn strtab_add(buf: &mut Vec<u8>, s: &str) -> usize {
    let index = buf.len();
    let bytes = cstr_cut(s.as_bytes());
    buf.extend_from_slice(bytes);
    buf.push(0);
    index
}

fn pad_to(out: &mut Vec<u8>, target: usize) {
    while out.len() < target {
        out.push(0);
    }
}

fn write_buf_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn write_buf_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn write_buf_u64(b: &mut Vec<u8>, v: u64) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn write_buf_uleb(b: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            byte |= 0x80;
        }
        b.push(byte);
        if v == 0 {
            break;
        }
    }
}

fn write_buf_sleb(b: &mut Vec<u8>, mut v: i64) {
    loop {
        let mut byte = (v & 0x7f) as u8;
        v >>= 7;
        let done = (v == 0 && (byte & 0x40) == 0) || (v == -1 && (byte & 0x40) != 0);
        if !done {
            byte |= 0x80;
        }
        b.push(byte);
        if done {
            break;
        }
    }
}

fn patch_buf_u32(b: &mut [u8], pos: usize, v: u32) {
    let Some(slice) = pos.checked_add(4).and_then(|end| b.get_mut(pos..end)) else {
        return;
    };
    for (slot, byte) in slice.iter_mut().zip(v.to_le_bytes()) {
        *slot = byte;
    }
}

/// Assemble one AArch64 source buffer.
pub fn assemble_aarch64(source: &str) -> AsmResult {
    let bytes = source.as_bytes();
    let mut lines: Vec<&[u8]> = Vec::new();
    let mut start = 0usize;
    while start < bytes.len() {
        let mut end = start;
        while end < bytes.len() && bytes.get(end) != Some(&b'\n') {
            end += 1;
        }
        lines.push(sub(bytes, start, Some(end - start)));
        if end >= bytes.len() {
            break;
        }
        start = end + 1;
    }

    let mut files: Vec<String> = Vec::new();
    let mut labels: Vec<Label> = Vec::new();
    let mut off = 0usize;

    /* First pass: label offsets and the DWARF file table. */
    for line in &lines {
        let l = trim(line);
        if l.is_empty() {
            continue;
        }
        if l.last() == Some(&b':') {
            label_set(&mut labels, sub(l, 0, Some(l.len() - 1)), off);
            continue;
        }
        if l.first() == Some(&b'.') {
            if slice_starts(l, ".globl")
                || slice_eq(l, ".text")
                || slice_eq(l, ".data")
                || slice_starts(l, ".loc")
            {
                continue;
            }
            if slice_starts(l, ".file") {
                let payload = quoted_payload(l, b"unknown");
                let _ = file_index(&mut files, payload);
                continue;
            }
            if slice_starts(l, ".asciz") {
                let payload = quoted_payload(l, b"");
                off = off.saturating_add(escaped_length(payload) + 1);
                continue;
            }
            if slice_starts(l, ".quad") {
                off = off.saturating_add(8);
                continue;
            }
            /* Unknown directives contribute no bytes. */
            continue;
        }
        off = off.saturating_add(4);
    }

    if files.is_empty() {
        let _ = file_index(&mut files, b"unknown");
    }

    /* Second pass: encode instructions and record line table entries. */
    let mut text: Vec<u8> = Vec::new();
    let mut relocs: Vec<AsmReloc> = Vec::new();
    let mut globals: Vec<String> = Vec::new();
    let mut entries: Vec<LineEntry> = Vec::new();
    let mut cur_file: i32 = 1;
    let mut cur_line: i32 = 1;

    for line in &lines {
        let l = trim(line);
        if l.is_empty() {
            continue;
        }
        if l.last() == Some(&b':') {
            continue;
        }
        if l.first() == Some(&b'.') {
            if slice_starts(l, ".file") {
                let payload = quoted_payload(l, b"unknown");
                cur_file = file_index(&mut files, payload);
                continue;
            }
            if slice_starts(l, ".loc") {
                if let Some(line_number) = parse_int(sub(l, 4, None)) {
                    cur_line = line_number;
                }
                continue;
            }
            if slice_starts(l, ".globl") {
                let global = bytes_to_string(trim(sub(l, 7, None)));
                globals.push(global);
            } else if slice_eq(l, ".text") || slice_eq(l, ".data") {
                /* Sections share one flat output blob. */
            } else if slice_starts(l, ".quad") {
                let payload = trim(sub(l, 5, None));
                let Some(value) = parse_u64(payload) else {
                    return AsmResult::failed(format!(
                        "Invalid .quad value: {}",
                        bytes_to_string(payload)
                    ));
                };
                text.extend_from_slice(&value.to_le_bytes());
            } else if slice_starts(l, ".asciz") {
                let payload = quoted_payload(l, b"");
                let mut k = 0usize;
                while k < payload.len() {
                    if payload.get(k) == Some(&b'\\') && k + 1 < payload.len() {
                        let escape = payload.get(k + 1).copied().unwrap_or(0);
                        let decoded = match escape {
                            b'n' => Some(b'\n'),
                            b't' => Some(b'\t'),
                            b'r' => Some(b'\r'),
                            b'0' => Some(0),
                            b'\\' => Some(b'\\'),
                            b'"' => Some(b'"'),
                            _ => None,
                        };
                        if let Some(byte) = decoded {
                            text.push(byte);
                            k += 2;
                            continue;
                        }
                        /* Unknown escape: emit the backslash and re-examine
                        the following byte on the next iteration. */
                        text.push(b'\\');
                    } else if let Some(&byte) = payload.get(k) {
                        text.push(byte);
                    }
                    k += 1;
                }
                text.push(0);
            }
            continue;
        }

        let emit_off = text.len();
        if cur_line > 0 {
            entries.push(LineEntry {
                addr: ASM_BASE_ADDR.wrapping_add(emit_off as u64) as usize,
                file: cur_file,
                line: cur_line,
            });
        }

        let sp = l.iter().position(|&b| b == b' ' || b == b'\t');
        let (mnemonic_bytes, operands) = match sp {
            None => (l, &[][..]),
            Some(idx) => (sub(l, 0, Some(idx)), trim(sub(l, idx, None))),
        };
        let mnemonic_len = mnemonic_bytes.len().min(63);
        let lowered: Vec<u8> = mnemonic_bytes
            .iter()
            .take(mnemonic_len)
            .map(|b| b.to_ascii_lowercase())
            .collect();
        let mnemonic = String::from_utf8_lossy(&lowered).into_owned();

        let mut emit = Emit {
            text: &mut text,
            relocs: &mut relocs,
            labels: &labels,
            off: emit_off,
            error: String::new(),
        };
        if encode_line(&mut emit, &mnemonic, operands).is_err() {
            return AsmResult::failed(emit.error);
        }
    }

    /* Symbol table built from labels, ordered by name. */
    let mut sorted_labels: Vec<&Label> = labels.iter().collect();
    sorted_labels.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    let mut symbols: Vec<AsmSymbol> = sorted_labels
        .iter()
        .map(|label| AsmSymbol {
            name: label.name.clone(),
            offset: label.offset,
            global: false,
        })
        .collect();
    for name in &globals {
        for sym in symbols.iter_mut() {
            if &sym.name == name {
                sym.global = true;
            }
        }
    }

    /* DWARF4 .debug_line. */
    let mut dbg: Vec<u8> = Vec::new();
    let unit_len_pos = dbg.len();
    write_buf_u32(&mut dbg, 0);
    write_buf_u16(&mut dbg, 4);
    let header_len_pos = dbg.len();
    write_buf_u32(&mut dbg, 0);
    dbg.push(1); /* minimum_instruction_length */
    dbg.push(1); /* maximum_operations_per_instruction */
    dbg.push(1); /* default_is_stmt */
    dbg.push((-5i8) as u8); /* line_base */
    dbg.push(14); /* line_range */
    dbg.push(13); /* opcode_base */
    const STD_OPCODE_LENGTHS: [u8; 12] = [0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1];
    dbg.extend_from_slice(&STD_OPCODE_LENGTHS);
    dbg.push(0); /* include_directories: empty list */
    for name in &files {
        dbg.extend_from_slice(name.as_bytes());
        dbg.push(0);
        write_buf_uleb(&mut dbg, 0);
        write_buf_uleb(&mut dbg, 0);
        write_buf_uleb(&mut dbg, 0);
    }
    dbg.push(0); /* end of file list */
    let header_end = dbg.len();
    let header_length = (header_end - (header_len_pos + 4)) as u32;
    patch_buf_u32(&mut dbg, header_len_pos, header_length);

    {
        let mut prev_addr: usize = 0;
        let mut prev_line: i32 = 1;
        let mut prev_file: i32 = 1;
        for entry in &entries {
            if entry.file != prev_file {
                dbg.push(4); /* DW_LNS_set_file */
                write_buf_uleb(&mut dbg, entry.file as u64);
                prev_file = entry.file;
            }
            dbg.push(3); /* DW_LNS_advance_line */
            write_buf_sleb(&mut dbg, i64::from(entry.line) - i64::from(prev_line));
            dbg.push(2); /* DW_LNS_advance_pc */
            write_buf_uleb(&mut dbg, entry.addr.wrapping_sub(prev_addr) as u64);
            dbg.push(1); /* DW_LNS_copy */
            prev_addr = entry.addr;
            prev_line = entry.line;
        }
    }
    dbg.push(0); /* DW_LNE_end_sequence */
    write_buf_uleb(&mut dbg, 1);
    dbg.push(1);
    let unit_length = (dbg.len() - 4) as u32;
    patch_buf_u32(&mut dbg, unit_len_pos, unit_length);

    /* .debug_abbrev: one compile unit and one subprogram declaration. */
    let mut abbrev: Vec<u8> = Vec::new();
    write_buf_uleb(&mut abbrev, 1);
    abbrev.push(0x11); /* DW_TAG_compile_unit */
    abbrev.push(1); /* DW_CHILDREN_yes */
    write_buf_uleb(&mut abbrev, 0x03); /* DW_AT_name */
    write_buf_uleb(&mut abbrev, 0x08); /* DW_FORM_string */
    write_buf_uleb(&mut abbrev, 0x10); /* DW_AT_stmt_list */
    write_buf_uleb(&mut abbrev, 0x17); /* DW_FORM_sec_offset */
    write_buf_uleb(&mut abbrev, 0x11); /* DW_AT_low_pc */
    write_buf_uleb(&mut abbrev, 0x01); /* DW_FORM_addr */
    write_buf_uleb(&mut abbrev, 0x12); /* DW_AT_high_pc */
    write_buf_uleb(&mut abbrev, 0x01); /* DW_FORM_addr */
    abbrev.push(0);
    abbrev.push(0);
    write_buf_uleb(&mut abbrev, 2);
    abbrev.push(0x2e); /* DW_TAG_subprogram */
    abbrev.push(0); /* DW_CHILDREN_no */
    write_buf_uleb(&mut abbrev, 0x03); /* DW_AT_name */
    write_buf_uleb(&mut abbrev, 0x08); /* DW_FORM_string */
    write_buf_uleb(&mut abbrev, 0x11); /* DW_AT_low_pc */
    write_buf_uleb(&mut abbrev, 0x01); /* DW_FORM_addr */
    write_buf_uleb(&mut abbrev, 0x12); /* DW_AT_high_pc */
    write_buf_uleb(&mut abbrev, 0x01); /* DW_FORM_addr */
    abbrev.push(0);
    abbrev.push(0);
    abbrev.push(0); /* end of abbreviation table */

    /* .debug_info: one compile unit and one DIE per global label. */
    let mut info: Vec<u8> = Vec::new();
    let info_ulen_pos = info.len();
    write_buf_u32(&mut info, 0);
    write_buf_u16(&mut info, 4);
    write_buf_u32(&mut info, 0); /* debug_abbrev_offset */
    info.push(8); /* address_size */
    write_buf_uleb(&mut info, 1); /* abbreviation 1: compile unit */
    {
        let cu_name = files.first().map(String::as_str).unwrap_or("unknown");
        info.extend_from_slice(cu_name.as_bytes());
        info.push(0);
    }
    write_buf_u32(&mut info, 0); /* DW_AT_stmt_list */
    write_buf_u64(&mut info, ASM_BASE_ADDR);
    write_buf_u64(&mut info, ASM_BASE_ADDR.wrapping_add(text.len() as u64));
    {
        let mut funcs: Vec<(&str, usize)> = Vec::new();
        for name in &globals {
            if let Some(label) = label_find(&labels, name.as_bytes()) {
                funcs.push((name.as_str(), label.offset));
            }
        }
        funcs.sort_by_key(|entry| entry.1);
        for (i, &(name, offset)) in funcs.iter().enumerate() {
            let high = match funcs.get(i + 1) {
                Some(next) => ASM_BASE_ADDR.wrapping_add(next.1 as u64),
                None => ASM_BASE_ADDR.wrapping_add(text.len() as u64),
            };
            write_buf_uleb(&mut info, 2); /* abbreviation 2: subprogram */
            info.extend_from_slice(name.as_bytes());
            info.push(0);
            write_buf_u64(&mut info, ASM_BASE_ADDR.wrapping_add(offset as u64));
            write_buf_u64(&mut info, high);
        }
    }
    info.push(0); /* end of children */
    let info_unit_length = (info.len() - 4) as u32;
    patch_buf_u32(&mut info, info_ulen_pos, info_unit_length);

    AsmResult {
        text,
        debug_line: dbg,
        debug_info: info,
        debug_abbrev: abbrev,
        symbols,
        relocs,
        error: String::new(),
        ok: true,
    }
}

/// Serialize an assembly result as an ELF64 REL AArch64 object.
pub fn write_elf_object(path: &str, r: &AsmResult) -> Result<(), AssemblerError> {
    let mut strtab: Vec<u8> = vec![0];
    let mut shstrtab: Vec<u8> = vec![0];

    let idx_text = strtab_add(&mut shstrtab, ".text");
    let idx_symtab = strtab_add(&mut shstrtab, ".symtab");
    let idx_strtab = strtab_add(&mut shstrtab, ".strtab");
    let idx_rela = strtab_add(&mut shstrtab, ".rela.text");
    let idx_shstrtab = strtab_add(&mut shstrtab, ".shstrtab");
    let has_debug_line = !r.debug_line.is_empty();
    let has_debug_info = !r.debug_info.is_empty();
    let has_debug_abbrev = !r.debug_abbrev.is_empty();
    let idx_debug_line = if has_debug_line {
        strtab_add(&mut shstrtab, ".debug_line")
    } else {
        0
    };
    let idx_debug_info = if has_debug_info {
        strtab_add(&mut shstrtab, ".debug_info")
    } else {
        0
    };
    let idx_debug_abbrev = if has_debug_abbrev {
        strtab_add(&mut shstrtab, ".debug_abbrev")
    } else {
        0
    };

    /* One null symbol followed by the module symbols and any undefined
    relocation targets. */
    let mut syms: Vec<elf::Sym> = Vec::new();
    syms.push(elf::Sym::default());
    let mut relas: Vec<elf::Rela> = Vec::with_capacity(r.relocs.len());

    for sym in &r.symbols {
        let st_name = strtab_add(&mut strtab, &sym.name) as u32;
        let bind = if sym.global {
            elf::STB_GLOBAL
        } else {
            elf::STB_LOCAL
        };
        syms.push(elf::Sym {
            st_name,
            st_info: (bind << 4) | elf::STT_FUNC,
            st_other: 0,
            st_shndx: 1,
            st_value: sym.offset as u64,
            st_size: 0,
        });
    }

    for rel in &r.relocs {
        let si = match r.symbols.iter().position(|s| s.name == rel.symbol) {
            Some(j) => j + 1,
            None => {
                let index = syms.len();
                let st_name = strtab_add(&mut strtab, &rel.symbol) as u32;
                syms.push(elf::Sym {
                    st_name,
                    st_info: (elf::STB_GLOBAL << 4) | elf::STT_FUNC,
                    st_other: 0,
                    st_shndx: elf::SHN_UNDEF,
                    st_value: 0,
                    st_size: 0,
                });
                index
            }
        };
        let r_info = ((si as u64) << 32) | u64::from(rel.r#type as u32);
        relas.push(elf::Rela {
            r_offset: rel.offset as u64,
            r_info,
            r_addend: 0,
        });
    }

    let text_off = elf::EHDR_SIZE;
    let symtab_off = align8(text_off + r.text.len());
    let strtab_off = symtab_off + syms.len() * elf::SYM_SIZE;
    let rela_off = align8(strtab_off + strtab.len());
    let shstr_off = rela_off + relas.len() * elf::RELA_SIZE;
    let mut end_off = shstr_off + shstrtab.len();
    let mut debug_line_off = 0usize;
    let mut debug_info_off = 0usize;
    let mut debug_abbrev_off = 0usize;
    if has_debug_line {
        debug_line_off = end_off;
        end_off += r.debug_line.len();
    }
    if has_debug_info {
        debug_info_off = end_off;
        end_off += r.debug_info.len();
    }
    if has_debug_abbrev {
        debug_abbrev_off = end_off;
        end_off += r.debug_abbrev.len();
    }
    let shdr_off = align8(end_off);
    let shnum =
        6u16 + u16::from(has_debug_line) + u16::from(has_debug_info) + u16::from(has_debug_abbrev);

    let mut out: Vec<u8> = Vec::new();
    let mut ehdr = elf::Ehdr::default();
    ehdr.e_ident[0] = 0x7f;
    ehdr.e_ident[1] = b'E';
    ehdr.e_ident[2] = b'L';
    ehdr.e_ident[3] = b'F';
    ehdr.e_ident[4] = 2; /* ELFCLASS64 */
    ehdr.e_ident[5] = 1; /* ELFDATA2LSB */
    ehdr.e_ident[6] = 1; /* EV_CURRENT */
    ehdr.e_type = elf::ET_REL;
    ehdr.e_machine = elf::EM_AARCH64;
    ehdr.e_version = 1;
    ehdr.e_shoff = shdr_off as u64;
    ehdr.e_ehsize = 64;
    ehdr.e_shentsize = 64;
    ehdr.e_shnum = shnum;
    ehdr.e_shstrndx = 5;
    elf::write_ehdr(&mut out, &ehdr);

    out.extend_from_slice(&r.text);
    pad_to(&mut out, symtab_off);
    for sym in &syms {
        elf::write_sym(&mut out, sym);
    }
    out.extend_from_slice(&strtab);
    pad_to(&mut out, rela_off);
    for rela in &relas {
        elf::write_rela(&mut out, rela);
    }
    out.extend_from_slice(&shstrtab);
    if has_debug_line {
        out.extend_from_slice(&r.debug_line);
    }
    if has_debug_info {
        out.extend_from_slice(&r.debug_info);
    }
    if has_debug_abbrev {
        out.extend_from_slice(&r.debug_abbrev);
    }
    pad_to(&mut out, shdr_off);

    /* Section header table: null entry first. */
    elf::write_shdr(&mut out, &elf::Shdr::default());
    elf::write_shdr(
        &mut out,
        &elf::Shdr {
            sh_name: idx_text as u32,
            sh_type: elf::SHT_PROGBITS,
            sh_flags: elf::SHF_ALLOC | elf::SHF_EXECINSTR,
            sh_offset: text_off as u64,
            sh_size: r.text.len() as u64,
            sh_addralign: 4,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut out,
        &elf::Shdr {
            sh_name: idx_symtab as u32,
            sh_type: elf::SHT_SYMTAB,
            sh_offset: symtab_off as u64,
            sh_size: (syms.len() * elf::SYM_SIZE) as u64,
            sh_link: 3,
            sh_info: 1,
            sh_addralign: 8,
            sh_entsize: elf::SYM_SIZE as u64,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut out,
        &elf::Shdr {
            sh_name: idx_strtab as u32,
            sh_type: elf::SHT_STRTAB,
            sh_offset: strtab_off as u64,
            sh_size: strtab.len() as u64,
            sh_addralign: 1,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut out,
        &elf::Shdr {
            sh_name: idx_rela as u32,
            sh_type: elf::SHT_RELA,
            sh_offset: rela_off as u64,
            sh_size: (relas.len() * elf::RELA_SIZE) as u64,
            sh_link: 2,
            sh_info: 1,
            sh_addralign: 8,
            sh_entsize: elf::RELA_SIZE as u64,
            ..elf::Shdr::default()
        },
    );
    elf::write_shdr(
        &mut out,
        &elf::Shdr {
            sh_name: idx_shstrtab as u32,
            sh_type: elf::SHT_STRTAB,
            sh_offset: shstr_off as u64,
            sh_size: shstrtab.len() as u64,
            sh_addralign: 1,
            ..elf::Shdr::default()
        },
    );
    if has_debug_line {
        elf::write_shdr(
            &mut out,
            &elf::Shdr {
                sh_name: idx_debug_line as u32,
                sh_type: elf::SHT_PROGBITS,
                sh_offset: debug_line_off as u64,
                sh_size: r.debug_line.len() as u64,
                sh_addralign: 1,
                ..elf::Shdr::default()
            },
        );
    }
    if has_debug_info {
        elf::write_shdr(
            &mut out,
            &elf::Shdr {
                sh_name: idx_debug_info as u32,
                sh_type: elf::SHT_PROGBITS,
                sh_offset: debug_info_off as u64,
                sh_size: r.debug_info.len() as u64,
                sh_addralign: 1,
                ..elf::Shdr::default()
            },
        );
    }
    if has_debug_abbrev {
        elf::write_shdr(
            &mut out,
            &elf::Shdr {
                sh_name: idx_debug_abbrev as u32,
                sh_type: elf::SHT_PROGBITS,
                sh_offset: debug_abbrev_off as u64,
                sh_size: r.debug_abbrev.len() as u64,
                sh_addralign: 1,
                ..elf::Shdr::default()
            },
        );
    }

    let mut file = std::fs::File::create(path).map_err(|source| AssemblerError::CannotOpen {
        path: path.to_string(),
        source,
    })?;
    file.write_all(&out)
        .and_then(|()| file.flush())
        .map_err(|source| AssemblerError::WriteFailed {
            path: path.to_string(),
            source,
        })
}

fn imm_in_range(
    e: &mut Emit<'_>,
    value: i32,
    min_value: i32,
    max_value: i32,
    mnemonic: &str,
    field: &str,
) -> bool {
    if value < min_value || value > max_value {
        e.set_error(format!(
            "{} {} {} is out of range ({}..{})",
            mnemonic, field, value, min_value, max_value
        ));
        false
    } else {
        true
    }
}

impl Emit<'_> {
    fn set_error(&mut self, message: String) {
        self.error = truncate_error(message);
    }

    fn fail_msg(&mut self, message: &str) -> Result<(), ()> {
        self.set_error(message.to_string());
        Err(())
    }

    fn fail_operands(&mut self, mnemonic: &str) -> Result<(), ()> {
        self.set_error(format!("Invalid operands for instruction: {}", mnemonic));
        Err(())
    }

    fn emit_word(&mut self, word: u32) {
        self.text.extend_from_slice(&word.to_le_bytes());
        self.off += 4;
    }

    fn emit_branch(&mut self, insn: u32, symbol: &[u8], reloc_type: i32) -> Result<(), ()> {
        self.relocs.push(AsmReloc {
            offset: self.off,
            symbol: bytes_to_string(symbol),
            r#type: reloc_type,
        });
        self.text.extend_from_slice(&insn.to_le_bytes());
        self.off += 4;
        Ok(())
    }
}

const EXACT_FORMS: [(&str, &str, u32); 8] = [
    ("stp", "x29, x30, [sp, #-16]!", 0xA9BF_7BFD),
    ("ldp", "x29, x30, [sp], #16", 0xA8C1_7BFD),
    ("str", "x0, [sp, #-16]!", 0xF81F_0FE0),
    ("ldr", "x0, [sp], #16", 0xF841_07E0),
    ("str", "x0, [x29, #-8]", 0xF81F_83A0),
    ("ldr", "x0, [x29, #-8]", 0xF85F_83A0),
    ("mov", "x29, sp", 0x9100_03FD),
    ("mov", "sp, x29", 0x9100_03BF),
];

/// Encode one instruction line and append its word to `e.text`.
fn encode_line(e: &mut Emit<'_>, mnemonic: &str, operands: &[u8]) -> Result<(), ()> {
    for (mn, ops, encoding) in EXACT_FORMS {
        if mnemonic == mn && slice_eq(operands, ops) {
            e.emit_word(encoding);
            return Ok(());
        }
    }

    if mnemonic == "movk" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let Some(imm) = parse_int(after_char(ops.get(1).copied().unwrap_or(&[]), b'#')) else {
            return e.fail_operands(mnemonic);
        };
        let mut shift = 0i32;
        if ops.len() >= 3 {
            let op2 = ops.get(2).copied().unwrap_or(&[]);
            if let Some(hp) = find_char(op2, b'#') {
                let Some(parsed) = parse_int(sub(op2, hp + 1, None)) else {
                    return e.fail_operands(mnemonic);
                };
                shift = parsed;
            }
        }
        if !imm_in_range(e, imm, 0, 65535, mnemonic, "immediate") {
            return Err(());
        }
        if !(0..=48).contains(&shift) || shift % 16 != 0 {
            e.set_error(format!(
                "{} shift {} is out of range (0, 16, 32, 48)",
                mnemonic, shift
            ));
            return Err(());
        }
        let insn = 0xF280_0000
            | (((shift / 16) as u32 & 0x3) << 21)
            | (((imm as u32) & 0xFFFF) << 5)
            | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "fmov" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_msg("Invalid floating-point move instruction");
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let first0 = op0.first().copied();
        let first1 = op1.first().copied();
        let (base, ok) = match (first0, first1) {
            (Some(b's'), Some(b'w')) => (0x1E27_0000u32, true),
            (Some(b'd'), Some(b'x')) => (0x9E67_0000u32, true),
            (Some(b'w'), Some(b's')) => (0x1E26_0000u32, true),
            (Some(b'x'), Some(b'd')) => (0x9E66_0000u32, true),
            _ => (0, false),
        };
        if !ok {
            return e.fail_msg("Invalid floating-point move instruction");
        }
        let (Some(rd), Some(rn)) = (parse_int(sub(op0, 1, None)), parse_int(sub(op1, 1, None)))
        else {
            return e.fail_msg("Invalid floating-point move instruction");
        };
        let insn = base | (((rn as u32) & 0x1F) << 5) | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "scvtf" | "ucvtf") {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let Some(rd) = fregnum(op0) else {
            return e.fail_operands(mnemonic);
        };
        if !matches!(op1.first(), Some(&b'w') | Some(&b'x')) {
            return e.fail_operands(mnemonic);
        }
        let rn = regnum(op1);
        if rn < 0 {
            return e.fail_operands(mnemonic);
        }
        let is_double = op0.first() == Some(&b'd');
        let is_unsigned = mnemonic == "ucvtf";
        let is_64 = op1.first() == Some(&b'x');
        let base = 0x1E22_0000u32
            | if is_unsigned { 0x0001_0000 } else { 0 }
            | if is_double { 0x0040_0000 } else { 0 }
            | if is_64 { 0x8000_0000 } else { 0 };
        let insn = base | (((rn as u32) & 0x1F) << 5) | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "fcvt" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let (Some(rd), Some(rn)) = (fregnum(op0), fregnum(op1)) else {
            return e.fail_operands(mnemonic);
        };
        let base = match (op0.first(), op1.first()) {
            (Some(b'd'), Some(b's')) => 0x1E22_C000u32,
            (Some(b's'), Some(b'd')) => 0x1E62_4000u32,
            _ => return e.fail_operands(mnemonic),
        };
        let insn = base | (((rn as u32) & 0x1F) << 5) | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "fcvtzs" | "fcvtzu") {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let is_unsigned = mnemonic == "fcvtzu";
        let is_64 = op0.first() == Some(&b'x');
        let is_double = op1.first() == Some(&b'd');
        let rd = regnum(op0);
        let Some(rn) = fregnum(op1) else {
            return e.fail_operands(mnemonic);
        };
        if rd < 0 {
            return e.fail_operands(mnemonic);
        }
        // fcvtzs: sf | type | 0 0 | rmode=11111 | opcode=000 | 000000 | Rn | Rd.
        // The 64-bit form is the sf=1 modifier, not a different opcode.
        let base = match (is_double, is_unsigned) {
            (false, false) => 0x1E38_0000u32,
            (false, true) => 0x1E39_0000u32,
            (true, false) => 0x1E78_0000u32,
            (true, true) => 0x1E79_0000u32,
        } | if is_64 { 0x8000_0000 } else { 0 };
        let insn = base | (((rn as u32) & 0x1F) << 5) | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "fneg" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let (Some(rd), Some(rn)) = (parse_int(sub(op0, 1, None)), parse_int(sub(op1, 1, None)))
        else {
            return e.fail_operands(mnemonic);
        };
        let is_double = op0.first() == Some(&b'd');
        let insn = (if is_double { 0x1E61_4000 } else { 0x1E21_4000 })
            | (((rn as u32) & 0x1F) << 5)
            | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "fcmp" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let (Some(rn), Some(rm)) = (parse_int(sub(op0, 1, None)), parse_int(sub(op1, 1, None)))
        else {
            return e.fail_operands(mnemonic);
        };
        let is_double = op0.first() == Some(&b'd');
        let insn = (if is_double { 0x1E60_2000 } else { 0x1E20_2000 })
            | (((rm as u32) & 0x1F) << 16)
            | (((rn as u32) & 0x1F) << 5);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "fadd" | "fsub" | "fmul" | "fdiv") {
        let ops = split_operands(operands);
        if ops.len() < 3 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let op2 = ops.get(2).copied().unwrap_or(&[]);
        let (Some(rd), Some(rn), Some(rm)) = (
            parse_int(sub(op0, 1, None)),
            parse_int(sub(op1, 1, None)),
            parse_int(sub(op2, 1, None)),
        ) else {
            return e.fail_operands(mnemonic);
        };
        let is_double = op0.first() == Some(&b'd');
        let opbase = match mnemonic {
            "fadd" => {
                if is_double {
                    0x1E60_2800
                } else {
                    0x1E20_2800
                }
            }
            "fsub" => {
                if is_double {
                    0x1E60_3800
                } else {
                    0x1E20_3800
                }
            }
            "fmul" => {
                if is_double {
                    0x1E60_0800
                } else {
                    0x1E20_0800
                }
            }
            _ => {
                if is_double {
                    0x1E60_1800
                } else {
                    0x1E20_1800
                }
            }
        };
        let insn = opbase
            | (((rm as u32) & 0x1F) << 16)
            | (((rn as u32) & 0x1F) << 5)
            | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "and" | "orr" | "eor") {
        let ops = split_operands(operands);
        if ops.len() < 3 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let op2 = ops.get(2).copied().unwrap_or(&[]);
        let (Some(rd), Some(rn), Some(rm)) = (
            parse_int(sub(op0, 1, None)),
            parse_int(sub(op1, 1, None)),
            parse_int(sub(op2, 1, None)),
        ) else {
            return e.fail_operands(mnemonic);
        };
        let base = match mnemonic {
            "and" => 0x8A00_0000,
            "orr" => 0xAA00_0000,
            _ => 0xCA00_0000,
        };
        let insn = base
            | (((rm as u32) & 0x1F) << 16)
            | (((rn as u32) & 0x1F) << 5)
            | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "lsl" | "lsr" | "asr") {
        let ops = split_operands(operands);
        if ops.len() < 3 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let op2 = ops.get(2).copied().unwrap_or(&[]);
        let is_64 = op0.first() != Some(&b'w');
        let width = if is_64 { 64 } else { 32 };
        let rd = regnum(op0);
        let rn = regnum(op1);
        if rd < 0 || rn < 0 {
            return e.fail_operands(mnemonic);
        }

        if op2.first() == Some(&b'#') {
            let Some(imm) = parse_int(sub(op2, 1, None)) else {
                return e.fail_operands(mnemonic);
            };
            if imm < 0 || imm >= width {
                return e.fail_operands(mnemonic);
            }
            let (immr, imms) = if mnemonic == "lsl" {
                (width - imm, width - 1 - imm)
            } else {
                (imm, width - 1)
            };
            let base = if mnemonic == "asr" {
                if is_64 { 0x9340_0000 } else { 0x1300_0000 }
            } else if is_64 {
                0xD340_0000
            } else {
                0x5300_0000
            };
            let insn = base
                | (((immr as u32) & 0x3F) << 16)
                | (((imms as u32) & 0x3F) << 10)
                | (((rn as u32) & 0x1F) << 5)
                | ((rd as u32) & 0x1F);
            e.emit_word(insn);
            return Ok(());
        }

        let rm = regnum(op2);
        if rm < 0 {
            return e.fail_operands(mnemonic);
        }
        let base = match mnemonic {
            "lsl" => {
                if is_64 {
                    0x9AC0_2000
                } else {
                    0x1AC0_2000
                }
            }
            "lsr" => {
                if is_64 {
                    0x9AC0_2400
                } else {
                    0x1AC0_2400
                }
            }
            _ => {
                if is_64 {
                    0x9AC0_2800
                } else {
                    0x1AC0_2800
                }
            }
        };
        let insn = base
            | (((rm as u32) & 0x1F) << 16)
            | (((rn as u32) & 0x1F) << 5)
            | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "mvn" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let (Some(rd), Some(rm)) = (parse_int(sub(op0, 1, None)), parse_int(sub(op1, 1, None)))
        else {
            return e.fail_operands(mnemonic);
        };
        let insn = 0xAA20_03E0 | (((rm as u32) & 0x1F) << 16) | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "mov" {
        let ops = split_operands(operands);
        if ops.len() != 2 {
            return e.fail_msg("Invalid move instruction");
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let insn;
        if op1.first() == Some(&b'#') {
            let rd = regnum(op0);
            let Some(imm) = parse_int(sub(op1, 1, None)) else {
                return e.fail_msg("Invalid move instruction");
            };
            if imm < 0 {
                if !imm_in_range(e, imm, -65536, -1, mnemonic, "immediate") {
                    return Err(());
                }
                insn = 0x9280_0000 | ((rd as u32) & 0x1F) | (((!(imm as u32)) & 0xFFFF) << 5);
            } else {
                if !imm_in_range(e, imm, 0, 65535, mnemonic, "immediate") {
                    return Err(());
                }
                insn = 0xD280_0000 | ((rd as u32) & 0x1F) | (((imm as u32) & 0xFFFF) << 5);
            }
        } else {
            let rd = regnum(op0);
            let rn = regnum(op1);
            if slice_eq(op0, "sp") || slice_eq(op1, "sp") {
                insn = 0x9100_0000 | ((rd as u32) & 0x1F) | (((rn as u32) & 0x1F) << 5);
            } else {
                insn = 0xAA00_03E0 | (((rn as u32) & 0x1F) << 16) | ((rd as u32) & 0x1F);
            }
        }
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "add" | "sub") {
        let is_sub = mnemonic == "sub";
        let ops = split_operands(operands);
        if ops.len() != 3 {
            return e.fail_msg("Invalid add/subtract instruction");
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let op2 = ops.get(2).copied().unwrap_or(&[]);
        let insn = if op2.first() == Some(&b'#') {
            let rd = regnum(op0);
            let rn = regnum(op1);
            let Some(imm) = parse_int(sub(op2, 1, None)) else {
                return e.fail_msg("Invalid add/subtract instruction");
            };
            if !imm_in_range(e, imm, 0, 4095, mnemonic, "immediate") {
                return Err(());
            }
            (if is_sub { 0xD100_0000 } else { 0x9100_0000 })
                | ((rd as u32) & 0x1F)
                | (((rn as u32) & 0x1F) << 5)
                | (((imm as u32) & 0xFFF) << 10)
        } else {
            let rd = regnum(op0);
            let rn = regnum(op1);
            let rm = regnum(op2);
            (if is_sub { 0xCB00_0000 } else { 0x8B00_0000 })
                | ((rd as u32) & 0x1F)
                | (((rn as u32) & 0x1F) << 5)
                | (((rm as u32) & 0x1F) << 16)
        };
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "udiv" {
        let ops = split_operands(operands);
        if ops.len() < 3 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let rn = regnum(ops.get(1).copied().unwrap_or(&[]));
        let rm = regnum(ops.get(2).copied().unwrap_or(&[]));
        let insn = 0x9AC0_0800
            | ((rd as u32) & 0x1F)
            | (((rn as u32) & 0x1F) << 5)
            | (((rm as u32) & 0x1F) << 16);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "mul" {
        let ops = split_operands(operands);
        if ops.len() < 3 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let rn = regnum(ops.get(1).copied().unwrap_or(&[]));
        let rm = regnum(ops.get(2).copied().unwrap_or(&[]));
        let insn = 0x9B00_7C00
            | ((rd as u32) & 0x1F)
            | (((rn as u32) & 0x1F) << 5)
            | (((rm as u32) & 0x1F) << 16);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "sdiv" {
        let ops = split_operands(operands);
        if ops.len() < 3 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let rn = regnum(ops.get(1).copied().unwrap_or(&[]));
        let rm = regnum(ops.get(2).copied().unwrap_or(&[]));
        let insn = 0x9AC0_0C00
            | ((rd as u32) & 0x1F)
            | (((rn as u32) & 0x1F) << 5)
            | (((rm as u32) & 0x1F) << 16);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "msub" {
        let ops = split_operands(operands);
        if ops.len() < 4 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let rn = regnum(ops.get(1).copied().unwrap_or(&[]));
        let rm = regnum(ops.get(2).copied().unwrap_or(&[]));
        let ra = regnum(ops.get(3).copied().unwrap_or(&[]));
        let insn = 0x9B00_8000
            | ((rd as u32) & 0x1F)
            | (((rn as u32) & 0x1F) << 5)
            | (((ra as u32) & 0x1F) << 10)
            | (((rm as u32) & 0x1F) << 16);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "cmp" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let op0 = ops.first().copied().unwrap_or(&[]);
        let op1 = ops.get(1).copied().unwrap_or(&[]);
        let insn = if ops.len() == 2 && op1.first() == Some(&b'#') {
            let rn = regnum(op0);
            let Some(imm) = parse_int(sub(op1, 1, None)) else {
                return e.fail_operands(mnemonic);
            };
            if !imm_in_range(e, imm, 0, 4095, mnemonic, "immediate") {
                return Err(());
            }
            0xF100_001F | (((rn as u32) & 0x1F) << 5) | (((imm as u32) & 0xFFF) << 10)
        } else {
            let rn = regnum(op0);
            let rm = regnum(op1);
            0xEB00_001F | (((rn as u32) & 0x1F) << 5) | (((rm as u32) & 0x1F) << 16)
        };
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "cset" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let cc = condcode(ops.get(1).copied().unwrap_or(&[]));
        let inverted = cc ^ 1;
        let insn = 0x9A9F_07E0 | ((rd as u32) & 0x1F) | ((inverted as u32) << 12);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "neg" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let rn = regnum(ops.get(1).copied().unwrap_or(&[]));
        let insn = 0xCB00_0000 | ((rd as u32) & 0x1F) | (31u32 << 5) | (((rn as u32) & 0x1F) << 16);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "ret" {
        e.emit_word(0xD65F_03C0);
        return Ok(());
    }

    if matches!(mnemonic, "br" | "blr") {
        let base = if mnemonic == "blr" {
            0xD63F_0000
        } else {
            0xD61F_0000
        };
        let ops = split_operands(operands);
        if ops.is_empty() {
            return e.fail_operands(mnemonic);
        }
        let rn = regnum(ops.first().copied().unwrap_or(&[]));
        e.emit_word(base | (((rn as u32) & 0x1F) << 5));
        return Ok(());
    }

    if let Some(suffix) = mnemonic.strip_prefix("b.") {
        let target = trim(operands);
        let cc = condcode(suffix.as_bytes());
        if cc < 0 {
            return e.fail_msg("Invalid branch condition");
        }
        return e.emit_branch(
            0x5400_0000 | ((cc as u32) & 0xF),
            target,
            ASM_RELOC_CONDBR19,
        );
    }

    if matches!(mnemonic, "cbz" | "cbnz") {
        let comma = find_char(operands, b',');
        let rstr = trim(sub(operands, 0, comma));
        let after = comma.map_or(0, |c| c + 1);
        let target = trim(sub(operands, after, None));
        let base = if mnemonic == "cbnz" {
            0xB500_0000
        } else {
            0xB400_0000
        };
        let rn = regnum(rstr);
        return e.emit_branch(base | ((rn as u32) & 0x1F), target, ASM_RELOC_CONDBR19);
    }

    if matches!(mnemonic, "ldrb" | "strb") {
        let lb = find_char(operands, b'[');
        let rb = find_char(operands, b']');
        let rtstr = trim(sub(operands, 0, lb));
        let inside = trim(bracket_inside(operands, lb, rb));
        let rt = regnum(rtstr);
        let mut base = regnum(inside);
        let mut offset = 0i32;
        if let Some(comma) = find_char(inside, b',') {
            base = regnum(sub(inside, 0, Some(comma)));
            if let Some(parsed) = parse_filtered_int(sub(inside, comma + 1, None)) {
                offset = parsed;
            } else {
                offset = 0;
            }
        }
        let insn = if mnemonic == "ldrb" {
            if !imm_in_range(e, offset, 0, 4095, mnemonic, "offset") {
                return Err(());
            }
            0x3940_0000
                | (((offset as u32) & 0xFFF) << 10)
                | (((base as u32) & 0x1F) << 5)
                | ((rt as u32) & 0x1F)
        } else {
            if !imm_in_range(e, offset, -256, 255, mnemonic, "offset") {
                return Err(());
            }
            let uimm = (offset as u32) & 0x1FF;
            0x3800_0000 | (uimm << 12) | (((base as u32) & 0x1F) << 5) | ((rt as u32) & 0x1F)
        };
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "ldrh" | "strh") {
        let lb = find_char(operands, b'[');
        let rb = find_char(operands, b']');
        let rtstr = trim(sub(operands, 0, lb));
        let inside = trim(bracket_inside(operands, lb, rb));
        let rt = regnum(rtstr);
        let mut offset = 0i32;
        let base = match find_char(inside, b',') {
            Some(comma) => {
                let parsed = parse_filtered_int(sub(inside, comma + 1, None));
                if let Some(value) = parsed {
                    offset = value;
                }
                regnum(sub(inside, 0, Some(comma)))
            }
            None => regnum(inside),
        };
        if !imm_in_range(e, offset, -256, 255, mnemonic, "offset") {
            return Err(());
        }
        let base_word = if mnemonic == "ldrh" {
            0x7840_0000
        } else {
            0x7800_0000
        };
        let insn = base_word
            | (((offset as u32) & 0x1FF) << 12)
            | (((base as u32) & 0x1F) << 5)
            | ((rt as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "ldrsb" | "ldrsh" | "ldrsw") {
        let lb = find_char(operands, b'[');
        let rb = find_char(operands, b']');
        if lb.is_none() || rb.is_none() {
            return e.fail_operands(mnemonic);
        }
        let rtstr = trim(sub(operands, 0, lb));
        let inside = trim(bracket_inside(operands, lb, rb));
        let rt = regnum(rtstr);
        let wide = rtstr.first() == Some(&b'x');
        let (base, offset) = match find_char(inside, b',') {
            Some(comma) => {
                let parsed = parse_filtered_int(sub(inside, comma + 1, None)).unwrap_or(0);
                (regnum(sub(inside, 0, Some(comma))), parsed)
            }
            None => (regnum(inside), 0),
        };
        let (scaled_word, unscaled_word, scale) = match mnemonic {
            "ldrsb" => (
                if wide { 0x3980_0000u32 } else { 0x39C0_0000u32 },
                if wide { 0x3880_0000u32 } else { 0x38C0_0000u32 },
                1,
            ),
            "ldrsh" => (
                if wide { 0x7980_0000u32 } else { 0x79C0_0000u32 },
                if wide { 0x7880_0000u32 } else { 0x78C0_0000u32 },
                2,
            ),
            _ => {
                if !wide {
                    return e.fail_operands(mnemonic);
                }
                (0xB980_0000u32, 0xB880_0000u32, 4)
            }
        };
        let insn = if offset < 0 {
            if !imm_in_range(e, offset, -256, 255, mnemonic, "offset") {
                return Err(());
            }
            let imm9 = (offset as u32) & 0x1FF;
            unscaled_word | (imm9 << 12) | (((base as u32) & 0x1F) << 5) | ((rt as u32) & 0x1F)
        } else {
            if offset % scale != 0 {
                e.set_error(format!("Invalid offset for instruction: {}", mnemonic));
                return Err(());
            }
            let imm = offset / scale;
            if !imm_in_range(e, imm, 0, 4095, mnemonic, "offset") {
                return Err(());
            }
            scaled_word
                | (((imm as u32) & 0xFFF) << 10)
                | (((base as u32) & 0x1F) << 5)
                | ((rt as u32) & 0x1F)
        };
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "b" | "beq" | "bl") {
        let target = trim(operands);
        let (word, reloc_type) = if mnemonic == "bl" {
            (0x9400_0000u32, elf::R_AARCH64_CALL26 as i32)
        } else if mnemonic == "b" {
            (0x1400_0000u32, elf::R_AARCH64_JUMP26 as i32)
        } else {
            (0x5400_0000u32, ASM_RELOC_CONDBR19)
        };
        return e.emit_branch(word, target, reloc_type);
    }

    if matches!(mnemonic, "stp" | "ldp") {
        let lb = find_char(operands, b'[');
        let rb = find_char(operands, b']');
        let regs = trim(sub(operands, 0, lb));
        let inside = trim(bracket_inside(operands, lb, rb));
        let ro = split_operands(regs);
        let first_lb = find_char(operands, b'[');
        let first_rb = find_char(operands, b']');
        let post = find_from(operands, b']', first_lb).is_some()
            && find_from(operands, b',', first_rb).is_some();
        if ro.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let rt = regnum(ro.first().copied().unwrap_or(&[]));
        let rt2 = regnum(ro.get(1).copied().unwrap_or(&[]));
        let mut offset = 0i32;
        let base = match find_char(inside, b',') {
            None => regnum(inside),
            Some(comma) => {
                let immediate = trim(sub(inside, comma + 1, None));
                let Some(parsed) = parse_int(sub(immediate, 1, None)) else {
                    return e.fail_operands(mnemonic);
                };
                offset = parsed;
                regnum(sub(inside, 0, Some(comma)))
            }
        };
        if post {
            let rbp = find_from(operands, b']', rb);
            let after = rbp.map_or(0, |p| p + 1);
            let rest = trim(sub(operands, after, None));
            if find_char(rest, b'#').is_some()
                && let Some(parsed) = parse_filtered_int(rest)
            {
                offset = parsed;
            } else if find_char(rest, b'#').is_some() {
                offset = 0;
            }
        }
        if offset % 8 != 0 {
            e.set_error(format!(
                "{} offset {} is not a multiple of 8",
                mnemonic, offset
            ));
            return Err(());
        }
        let imm7 = offset / 8;
        if !imm_in_range(e, imm7, -64, 63, mnemonic, "offset") {
            return Err(());
        }
        let uimm = (imm7 as u32) & 0x7F;
        let base_word = if mnemonic == "stp" {
            0xA980_0000
        } else {
            0xA8C0_0000
        };
        let insn = base_word
            | (uimm << 15)
            | (((rt2 as u32) & 0x1F) << 10)
            | (((base as u32) & 0x1F) << 5)
            | ((rt as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if matches!(mnemonic, "ldr" | "str") {
        let is_store = mnemonic == "str";
        let lb = find_char(operands, b'[');
        let rb = find_char(operands, b']');
        let rtstr = trim(sub(operands, 0, lb));
        let inside = trim(bracket_inside(operands, lb, rb));
        let rt = regnum(rtstr);
        let mut offset = 0i32;
        let pre = find_from(operands, b'!', rb).is_some();
        let post = find_from(operands, b',', rb).is_some();
        let base = match find_char(inside, b',') {
            None => regnum(inside),
            Some(comma) => {
                let Some(parsed) = parse_filtered_int(sub(inside, comma + 1, None)) else {
                    return e.fail_operands(mnemonic);
                };
                offset = parsed;
                regnum(sub(inside, 0, Some(comma)))
            }
        };
        {
            let rbp = find_from(operands, b']', rb);
            let after = rbp.map_or(0, |p| p + 1);
            let rest = trim(sub(operands, after, None));
            if post && let Some(post_offset) = parse_filtered_int(rest) {
                offset = post_offset;
            }
        }
        if !imm_in_range(e, offset, -256, 255, mnemonic, "offset") {
            return Err(());
        }
        let imm9 = (offset as u32) & 0x1FF;
        let is_w = rtstr.first() == Some(&b'w');
        let low_base = if pre {
            if is_store {
                if is_w { 0xB800_0000 } else { 0xF800_0000 }
            } else if is_w {
                0xB840_0000
            } else {
                0xF840_0000
            }
        } else if post {
            if is_store {
                if is_w { 0xB800_0C00 } else { 0xF800_0C00 }
            } else if is_w {
                0xB840_0C00
            } else {
                0xF840_0C00
            }
        } else if is_store {
            if is_w { 0xB800_0000 } else { 0xF800_0000 }
        } else if is_w {
            0xB840_0000
        } else {
            0xF840_0000
        };
        let insn = low_base | (imm9 << 12) | ((base as u32) << 5) | (rt as u32);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "adr" {
        let ops = split_operands(operands);
        if ops.len() < 2 {
            return e.fail_operands(mnemonic);
        }
        let rd = regnum(ops.first().copied().unwrap_or(&[]));
        let target = trim(ops.get(1).copied().unwrap_or(&[]));
        let Some(label) = label_find(e.labels, target) else {
            e.set_error(format!(
                "Undefined assembler label: {}",
                String::from_utf8_lossy(target)
            ));
            return Err(());
        };
        let delta = label.offset as i64 - e.off as i64;
        if !(-1_048_576..=1_048_575).contains(&delta) {
            e.set_error(format!("adr target is out of range: {}", delta));
            return Err(());
        }
        let insn = 0x1000_0000
            | (((delta & 0x3) as u32) << 29)
            | ((((delta >> 2) & 0x7FFFF) as u32) << 5)
            | ((rd as u32) & 0x1F);
        e.emit_word(insn);
        return Ok(());
    }

    if mnemonic == "svc" {
        e.emit_word(0xD400_0001);
        return Ok(());
    }

    e.set_error(format!("Unknown assembler instruction: {}", mnemonic));
    Err(())
}
