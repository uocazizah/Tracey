//! Runtime helper emission (stub until Task 13).

use crate::codegen::TargetArch;

/// Emit AArch64 runtime helper routines into `out` (no-op stub).
pub fn emit_runtime_helpers(out: &mut String, arch: TargetArch) {
    let _ = (out, arch);
}
