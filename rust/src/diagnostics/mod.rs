//! Diagnostic engine mirroring the C implementation byte-for-byte.

use std::io::Write;

/// Severity levels mirroring `enum tracey_diag_severity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
    Tip,
}

impl Severity {
    fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
            Severity::Tip => "tip",
        }
    }

    fn color(self) -> &'static str {
        match self {
            Severity::Error => "\x1b[1;31m",
            Severity::Warning => "\x1b[1;33m",
            Severity::Note => "\x1b[1;34m",
            Severity::Tip => "\x1b[1;36m",
        }
    }
}

const COLOR_RESET: &str = "\x1b[0m";

/// 1-based source range for a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
}

impl Span {
    /// A single-point span (caret of width one).
    pub fn point(line: usize, column: usize) -> Self {
        Span {
            line,
            column,
            end_line: line,
            end_column: column,
        }
    }
}

/// A note attached to a diagnostic, with its own location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

/// A single stored diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,
    pub flag: Option<String>,
    pub span: Span,
    pub notes: Vec<Note>,
    pub tip: Option<String>,
    pub fix: Option<String>,
}

/// Diagnostic context holding emitted diagnostics and filtering state.
#[derive(Debug, Clone)]
pub struct DiagnosticEngine {
    pub color: bool,
    pub werror: bool,
    pub tips_enabled: bool,
    enabled_flags: Vec<String>,
    disabled_flags: Vec<String>,
    error_flags: Vec<String>,
    diagnostics: Vec<Diagnostic>,
    had_error: bool,
    had_warning: bool,
    had_tip: bool,
}

impl Default for DiagnosticEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl DiagnosticEngine {
    /// Create an empty context with color enabled (matching C defaults).
    pub fn new() -> Self {
        DiagnosticEngine {
            color: true,
            werror: false,
            tips_enabled: false,
            enabled_flags: Vec::new(),
            disabled_flags: Vec::new(),
            error_flags: Vec::new(),
            diagnostics: Vec::new(),
            had_error: false,
            had_warning: false,
            had_tip: false,
        }
    }

    /// Emit a diagnostic, applying suppression and promotion rules.
    pub fn emit(
        &mut self,
        severity: Severity,
        flag: Option<&str>,
        span: Span,
        message: &str,
    ) {
        if severity == Severity::Tip && !self.tips_enabled {
            return;
        }

        if severity == Severity::Warning
            && let Some(flag) = flag
        {
            if self.disabled_flags.iter().any(|f| f == flag) {
                return;
            }
            if !self.enabled_flags.iter().any(|f| f == flag) && !self.enabled_flags.is_empty() {
                return;
            }
        }

        let mut is_error = severity == Severity::Error;
        if severity == Severity::Warning {
            if self.werror {
                is_error = true;
            } else if let Some(flag) = flag
                && self.error_flags.iter().any(|f| f == flag)
            {
                is_error = true;
            }
        }

        let effective = if is_error { Severity::Error } else { severity };
        match effective {
            Severity::Error => self.had_error = true,
            Severity::Warning => self.had_warning = true,
            Severity::Tip => self.had_tip = true,
            Severity::Note => {}
        }

        self.diagnostics.push(Diagnostic {
            severity: effective,
            message: message.to_string(),
            flag: flag.map(str::to_string),
            span,
            notes: Vec::new(),
            tip: None,
            fix: None,
        });
    }

    pub fn flag_enable(&mut self, flag: &str) {
        self.enabled_flags.push(flag.to_string());
    }

    pub fn flag_disable(&mut self, flag: &str) {
        self.disabled_flags.push(flag.to_string());
    }

    pub fn flag_error(&mut self, flag: &str) {
        self.error_flags.push(flag.to_string());
    }

    pub fn flag_is_enabled(&self, flag: &str) -> bool {
        if self.disabled_flags.iter().any(|f| f == flag) {
            return false;
        }
        self.enabled_flags.iter().any(|f| f == flag)
    }

    pub fn flag_is_error(&self, flag: &str) -> bool {
        self.error_flags.iter().any(|f| f == flag)
    }

    /// Attach a note to the most recently emitted diagnostic.
    pub fn note(&mut self, line: usize, column: usize, message: &str) {
        if let Some(last) = self.diagnostics.last_mut() {
            last.notes.push(Note {
                message: message.to_string(),
                line,
                column,
            });
        }
    }

    /// Attach a tip to the most recently emitted diagnostic.
    pub fn tip(&mut self, message: &str) {
        if !self.tips_enabled {
            return;
        }
        if let Some(last) = self.diagnostics.last_mut() {
            last.tip = Some(message.to_string());
        }
    }

    /// Attach a fix-it template to the most recently emitted diagnostic.
    pub fn fix(&mut self, template: &str) {
        if !self.tips_enabled {
            return;
        }
        if let Some(last) = self.diagnostics.last_mut() {
            last.fix = Some(template.to_string());
        }
    }

    pub fn had_error(&self) -> bool {
        self.had_error
    }

    pub fn had_warning(&self) -> bool {
        self.had_warning
    }

    pub fn has_errors(&self) -> bool {
        self.had_error
    }

    pub fn had_tip(&self) -> bool {
        self.had_tip
    }

    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count()
    }

    pub fn diagnostic_count(&self) -> usize {
        self.diagnostics.len()
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Render every diagnostic in GCC-style format, matching the C output.
    ///
    /// `path` is used as `<input>` when empty. `source` supplies the text
    /// for snippets; `None` omits snippets, as in the C implementation.
    pub fn render_all(&self, path: &str, source: Option<&[u8]>) -> Vec<u8> {
        let mut out = Vec::new();
        let display_path = if path.is_empty() { "<input>" } else { path };

        for d in &self.diagnostics {
            let color = if self.color { d.severity.color() } else { "" };
            let reset = if self.color { COLOR_RESET } else { "" };

            out.extend_from_slice(display_path.as_bytes());
            out.extend_from_slice(format!(":{}:{}: ", d.span.line, d.span.column).as_bytes());
            out.extend_from_slice(color.as_bytes());
            out.extend_from_slice(d.severity.label().as_bytes());
            out.extend_from_slice(reset.as_bytes());
            out.push(b' ');
            out.extend_from_slice(d.message.as_bytes());
            if let Some(flag) = &d.flag {
                out.extend_from_slice(format!(" [-W{flag}]").as_bytes());
            }
            out.push(b'\n');

            if let Some(body) = self.format_body(d, source) {
                out.extend_from_slice(&body);
            }
        }

        out
    }

    /// Write every diagnostic to `out` (used by the compiler binaries).
    pub fn print_all(
        &self,
        path: &str,
        source: Option<&[u8]>,
        out: &mut dyn Write,
    ) -> std::io::Result<()> {
        out.write_all(&self.render_all(path, source))
    }

    fn format_body(&self, d: &Diagnostic, source: Option<&[u8]>) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let reset = if self.color { COLOR_RESET } else { "" };
        let caret_color = if self.color {
            d.severity.color()
        } else {
            ""
        };

        if let Some(src) = source
            && !src.is_empty()
        {
            let line = extract_line(src, d.span.line);
            if !line.is_empty() {
                out.extend_from_slice(b"    ");
                append_line_bytes(&mut out, &line);
                out.push(b'\n');

                let start_col = d.span.column;
                let end_col = if d.span.end_column > d.span.column {
                    d.span.end_column
                } else {
                    d.span.column + 1
                };
                let display_col = column_width(&line, start_col);
                let caret_width = end_col.saturating_sub(start_col).max(1);

                out.extend_from_slice(b"    ");
                let spaces = display_col.saturating_sub(1).min(1024);
                out.extend(std::iter::repeat_n(b' ', spaces));
                out.extend_from_slice(caret_color.as_bytes());
                out.extend(std::iter::repeat_n(b'^', caret_width));
                out.extend_from_slice(reset.as_bytes());
                out.push(b'\n');
            }
        }

        for note in &d.notes {
            let note_color = if self.color {
                Severity::Note.color()
            } else {
                ""
            };
            let formatted = format!("    {note_color}note:{reset} {}\n", note.message);
            if formatted.len() > 1023 {
                continue;
            }
            out.extend_from_slice(formatted.as_bytes());

            if let Some(src) = source
                && !src.is_empty()
            {
                let line = extract_line(src, note.line);
                if !line.is_empty() {
                    let display_col = column_width(&line, note.column);
                    out.extend_from_slice(b"    ");
                    append_line_bytes(&mut out, &line);
                    out.push(b'\n');
                    let spaces = 4 + display_col.saturating_sub(1);
                    out.extend(std::iter::repeat_n(b' ', spaces));
                    out.extend_from_slice(note_color.as_bytes());
                    out.push(b'^');
                    out.extend_from_slice(reset.as_bytes());
                    out.push(b'\n');
                }
            }
        }

        if let Some(tip) = &d.tip {
            let tip_color = if self.color {
                Severity::Tip.color()
            } else {
                ""
            };
            let formatted = format!("    {tip_color}tip:{reset} {tip}\n");
            if formatted.len() > 1023 {
                return None;
            }
            out.extend_from_slice(formatted.as_bytes());
        }

        if let (Some(template), Some(src)) = (&d.fix, source)
            && !src.is_empty()
        {
            let start = d.span.column.saturating_sub(1);
            let end = if d.span.end_column > d.span.column {
                d.span.end_column - 1
            } else {
                start + 1
            };
            let line = extract_line(src, d.span.line);
            let mut orig = Vec::new();
            let mut n = 0usize;
            while start + n < end && start + n < line.len() && n + 1 < 256 {
                if let Some(byte) = line.get(start + n) {
                    orig.push(*byte);
                }
                n += 1;
            }
            let orig_text = String::from_utf8_lossy(&orig);
            let replacement = replace_first_percent_s(template, &orig_text);
            let tip_color = if self.color {
                Severity::Tip.color()
            } else {
                ""
            };
            let formatted = format!(
                "    {tip_color}help:{reset} replace `{orig_text}` with `{replacement}`\n"
            );
            if formatted.len() <= 1023 {
                out.extend_from_slice(formatted.as_bytes());
            }
        }

        Some(out)
    }
}

/// Replace the first `%s` in `template` with `value` (C `snprintf` subset).
fn replace_first_percent_s(template: &str, value: &str) -> String {
    match template.find("%s") {
        Some(pos) => {
            let mut result =
                String::with_capacity(template.len() - 2 + value.len());
            result.push_str(&template[..pos]);
            result.push_str(value);
            result.push_str(&template[pos + 2..]);
            result
        }
        None => template.to_string(),
    }
}

/// Extract the requested 1-based source line (up to newline or 1023 bytes).
fn extract_line(content: &[u8], line_no: usize) -> Vec<u8> {
    let mut cur_line = 1usize;
    let mut line_start = 0usize;
    let mut i = 0usize;
    while i < content.len() && cur_line < line_no {
        if content.get(i) == Some(&b'\n') {
            cur_line += 1;
            line_start = i + 1;
        }
        i += 1;
    }

    let mut out = Vec::new();
    let mut pos = line_start;
    while pos < content.len() && content.get(pos) != Some(&b'\n') && out.len() + 1 < 1024 {
        if let Some(byte) = content.get(pos) {
            out.push(*byte);
        }
        pos += 1;
    }
    out
}

/// Copy source line bytes; NUL bytes render as nothing, matching C.
fn append_line_bytes(out: &mut Vec<u8>, line: &[u8]) {
    for &byte in line {
        if byte != 0 {
            out.push(byte);
        }
    }
}

/// Display column reachable from the start of a line; tabs stop every 8.
fn column_width(line: &[u8], target_col: usize) -> usize {
    let mut col = 1usize;
    for &byte in line {
        if byte == 0 || col >= target_col {
            break;
        }
        if byte == b'\t' {
            col = col.div_ceil(8) * 8 + 1;
        } else {
            col += 1;
        }
    }
    col
}
