//! AArch64 code generator mirroring `general/codegen/`.

use crate::ast::{
    BinaryOp, Expr, ExprKind, GlobalDecl, Program, Stmt, StmtKind, StructMember, TypeKind, UnaryOp,
    common_integer_type, eval_float_const, eval_int_const, is_unsigned_int_kind, pointer_to,
    promote_int,
};

/// Target architectures; only AArch64 is implemented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetArch {
    AArch64,
    X86_64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodegenError {
    UnsupportedArch,
    FrameTooLarge,
}

impl std::fmt::Display for CodegenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodegenError::UnsupportedArch => f.write_str("unsupported target architecture"),
            CodegenError::FrameTooLarge => f.write_str("stack frame is too large"),
        }
    }
}

impl std::error::Error for CodegenError {}

/// Options controlling one codegen invocation.
#[derive(Debug, Clone)]
pub struct CodegenOptions<'a> {
    pub source_name: &'a str,
    pub module_id: i32,
    pub emit_runtime_helpers: bool,
    pub optimization_level: i32,
}

#[derive(Debug, Clone)]
struct LocalVar {
    name: String,
    size: i32,
    is_array: bool,
    ty: TypeKind,
    struct_id: i32,
    scope_id: i32,
    offset: i32,
}

#[derive(Debug, Clone)]
struct StrEntry {
    value: String,
    index: i32,
}

struct Ctx<'a> {
    body: String,
    optimization_level: i32,
    locals: Vec<LocalVar>,
    strtab: Vec<StrEntry>,
    label_counter: i32,
    frame_size: i32,
    module_id: i32,
    break_stack: Vec<String>,
    continue_stack: Vec<String>,
    scope_stack: Vec<i32>,
    scope_counter: i32,
    program: &'a Program,
}

fn find_local(locals: &[LocalVar], name: &str, scopes: &[i32]) -> Option<usize> {
    locals
        .iter()
        .enumerate()
        .rev()
        .find(|(_, l)| l.name == name && scopes.contains(&l.scope_id))
        .map(|(i, _)| i)
}

fn member<'p>(program: &'p Program, base_sid: i32, field: &str) -> Option<&'p StructMember> {
    if base_sid < 0 {
        return None;
    }
    let def = program.structs.get(base_sid as usize)?;
    def.members.iter().find(|m| m.name == field)
}

fn is_float_type(t: TypeKind) -> bool {
    matches!(t, TypeKind::Float | TypeKind::Double)
}

fn is_integer_value(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Short
            | TypeKind::UnsignedShort
            | TypeKind::Int
            | TypeKind::UnsignedInt
            | TypeKind::Long
            | TypeKind::UnsignedLong
            | TypeKind::LongLong
            | TypeKind::UnsignedLongLong
            | TypeKind::SizeT
    )
}

fn is_unsigned_integer_value(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::UnsignedShort
            | TypeKind::UnsignedInt
            | TypeKind::UnsignedLong
            | TypeKind::UnsignedLongLong
            | TypeKind::SizeT
    )
}

/// Element type produced when indexing a pointer or array of type `t`.
fn element_type(t: TypeKind) -> TypeKind {
    match t {
        TypeKind::CharPtr => TypeKind::Char,
        TypeKind::BoolPtr => TypeKind::Bool,
        TypeKind::UnsignedIntPtr => TypeKind::UnsignedInt,
        TypeKind::ShortPtr => TypeKind::Short,
        TypeKind::UnsignedShortPtr => TypeKind::UnsignedShort,
        TypeKind::LongPtr => TypeKind::Long,
        TypeKind::UnsignedLongPtr => TypeKind::UnsignedLong,
        TypeKind::LongLongPtr => TypeKind::LongLong,
        TypeKind::UnsignedLongLongPtr => TypeKind::UnsignedLongLong,
        TypeKind::SizeTPtr => TypeKind::SizeT,
        TypeKind::FloatPtr => TypeKind::Float,
        TypeKind::DoublePtr => TypeKind::Double,
        TypeKind::StructPtr => TypeKind::Struct,
        TypeKind::PtrPtr => TypeKind::IntPtr,
        _ => TypeKind::Int,
    }
}

fn decay_array_type(t: TypeKind) -> TypeKind {
    match t {
        TypeKind::Int => TypeKind::IntPtr,
        TypeKind::UnsignedInt => TypeKind::UnsignedIntPtr,
        TypeKind::Char => TypeKind::CharPtr,
        TypeKind::Bool => TypeKind::BoolPtr,
        TypeKind::Short => TypeKind::ShortPtr,
        TypeKind::UnsignedShort => TypeKind::UnsignedShortPtr,
        TypeKind::Long => TypeKind::LongPtr,
        TypeKind::UnsignedLong => TypeKind::UnsignedLongPtr,
        TypeKind::LongLong => TypeKind::LongLongPtr,
        TypeKind::UnsignedLongLong => TypeKind::UnsignedLongLongPtr,
        TypeKind::SizeT => TypeKind::SizeTPtr,
        TypeKind::Float => TypeKind::FloatPtr,
        TypeKind::Double => TypeKind::DoublePtr,
        other => other,
    }
}

fn infer_struct_id(program: &Program, locals: &[LocalVar], scopes: &[i32], e: &Expr) -> i32 {
    match &e.kind {
        ExprKind::Ident { name } => match find_local(locals, name, scopes) {
            Some(idx) => match locals.get(idx) {
                Some(local) if matches!(local.ty, TypeKind::Struct | TypeKind::StructPtr) => {
                    local.struct_id
                }
                _ => -1,
            },
            None => -1,
        },
        ExprKind::Call { callee, .. } => {
            for f in &program.functions {
                if f.name == *callee && f.return_type == TypeKind::Struct {
                    return f.return_struct_id;
                }
            }
            -1
        }
        ExprKind::Deref { operand } => {
            if let ExprKind::Ident { name } = &operand.kind
                && let Some(idx) = find_local(locals, name, scopes)
                && let Some(local) = locals.get(idx)
                && local.ty == TypeKind::StructPtr
            {
                return local.struct_id;
            }
            infer_struct_id(program, locals, scopes, operand)
        }
        ExprKind::Addr { operand } => {
            if let ExprKind::Ident { name } = &operand.kind
                && let Some(idx) = find_local(locals, name, scopes)
                && let Some(local) = locals.get(idx)
                && local.ty == TypeKind::Struct
            {
                return local.struct_id;
            }
            infer_struct_id(program, locals, scopes, operand)
        }
        ExprKind::Index { base, .. } => {
            let base_sid = infer_struct_id(program, locals, scopes, base);
            if base_sid < 0
                && let ExprKind::Ident { name } = &base.kind
                && let Some(idx) = find_local(locals, name, scopes)
                && let Some(local) = locals.get(idx)
                && local.ty == TypeKind::Struct
            {
                return local.struct_id;
            }
            base_sid
        }
        ExprKind::Member { base, field } => {
            let base_sid = infer_struct_id(program, locals, scopes, base);
            if base_sid < 0 {
                return -1;
            }
            let Some(def) = program.structs.get(base_sid as usize) else {
                return -1;
            };
            for m in &def.members {
                if m.name == *field {
                    return m.struct_id;
                }
            }
            -1
        }
        _ => -1,
    }
}

fn infer_type(program: &Program, locals: &[LocalVar], scopes: &[i32], e: &Expr) -> TypeKind {
    match &e.kind {
        ExprKind::Int { ty, .. } => {
            if *ty == TypeKind::Void {
                TypeKind::Int
            } else {
                *ty
            }
        }
        ExprKind::Bool { .. } => TypeKind::Bool,
        ExprKind::Real { is_float, .. } => {
            if *is_float {
                TypeKind::Float
            } else {
                TypeKind::Double
            }
        }
        ExprKind::String { .. } => TypeKind::CharPtr,
        ExprKind::Char { .. } => TypeKind::Char,
        ExprKind::Ident { name } => match find_local(locals, name, scopes) {
            Some(idx) => locals.get(idx).map(|l| l.ty).unwrap_or(TypeKind::Int),
            None => program
                .globals
                .iter()
                .find(|g| g.name == *name)
                .map(|g| g.ty)
                .unwrap_or(TypeKind::Int),
        },
        ExprKind::Index { base, .. } => {
            let bt = infer_type(program, locals, scopes, base);
            if bt == TypeKind::Struct {
                TypeKind::Struct
            } else {
                element_type(bt)
            }
        }
        ExprKind::Addr { operand } => {
            let t = infer_type(program, locals, scopes, operand);
            pointer_to(t).unwrap_or(TypeKind::IntPtr)
        }
        ExprKind::Deref { operand } => {
            let t = infer_type(program, locals, scopes, operand);
            element_type(t)
        }
        ExprKind::Unary { op, operand } => {
            if *op == UnaryOp::LogNot {
                TypeKind::Bool
            } else {
                infer_type(program, locals, scopes, operand)
            }
        }
        ExprKind::Binary { op, left, right } => {
            let lt = infer_type(program, locals, scopes, left);
            let rt = infer_type(program, locals, scopes, right);
            if matches!(
                op,
                BinaryOp::Eq
                    | BinaryOp::Ne
                    | BinaryOp::Lt
                    | BinaryOp::Gt
                    | BinaryOp::Le
                    | BinaryOp::Ge
                    | BinaryOp::LogAnd
                    | BinaryOp::LogOr
            ) {
                return TypeKind::Bool;
            }
            if matches!(op, BinaryOp::ShiftLeft | BinaryOp::ShiftRight) {
                return promote_int(lt);
            }
            if matches!(
                op,
                BinaryOp::Mod | BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor
            ) {
                return common_integer_type(lt, rt);
            }
            if rt == TypeKind::Double || lt == TypeKind::Double {
                TypeKind::Double
            } else if rt == TypeKind::Float || lt == TypeKind::Float {
                TypeKind::Float
            } else {
                common_integer_type(lt, rt)
            }
        }
        ExprKind::Call { callee, .. } => {
            for f in &program.functions {
                if f.name == *callee {
                    if f.return_type == TypeKind::Struct {
                        return TypeKind::StructPtr;
                    }
                    if f.return_type == TypeKind::FuncPtr {
                        return TypeKind::FuncPtr;
                    }
                    return f.return_type;
                }
            }
            TypeKind::Int
        }
        ExprKind::Ternary { then_branch, .. } => infer_type(program, locals, scopes, then_branch),
        ExprKind::Sizeof { .. } => TypeKind::Int,
        ExprKind::Member { base, field } => {
            let base_sid = infer_struct_id(program, locals, scopes, base);
            let Some(m) = member(program, base_sid, field) else {
                return TypeKind::Int;
            };
            if m.is_array {
                decay_array_type(m.ty)
            } else {
                m.ty
            }
        }
        ExprKind::InitList { .. } => TypeKind::Int,
        ExprKind::Cast { ty, .. } => *ty,
    }
}

fn type_size(program: &Program, ty: TypeKind, struct_id: i32) -> usize {
    match ty {
        TypeKind::Char | TypeKind::Bool => 1,
        TypeKind::Short | TypeKind::UnsignedShort => 2,
        TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float => 4,
        TypeKind::Struct => {
            if struct_id >= 0
                && let Some(def) = program.structs.get(struct_id as usize)
                && def.size != 0
            {
                return def.size;
            }
            8
        }
        _ => 8,
    }
}

fn member_array_size(
    program: &Program,
    locals: &[LocalVar],
    scopes: &[i32],
    e: &Expr,
) -> Option<usize> {
    let ExprKind::Member { base, field } = &e.kind else {
        return None;
    };
    let base_sid = infer_struct_id(program, locals, scopes, base);
    let m = member(program, base_sid, field)?;
    if !m.is_array {
        return None;
    }
    if m.ty == TypeKind::Struct {
        if m.struct_id < 0 {
            return None;
        }
        let def = program.structs.get(m.struct_id as usize)?;
        Some(m.element_count.wrapping_mul(def.size))
    } else {
        Some(m.element_count.wrapping_mul(8))
    }
}

fn eval_const(program: &Program, locals: &[LocalVar], scopes: &[i32], e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Int { value, .. } => Some(*value),
        ExprKind::Bool { value } => Some(if *value { 1 } else { 0 }),
        ExprKind::Char { value } => Some(*value as i64),
        ExprKind::Sizeof {
            is_type,
            ty,
            struct_id,
            operand,
            ..
        } => {
            let sz: usize;
            if *is_type {
                sz = type_size(program, *ty, *struct_id);
            } else if let Some(inner) = operand
                && let Some(s) = member_array_size(program, locals, scopes, inner)
            {
                sz = s;
            } else if let Some(inner) = operand {
                let t = infer_type(program, locals, scopes, inner);
                let sid = if t == TypeKind::Struct {
                    infer_struct_id(program, locals, scopes, inner)
                } else {
                    -1
                };
                sz = type_size(program, t, sid);
            } else {
                return None;
            }
            Some(sz as i64)
        }
        ExprKind::Unary { op, operand } => {
            let v = eval_const(program, locals, scopes, operand)?;
            match op {
                UnaryOp::Neg => Some(v.wrapping_neg()),
                UnaryOp::LogNot => Some(i64::from(v == 0)),
                UnaryOp::BitNot => Some(!v),
                _ => None,
            }
        }
        ExprKind::Binary { op, left, right } => {
            let a = eval_const(program, locals, scopes, left)?;
            let b = eval_const(program, locals, scopes, right)?;
            match op {
                BinaryOp::Add => Some(a.wrapping_add(b)),
                BinaryOp::Sub => Some(a.wrapping_sub(b)),
                BinaryOp::Mul => Some(a.wrapping_mul(b)),
                BinaryOp::Div => {
                    if b == 0 {
                        return None;
                    }
                    a.checked_div(b)
                }
                BinaryOp::Mod => {
                    if b == 0 {
                        return None;
                    }
                    a.checked_rem(b)
                }
                BinaryOp::Eq => Some(i64::from(a == b)),
                BinaryOp::Ne => Some(i64::from(a != b)),
                BinaryOp::Lt => Some(i64::from(a < b)),
                BinaryOp::Gt => Some(i64::from(a > b)),
                BinaryOp::Le => Some(i64::from(a <= b)),
                BinaryOp::Ge => Some(i64::from(a >= b)),
                BinaryOp::LogAnd => Some(i64::from(a != 0 && b != 0)),
                BinaryOp::LogOr => Some(i64::from(a != 0 || b != 0)),
                BinaryOp::BitAnd => Some(a & b),
                BinaryOp::BitOr => Some(a | b),
                BinaryOp::BitXor => Some(a ^ b),
                BinaryOp::ShiftLeft => {
                    if !(0..64).contains(&b) {
                        return None;
                    }
                    Some(((a as u64) << (b as u32)) as i64)
                }
                BinaryOp::ShiftRight => {
                    if !(0..64).contains(&b) {
                        return None;
                    }
                    Some(a >> (b as u32))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

impl<'a> Ctx<'a> {
    fn emit(&mut self, s: &str) {
        self.body.push_str("    ");
        self.body.push_str(s);
        self.body.push('\n');
    }

    fn emitf(&mut self, s: String) {
        self.emit(&s);
    }

    fn new_label(&mut self, prefix: &str) -> String {
        let label = format!("{prefix}{}", self.label_counter);
        self.label_counter += 1;
        label
    }

    fn get_str(&mut self, s: &str) -> i32 {
        let s = match s.find('\0') {
            Some(pos) => &s[..pos],
            None => s,
        };
        for entry in &self.strtab {
            if entry.value == s {
                return entry.index;
            }
        }
        let index = self.strtab.len() as i32;
        self.strtab.push(StrEntry {
            value: s.to_string(),
            index,
        });
        index
    }

    fn add_local(
        &mut self,
        name: &str,
        size: i32,
        is_array: bool,
        ty: TypeKind,
        struct_id: i32,
        scope_id: i32,
    ) {
        self.locals.push(LocalVar {
            name: name.to_string(),
            size,
            is_array,
            ty,
            struct_id,
            scope_id,
            offset: 0,
        });
    }

    fn resolve_local(&self, name: &str) -> Option<usize> {
        find_local(&self.locals, name, &self.scope_stack)
    }

    fn resolved_offset(&self, name: &str) -> i32 {
        self.resolve_local(name)
            .and_then(|i| self.locals.get(i))
            .map(|l| l.offset)
            .unwrap_or(0)
    }

    fn load_imm_reg(&mut self, reg: &str, bits: u64) {
        self.emitf(format!("mov {reg}, #{}", bits & 0xFFFF));
        self.emitf(format!("movk {reg}, #{}, lsl #16", (bits >> 16) & 0xFFFF));
        self.emitf(format!("movk {reg}, #{}, lsl #32", (bits >> 32) & 0xFFFF));
        self.emitf(format!("movk {reg}, #{}, lsl #48", (bits >> 48) & 0xFFFF));
    }

    fn load_immediate(&mut self, bits: u64) {
        self.load_imm_reg("x0", bits);
    }

    fn emit_add_imm(&mut self, reg: &str, imm: u64) {
        if imm <= 4095 {
            self.emitf(format!("add {reg}, {reg}, #{imm}"));
        } else {
            self.load_imm_reg("x16", imm);
            self.emitf(format!("add {reg}, {reg}, x16"));
        }
    }

    fn emit_local_addr(&mut self, reg: &str, off: i32) {
        if off < 0 {
            let magnitude = (-(off as i64)) as u64;
            if magnitude <= 4095 {
                self.emitf(format!("sub {reg}, x29, #{magnitude}"));
                return;
            }
            self.load_imm_reg("x16", magnitude);
            self.emitf(format!("sub {reg}, x29, x16"));
            return;
        }
        if (off as u64) <= 4095 {
            self.emitf(format!("add {reg}, x29, #{off}"));
            return;
        }
        self.load_imm_reg("x16", off as u64);
        self.emitf(format!("add {reg}, x29, x16"));
    }

    fn emit_local_load(&mut self, mnemonic: &str, reg: &str, off: i32) {
        if (-256..=255).contains(&off) {
            self.emitf(format!("{mnemonic} {reg}, [x29, #{off}]"));
            return;
        }
        self.emit_local_addr("x16", off);
        self.emitf(format!("{mnemonic} {reg}, [x16]"));
    }

    fn emit_local_store(&mut self, mnemonic: &str, reg: &str, off: i32) {
        if (-256..=255).contains(&off) {
            self.emitf(format!("{mnemonic} {reg}, [x29, #{off}]"));
            return;
        }
        self.emit_local_addr("x16", off);
        self.emitf(format!("{mnemonic} {reg}, [x16]"));
    }

    fn local_type(&self, name: &str) -> TypeKind {
        self.resolve_local(name)
            .and_then(|i| self.locals.get(i))
            .map(|l| l.ty)
            .unwrap_or(TypeKind::Int)
    }

    fn global_type(&self, name: &str) -> Option<TypeKind> {
        self.program
            .globals
            .iter()
            .find(|g| g.name == name)
            .map(|g| g.ty)
    }

    fn global_label(&self, name: &str) -> String {
        format!("L{}glob_{}", self.module_id, name)
    }

    fn emit_global_addr(&mut self, reg: &str, name: &str) {
        let label = self.global_label(name);
        self.emitf(format!("adr {reg}, {label}"));
    }

    /// Loads a scalar global using its declared width and signedness.
    fn emit_global_load(&mut self, xreg: &str, name: &str, ty: TypeKind) {
        let wreg = xreg.replacen('x', "w", 1);
        self.emit_global_addr("x16", name);
        match ty {
            TypeKind::Char => self.emitf(format!("ldrsb {xreg}, [x16]")),
            TypeKind::Short => self.emitf(format!("ldrsh {xreg}, [x16]")),
            TypeKind::UnsignedShort => self.emitf(format!("ldrh {wreg}, [x16]")),
            TypeKind::Int => self.emitf(format!("ldrsw {xreg}, [x16]")),
            TypeKind::UnsignedInt | TypeKind::Float => self.emitf(format!("ldr {wreg}, [x16]")),
            _ => self.emitf(format!("ldr {xreg}, [x16]")),
        }
    }

    /// Stores `xreg` into a scalar global using its declared width.
    fn emit_global_store(&mut self, xreg: &str, name: &str, ty: TypeKind) {
        let wreg = xreg.replacen('x', "w", 1);
        self.emit_global_addr("x16", name);
        match ty {
            TypeKind::Char | TypeKind::Bool => self.emitf(format!("strb {wreg}, [x16]")),
            TypeKind::Short | TypeKind::UnsignedShort => self.emitf(format!("strh {wreg}, [x16]")),
            TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float => {
                self.emitf(format!("str {wreg}, [x16]"))
            }
            _ => self.emitf(format!("str {xreg}, [x16]")),
        }
    }

    /// Loads a scalar local using its declared width and signedness.
    fn emit_scalar_load(&mut self, xreg: &str, off: i32, ty: TypeKind) {
        let wreg = xreg.replacen('x', "w", 1);
        match ty {
            TypeKind::Char => self.emit_local_load("ldrsb", xreg, off),
            TypeKind::Short => self.emit_local_load("ldrsh", xreg, off),
            TypeKind::UnsignedShort => self.emit_local_load("ldrh", &wreg, off),
            TypeKind::Int => self.emit_local_load("ldrsw", xreg, off),
            TypeKind::UnsignedInt | TypeKind::Float => self.emit_local_load("ldr", &wreg, off),
            _ => self.emit_local_load("ldr", xreg, off),
        }
    }

    /// Stores x0 into a scalar local using its declared width.
    fn emit_scalar_store(&mut self, xreg: &str, off: i32, ty: TypeKind) {
        let wreg = xreg.replacen('x', "w", 1);
        match ty {
            TypeKind::Char => self.emit_local_store("strb", &wreg, off),
            TypeKind::Short | TypeKind::UnsignedShort => self.emit_local_store("strh", &wreg, off),
            TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float => {
                self.emit_local_store("str", &wreg, off)
            }
            _ => self.emit_local_store("str", xreg, off),
        }
    }

    /// Loads the value at the address in x0 using the pointee width.
    fn emit_mem_load(&mut self, ty: TypeKind) {
        match ty {
            TypeKind::Char => self.emit("ldrsb x0, [x0]"),
            TypeKind::Bool => self.emit("ldrb w0, [x0]"),
            TypeKind::Short => self.emit("ldrsh x0, [x0]"),
            TypeKind::UnsignedShort => self.emit("ldrh w0, [x0]"),
            TypeKind::Int => self.emit("ldrsw x0, [x0]"),
            TypeKind::UnsignedInt | TypeKind::Float => self.emit("ldr w0, [x0]"),
            _ => self.emit("ldr x0, [x0]"),
        }
    }

    /// Stores x0 at the address in x1 using the pointee width.
    fn emit_mem_store(&mut self, ty: TypeKind) {
        match ty {
            TypeKind::Char | TypeKind::Bool => self.emit("strb w0, [x1]"),
            TypeKind::Short | TypeKind::UnsignedShort => self.emit("strh w0, [x1]"),
            TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float => self.emit("str w0, [x1]"),
            _ => self.emit("str x0, [x1]"),
        }
    }

    /// Loads through a pointer/array base type at the address in x0.
    fn emit_index_load(&mut self, bt: TypeKind) {
        match bt {
            TypeKind::CharPtr => self.emit_mem_load(TypeKind::Char),
            TypeKind::BoolPtr => self.emit_mem_load(TypeKind::Bool),
            TypeKind::ShortPtr => self.emit_mem_load(TypeKind::Short),
            TypeKind::UnsignedShortPtr => self.emit_mem_load(TypeKind::UnsignedShort),
            TypeKind::IntPtr => self.emit_mem_load(TypeKind::Int),
            TypeKind::UnsignedIntPtr => self.emit_mem_load(TypeKind::UnsignedInt),
            TypeKind::FloatPtr => self.emit_mem_load(TypeKind::Float),
            _ => self.emit("ldr x0, [x0]"),
        }
    }

    /// Stores x0 through a pointer/array base type at the address in x1.
    fn emit_index_store(&mut self, bt: TypeKind) {
        match bt {
            TypeKind::CharPtr | TypeKind::BoolPtr => self.emit("strb w0, [x1]"),
            TypeKind::ShortPtr | TypeKind::UnsignedShortPtr => self.emit("strh w0, [x1]"),
            TypeKind::IntPtr | TypeKind::UnsignedIntPtr | TypeKind::FloatPtr => {
                self.emit("str w0, [x1]")
            }
            _ => self.emit("str x0, [x1]"),
        }
    }

    fn emit_adjust_sp(&mut self, mnemonic: &str, mut amount: usize) {
        while amount > 0 {
            let chunk = if amount > 4095 { 4095 } else { amount };
            self.emitf(format!("{mnemonic} sp, sp, #{chunk}"));
            amount -= chunk;
        }
    }

    fn emit_sp_plus(&mut self, reg: &str, mut amount: usize) {
        self.emitf(format!("mov {reg}, sp"));
        while amount > 0 {
            let chunk = if amount > 4095 { 4095 } else { amount };
            self.emitf(format!("add {reg}, {reg}, #{chunk}"));
            amount -= chunk;
        }
    }

    fn collect_vars_stmt(
        &mut self,
        s: &Stmt,
        scope_id: i32,
        next_scope: &mut i32,
    ) -> Result<(), CodegenError> {
        match &s.kind {
            StmtKind::Block { statements } => {
                *next_scope += 1;
                let block_scope = *next_scope;
                for st in statements {
                    self.collect_vars_stmt(st, block_scope, next_scope)?;
                }
            }
            StmtKind::VarDecl {
                ty,
                struct_id,
                name,
                array_size,
                ..
            } => {
                let mut sz: i32 = 8;
                let mut t = *ty;
                let sid = *struct_id;
                if t == TypeKind::Struct
                    && sid >= 0
                    && let Some(def) = self.program.structs.get(sid as usize)
                {
                    let struct_sz = if def.size == 0 { 8 } else { def.size };
                    if *array_size > 0 {
                        let total = array_size
                            .checked_mul(struct_sz)
                            .ok_or(CodegenError::FrameTooLarge)?;
                        sz = i32::try_from(total).map_err(|_| CodegenError::FrameTooLarge)?;
                    } else {
                        sz = i32::try_from(struct_sz).map_err(|_| CodegenError::FrameTooLarge)?;
                    }
                } else if *array_size > 0 {
                    let total = array_size
                        .checked_mul(8)
                        .ok_or(CodegenError::FrameTooLarge)?;
                    sz = i32::try_from(total).map_err(|_| CodegenError::FrameTooLarge)?;
                    t = decay_array_type(t);
                }
                self.add_local(name, sz, *array_size > 0, t, sid, scope_id);
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                self.collect_vars_stmt(then_branch, scope_id, next_scope)?;
                if let Some(branch) = else_branch {
                    self.collect_vars_stmt(branch, scope_id, next_scope)?;
                }
            }
            StmtKind::DoWhile { body, .. } => self.collect_vars_stmt(body, scope_id, next_scope)?,
            StmtKind::Switch {
                cases,
                default_body,
                ..
            } => {
                for case in cases {
                    if let Some(body) = &case.body {
                        self.collect_vars_stmt(body, scope_id, next_scope)?;
                    }
                }
                if let Some(body) = default_body {
                    self.collect_vars_stmt(body, scope_id, next_scope)?;
                }
            }
            StmtKind::While { body, .. } => self.collect_vars_stmt(body, scope_id, next_scope)?,
            StmtKind::For { init, body, .. } => {
                *next_scope += 1;
                let for_scope = *next_scope;
                if let Some(init_stmt) = init {
                    self.collect_vars_stmt(init_stmt, for_scope, next_scope)?;
                }
                self.collect_vars_stmt(body, for_scope, next_scope)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn gen_printf(&mut self, args: &[Expr]) {
        if args.is_empty() {
            return;
        }
        let Some(first) = args.first() else {
            return;
        };
        let ExprKind::String { value: fmt_owned } = &first.kind else {
            return;
        };
        let fmt = match fmt_owned.find('\0') {
            Some(pos) => &fmt_owned[..pos],
            None => fmt_owned.as_str(),
        };
        let bytes = fmt.as_bytes();
        let len = bytes.len();
        let mut seg = String::new();
        let mut argi = 1usize;
        let mut i = 0usize;
        let prefix = format!("L{}str", self.module_id);

        while i < len {
            let c = bytes.get(i).copied().unwrap_or(0);
            if c == b'%' {
                if !seg.is_empty() {
                    let idx = self.get_str(&seg);
                    self.emitf(format!("adr x0, {prefix}{idx}"));
                    self.emit("bl __tracey_print_str");
                    seg.clear();
                }
                if i + 1 < len {
                    let spec = bytes.get(i + 1).copied().unwrap_or(0);
                    i += 1;
                    if spec == b'd' {
                        if argi < args.len()
                            && let Some(arg) = args.get(argi)
                        {
                            self.gen_expr(arg);
                            argi += 1;
                        }
                        self.emit("bl __tracey_print_int");
                    } else if spec == b's' {
                        if argi < args.len()
                            && let Some(arg) = args.get(argi)
                        {
                            self.gen_expr(arg);
                            argi += 1;
                        }
                        self.emit("bl __tracey_print_str");
                    } else if spec == b'%' {
                        seg.push('%');
                    }
                }
            } else {
                // Push the UTF-8 character (or raw byte) as-is.
                if c < 0x80 {
                    seg.push(c as char);
                } else {
                    let rest = fmt.get(i..).unwrap_or("");
                    if let Some(ch) = rest.chars().next() {
                        seg.push(ch);
                        i += ch.len_utf8();
                        continue;
                    }
                }
            }
            i += 1;
        }
        if !seg.is_empty() {
            let idx = self.get_str(&seg);
            self.emitf(format!("adr x0, {prefix}{idx}"));
            self.emit("bl __tracey_print_str");
        }
    }

    fn gen_addr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Ident { name } => {
                let idx = self.resolve_local(name);
                let o = self.resolved_offset(name);
                if idx.is_none() && self.global_type(name).is_some() {
                    self.emit_global_addr("x0", name);
                    return;
                }
                if let Some(idx) = idx
                    && let Some(local) = self.locals.get(idx)
                    && local.ty == TypeKind::StructPtr
                {
                    self.emit_local_load("ldr", "x0", o);
                    return;
                }
                self.emit_local_addr("x0", o);
            }
            ExprKind::Member { base, field } => {
                let base_sid = infer_struct_id(self.program, &self.locals, &self.scope_stack, base);
                let off = member(self.program, base_sid, field)
                    .map(|m| m.offset)
                    .unwrap_or(0);
                self.gen_addr(base);
                if off != 0 {
                    self.emit_add_imm("x0", off as u64);
                }
            }
            ExprKind::Index { base, index } => {
                let bt = infer_type(self.program, &self.locals, &self.scope_stack, base);
                let mut stride: i32 = 8;
                if bt == TypeKind::CharPtr {
                    stride = 1;
                } else if bt == TypeKind::Struct {
                    let mut sid: i32 = -1;
                    if let ExprKind::Ident { name } = &base.kind {
                        if let Some(li) = self.resolve_local(name)
                            && let Some(local) = self.locals.get(li)
                        {
                            sid = local.struct_id;
                        }
                    } else {
                        sid = infer_struct_id(self.program, &self.locals, &self.scope_stack, base);
                    }
                    if sid >= 0
                        && let Some(def) = self.program.structs.get(sid as usize)
                    {
                        stride = def.size as i32;
                    }
                    if stride <= 0 {
                        stride = 8;
                    }
                }
                self.gen_expr(base);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_expr(index);
                self.emit("mov x1, x0");
                self.emit("ldr x0, [sp]");
                self.emit("add sp, sp, #16");
                self.load_imm_reg("x2", stride as u64);
                self.emit("mul x3, x1, x2");
                self.emit("add x0, x0, x3");
            }
            ExprKind::Deref { operand } => {
                self.gen_expr(operand);
            }
            _ => {
                self.gen_expr(e);
            }
        }
    }

    fn gen_expr(&mut self, e: &Expr) {
        if self.optimization_level >= 1
            && let Some(cv) = eval_const(self.program, &self.locals, &self.scope_stack, e)
        {
            self.load_immediate(cv as u64);
            return;
        }

        match &e.kind {
            ExprKind::Int { value, .. } => {
                self.load_immediate(*value as u64);
            }
            ExprKind::Bool { value } => {
                self.emitf(format!("mov x0, #{}", if *value { 1 } else { 0 }));
            }
            ExprKind::Char { value } => {
                self.emitf(format!("mov x0, #{value}"));
            }
            ExprKind::Real { value, is_float } => {
                let bits: u64 = if *is_float {
                    let fv = *value as f32;
                    fv.to_bits() as u64
                } else {
                    value.to_bits()
                };
                self.load_immediate(bits);
            }
            ExprKind::String { value } => {
                let idx = self.get_str(value);
                self.emitf(format!("adr x0, L{}str{}", self.module_id, idx));
            }
            ExprKind::Ident { name } => {
                let li = self.resolve_local(name);
                let o = self.resolved_offset(name);
                let is_array = li
                    .and_then(|idx| self.locals.get(idx))
                    .map(|l| l.is_array)
                    .unwrap_or(false);
                let mut is_func = false;
                if li.is_none() && self.program.functions.iter().any(|f| f.name == *name) {
                    is_func = true;
                }
                if is_func {
                    self.emitf(format!("adr x0, {name}"));
                    return;
                }
                if li.is_none()
                    && let Some(gt) = self.global_type(name)
                {
                    self.emit_global_load("x0", name, gt);
                    return;
                }
                if is_array {
                    self.emit_local_addr("x0", o);
                } else {
                    let ty = self.local_type(name);
                    self.emit_scalar_load("x0", o, ty);
                }
            }
            ExprKind::Index { base, index } => {
                let bt = infer_type(self.program, &self.locals, &self.scope_stack, base);
                let mut stride: i32 = 8;
                if bt == TypeKind::CharPtr {
                    stride = 1;
                }
                self.gen_expr(base);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_expr(index);
                self.emit("mov x1, x0");
                self.emit("ldr x0, [sp]");
                self.emit("add sp, sp, #16");
                self.load_imm_reg("x2", stride as u64);
                self.emit("mul x3, x1, x2");
                self.emit("add x0, x0, x3");
                self.emit_index_load(bt);
            }
            ExprKind::Addr { operand } => match &operand.kind {
                ExprKind::Ident { name } => {
                    if self.resolve_local(name).is_none() && self.global_type(name).is_some() {
                        self.emit_global_addr("x0", name);
                    } else {
                        let o = self.resolved_offset(name);
                        self.emit_local_addr("x0", o);
                    }
                }
                ExprKind::Member { .. } | ExprKind::Index { .. } => {
                    self.gen_addr(operand);
                }
                _ => self.gen_expr(operand),
            },
            ExprKind::Deref { operand } => {
                let pt = infer_type(self.program, &self.locals, &self.scope_stack, operand);
                self.gen_expr(operand);
                self.emit_index_load(pt);
            }
            ExprKind::Unary { op, operand } => {
                self.gen_expr(operand);
                match op {
                    UnaryOp::Neg => {
                        let t = infer_type(self.program, &self.locals, &self.scope_stack, operand);
                        if t == TypeKind::Double {
                            self.emit("fmov d0, x0");
                            self.emit("fneg d0, d0");
                            self.emit("fmov x0, d0");
                        } else if t == TypeKind::Float {
                            self.emit("fmov s0, w0");
                            self.emit("fneg s0, s0");
                            self.emit("fmov w0, s0");
                        } else {
                            self.emit("neg x0, x0");
                            self.emit_integer_cast(promote_int(t));
                        }
                    }
                    UnaryOp::LogNot => {
                        self.emit("cmp x0, #0");
                        self.emit("cset x0, eq");
                    }
                    UnaryOp::BitNot => {
                        let t = infer_type(self.program, &self.locals, &self.scope_stack, operand);
                        self.emit("mvn x0, x0");
                        self.emit_integer_cast(promote_int(t));
                    }
                    UnaryOp::PreInc | UnaryOp::PreDec | UnaryOp::PostInc | UnaryOp::PostDec => {
                        let is_inc = matches!(op, UnaryOp::PreInc | UnaryOp::PostInc);
                        let is_post = matches!(op, UnaryOp::PostInc | UnaryOp::PostDec);
                        if let ExprKind::Ident { name } = &operand.kind {
                            let global_modify = self.resolve_local(name).is_none()
                                && self.global_type(name).is_some();
                            let o = self.resolved_offset(name);
                            let ty = if global_modify {
                                self.global_type(name).unwrap_or(TypeKind::Int)
                            } else {
                                self.local_type(name)
                            };
                            if global_modify {
                                self.emit_global_load("x1", name, ty);
                            } else {
                                self.emit_scalar_load("x1", o, ty);
                            }
                            // Reserve a scratch slot: [sp] is the bottom of the
                            // frame and would otherwise clobber a local.
                            self.emit("sub sp, sp, #16");
                            self.emit("str x1, [sp]");
                            self.emit("mov x0, x1");
                            if is_inc {
                                self.emit("add x0, x0, #1");
                            } else {
                                self.emit("sub x0, x0, #1");
                            }
                            self.emit_integer_cast(ty);
                            if global_modify {
                                self.emit_global_store("x0", name, ty);
                            } else {
                                self.emit_scalar_store("x0", o, ty);
                            }
                            if is_post {
                                self.emit("ldr x0, [sp]");
                            }
                            self.emit("add sp, sp, #16");
                        } else {
                            match &operand.kind {
                                ExprKind::Deref { operand: inner } => {
                                    self.gen_expr(inner);
                                }
                                ExprKind::Member { .. } => {
                                    self.gen_addr(operand);
                                }
                                ExprKind::Index { base, index } => {
                                    let bt = infer_type(
                                        self.program,
                                        &self.locals,
                                        &self.scope_stack,
                                        base,
                                    );
                                    let stride: i32 = if bt == TypeKind::CharPtr { 1 } else { 8 };
                                    self.gen_expr(base);
                                    self.emit("sub sp, sp, #16");
                                    self.emit("str x0, [sp]");
                                    self.gen_expr(index);
                                    self.emit("mov x1, x0");
                                    self.emit("ldr x0, [sp]");
                                    self.emit("add sp, sp, #16");
                                    self.load_imm_reg("x2", stride as u64);
                                    self.emit("mul x1, x1, x2");
                                    self.emit("add x0, x0, x1");
                                }
                                _ => {}
                            }
                            let ty =
                                infer_type(self.program, &self.locals, &self.scope_stack, operand);
                            self.emit("sub sp, sp, #32");
                            self.emit("str x0, [sp]");
                            self.emit_mem_load(ty);
                            self.emit("str x0, [sp, #8]");
                            if is_inc {
                                self.emit("add x0, x0, #1");
                            } else {
                                self.emit("sub x0, x0, #1");
                            }
                            self.emit_integer_cast(ty);
                            self.emit("ldr x1, [sp]");
                            self.emit_mem_store(ty);
                            if is_post {
                                self.emit("ldr x0, [sp, #8]");
                            }
                            self.emit("add sp, sp, #32");
                        }
                    }
                }
            }
            ExprKind::Call { callee, args } => {
                self.gen_call(callee, args);
            }
            ExprKind::Ternary {
                condition,
                then_branch,
                else_branch,
            } => {
                let else_l = self.new_label(".LternaryElse");
                let end_l = self.new_label(".LternaryEnd");
                self.gen_expr(condition);
                self.emit("cmp x0, #0");
                self.emitf(format!("beq {else_l}"));
                self.gen_expr(then_branch);
                self.emitf(format!("b {end_l}"));
                self.emitf(format!("{else_l}:"));
                self.gen_expr(else_branch);
                self.emitf(format!("{end_l}:"));
            }
            ExprKind::Member { base, field } => {
                let base_sid = infer_struct_id(self.program, &self.locals, &self.scope_stack, base);
                let member_ref = member(self.program, base_sid, field);
                let mt = member_ref.map(|m| m.ty).unwrap_or(TypeKind::Int);
                let is_array = member_ref.map(|m| m.is_array).unwrap_or(false);
                if is_array {
                    self.gen_addr(e);
                    return;
                }
                self.gen_addr(e);
                if mt == TypeKind::Char {
                    self.emit("ldrsb x0, [x0]");
                } else if mt == TypeKind::Bool {
                    self.emit("ldrb w0, [x0]");
                } else if mt == TypeKind::Short {
                    self.emit("ldrsh x0, [x0]");
                } else if mt == TypeKind::UnsignedShort {
                    self.emit("ldrh w0, [x0]");
                } else if mt == TypeKind::Int {
                    self.emit("ldrsw x0, [x0]");
                } else if matches!(mt, TypeKind::UnsignedInt | TypeKind::Float) {
                    self.emit("ldr w0, [x0]");
                } else {
                    self.emit("ldr x0, [x0]");
                }
            }
            ExprKind::Binary { op, left, right } => {
                self.gen_binary(*op, left, right);
            }
            ExprKind::Sizeof {
                is_type,
                ty,
                struct_id,
                operand,
                ..
            } => {
                let mut sz: usize = 8;
                if *is_type {
                    sz = type_size(self.program, *ty, *struct_id);
                } else if let Some(inner) = operand
                    && let Some(s) =
                        member_array_size(self.program, &self.locals, &self.scope_stack, inner)
                {
                    sz = s;
                } else if let Some(inner) = operand {
                    if let ExprKind::Ident { name } = &inner.kind {
                        let idx = self.resolve_local(name);
                        let is_array_local = idx
                            .and_then(|i| self.locals.get(i))
                            .map(|l| l.is_array)
                            .unwrap_or(false);
                        if is_array_local {
                            sz = idx
                                .and_then(|i| self.locals.get(i))
                                .map(|l| l.size as usize)
                                .unwrap_or(8);
                        } else {
                            let t =
                                infer_type(self.program, &self.locals, &self.scope_stack, inner);
                            let sid = if t == TypeKind::Struct {
                                infer_struct_id(
                                    self.program,
                                    &self.locals,
                                    &self.scope_stack,
                                    inner,
                                )
                            } else {
                                -1
                            };
                            sz = type_size(self.program, t, sid);
                        }
                    } else {
                        let t = infer_type(self.program, &self.locals, &self.scope_stack, inner);
                        let sid = if t == TypeKind::Struct {
                            infer_struct_id(self.program, &self.locals, &self.scope_stack, inner)
                        } else {
                            -1
                        };
                        sz = type_size(self.program, t, sid);
                    }
                }
                self.load_immediate(sz as u64);
            }
            ExprKind::InitList { .. } => {
                self.emit("mov x0, #0");
            }
            ExprKind::Cast { ty, operand, .. } => {
                self.gen_expr(operand);
                let from = infer_type(self.program, &self.locals, &self.scope_stack, operand);
                self.emit_conversion(from, *ty);
            }
        }
    }

    /// Normalizes the integer in `x0` to `to`'s width and signedness.
    fn emit_integer_cast(&mut self, to: TypeKind) {
        match to {
            TypeKind::Char => {
                self.emit("lsl x0, x0, #56");
                self.emit("asr x0, x0, #56");
            }
            TypeKind::Short => {
                self.emit("lsl x0, x0, #48");
                self.emit("asr x0, x0, #48");
            }
            TypeKind::UnsignedShort => {
                self.emit("lsl x0, x0, #48");
                self.emit("lsr x0, x0, #48");
            }
            TypeKind::Int => {
                self.emit("lsl x0, x0, #32");
                self.emit("asr x0, x0, #32");
            }
            TypeKind::UnsignedInt => {
                self.emit("lsl x0, x0, #32");
                self.emit("lsr x0, x0, #32");
            }
            TypeKind::Bool => {
                self.emit("cmp x0, #0");
                self.emit("cset x0, ne");
            }
            _ => {}
        }
    }

    /// Converts the integer in `gpr` into `freg`, honoring source width and
    /// signedness.
    fn emit_int_to_fp(&mut self, freg: &str, gpr: &str, from: TypeKind, _to_double: bool) {
        let is_64 = matches!(
            from,
            TypeKind::Long
                | TypeKind::UnsignedLong
                | TypeKind::LongLong
                | TypeKind::UnsignedLongLong
                | TypeKind::SizeT
        );
        let src = if is_64 {
            gpr.to_string()
        } else {
            gpr.replacen('x', "w", 1)
        };
        let unsigned = matches!(
            from,
            TypeKind::UnsignedInt
                | TypeKind::UnsignedShort
                | TypeKind::UnsignedLong
                | TypeKind::UnsignedLongLong
                | TypeKind::SizeT
        );
        let mnemonic = if unsigned { "ucvtf" } else { "scvtf" };
        self.emitf(format!("{mnemonic} {freg}, {src}"));
    }

    /// Moves a raw operand from `gpr` into `freg` for an FP operation.
    ///
    /// Integer operands are converted; float operands are reinterpreted so a
    /// single- and double-precision mix promotes without silent bit punning.
    fn emit_fp_operand(&mut self, freg: &str, gpr: &str, ty: TypeKind, use_double: bool) {
        let wreg = gpr.replacen('x', "w", 1);
        if !is_float_type(ty) {
            self.emit_int_to_fp(freg, gpr, ty, use_double);
            return;
        }
        if use_double {
            if ty == TypeKind::Double {
                self.emitf(format!("fmov {freg}, {gpr}"));
            } else {
                self.emitf(format!("fmov s31, {wreg}"));
                self.emitf(format!("fcvt {freg}, s31"));
            }
        } else {
            self.emitf(format!("fmov {freg}, {wreg}"));
        }
    }

    /// Converts the value in x0 from `from` to `to`.
    ///
    /// Floats travel in general-purpose registers as raw bits between
    /// expressions, so a conversion moves them through `s`/`d` registers and
    /// lets the FP unit do the work.
    fn emit_conversion(&mut self, from: TypeKind, to: TypeKind) {
        if from == to {
            return;
        }
        let from_float = is_float_type(from);
        let to_float = is_float_type(to);
        let from_int = is_integer_value(from);
        let to_int = is_integer_value(to);
        let to_i64 = matches!(
            to,
            TypeKind::Long
                | TypeKind::UnsignedLong
                | TypeKind::LongLong
                | TypeKind::UnsignedLongLong
                | TypeKind::SizeT
        );
        match (from_float, to_float) {
            (false, false) => {
                if from_int && to_int {
                    self.emit_integer_cast(to);
                }
            }
            (false, true) => {
                if to == TypeKind::Double {
                    self.emit_int_to_fp("d0", "x0", from, true);
                    self.emit("fmov x0, d0");
                } else {
                    self.emit_int_to_fp("s0", "x0", from, false);
                    self.emit("fmov w0, s0");
                }
            }
            (true, false) => {
                if from == TypeKind::Float {
                    self.emit("fmov s0, w0");
                    let unsigned = is_unsigned_integer_value(to);
                    let mnemonic = if unsigned { "fcvtzu" } else { "fcvtzs" };
                    if to_i64 {
                        self.emitf(format!("{mnemonic} x0, s0"));
                    } else {
                        self.emitf(format!("{mnemonic} w0, s0"));
                    }
                } else {
                    self.emit("fmov d0, x0");
                    let unsigned = is_unsigned_integer_value(to);
                    let mnemonic = if unsigned { "fcvtzu" } else { "fcvtzs" };
                    if to_i64 {
                        self.emitf(format!("{mnemonic} x0, d0"));
                    } else {
                        self.emitf(format!("{mnemonic} w0, d0"));
                    }
                }
                self.emit_integer_cast(to);
            }
            (true, true) => {
                if from == TypeKind::Float {
                    self.emit("fmov s0, w0");
                    self.emit("fcvt d0, s0");
                    self.emit("fmov x0, d0");
                } else {
                    self.emit("fmov d0, x0");
                    self.emit("fcvt s0, d0");
                    self.emit("fmov w0, s0");
                }
            }
        }
    }

    fn gen_call(&mut self, callee: &str, args: &[Expr]) {
        let argc = args.len();
        match callee {
            "input_int" => {
                self.emit("bl __tracey_input_int");
                return;
            }
            "print" => {
                let mut is_string_arg = false;
                if let Some(a) = args.first() {
                    self.gen_expr(a);
                    if matches!(a.kind, ExprKind::String { .. })
                        || infer_type(self.program, &self.locals, &self.scope_stack, a)
                            == TypeKind::CharPtr
                    {
                        is_string_arg = true;
                    }
                }
                self.emit(if is_string_arg {
                    "bl __tracey_print_str"
                } else {
                    "bl __tracey_print_int"
                });
                return;
            }
            "input_str" => {
                if argc >= 2
                    && let (Some(a0), Some(a1)) = (args.first(), args.get(1))
                {
                    self.gen_expr(a0);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(a1);
                    self.emit("mov x1, x0");
                    self.emit("ldr x0, [sp]");
                    self.emit("add sp, sp, #16");
                }
                self.emit("bl __tracey_input_str");
                return;
            }
            "printf" => {
                self.gen_printf(args);
                return;
            }
            "puts" => {
                if let Some(a) = args.first() {
                    self.gen_expr(a);
                }
                self.emit("bl __tracey_puts");
                return;
            }
            "putchar" => {
                if let Some(a) = args.first() {
                    self.gen_expr(a);
                }
                self.emit("bl __tracey_putchar");
                return;
            }
            "getchar" => {
                self.emit("bl __tracey_getchar");
                return;
            }
            "fget" => {
                if let Some(a) = args.first() {
                    self.gen_expr(a);
                }
                self.emit("bl __tracey_fget");
                return;
            }
            "scanf" | "scanfs" => {
                for arg in args {
                    self.gen_expr(arg);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                }
                let mut ai = argc;
                while ai > 0 {
                    self.emitf(format!("ldr x{}, [sp]", ai - 1));
                    self.emit("add sp, sp, #16");
                    ai -= 1;
                }
                self.emit(if callee == "scanf" {
                    "bl __tracey_scanf"
                } else {
                    "bl __tracey_scanfs"
                });
                return;
            }
            "fgets" => {
                if argc >= 2
                    && let (Some(a0), Some(a1)) = (args.first(), args.get(1))
                {
                    self.gen_expr(a0);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(a1);
                    self.emit("mov x1, x0");
                    self.emit("ldr x0, [sp]");
                    self.emit("add sp, sp, #16");
                }
                self.emit("bl __tracey_input_str");
                return;
            }
            _ => {}
        }

        let mut ret_struct = false;
        let mut rsz: usize = 8;
        let n = argc;
        let buf_size: usize = if n > 0 { (n * 8 + 15) & !15usize } else { 0 };
        let mut asz: usize = 0;
        if let Some(f) = self
            .program
            .functions
            .iter()
            .find(|f| f.name == callee && f.return_type == TypeKind::Struct)
        {
            ret_struct = true;
            rsz = f
                .return_struct_id
                .try_into()
                .ok()
                .and_then(|sid: usize| self.program.structs.get(sid))
                .map(|s| s.size)
                .unwrap_or(8);
            if rsz == 0 {
                rsz = 8;
            }
        }
        if ret_struct {
            asz = (rsz + 15) & !15usize;
            if asz == 0 {
                asz = 16;
            }
        }

        if buf_size + asz > 0 {
            self.emit_adjust_sp("sub", buf_size + asz);
        }

        let param_types: Vec<TypeKind> = self
            .program
            .functions
            .iter()
            .find(|f| f.name == callee)
            .map(|f| f.params.iter().map(|p| p.ty).collect())
            .unwrap_or_default();
        for (i, arg) in args.iter().enumerate() {
            let arg_ty = infer_type(self.program, &self.locals, &self.scope_stack, arg);
            if arg_ty == TypeKind::Struct {
                self.gen_addr(arg);
            } else {
                self.gen_expr(arg);
                if let Some(param) = param_types.get(i) {
                    self.emit_conversion(arg_ty, *param);
                }
            }
            if i * 8 <= 255 {
                self.emitf(format!("str x0, [sp, #{}]", i * 8));
            } else {
                self.emit_sp_plus("x9", i * 8);
                self.emit("str x0, [x9]");
            }
        }

        let nreg = if n < 8 { n } else { 8 };
        for i in 0..nreg {
            self.emitf(format!("ldr x{i}, [sp, #{}]", i * 8));
        }

        if ret_struct {
            self.emit_sp_plus("x8", buf_size);
        }

        if n > 8 {
            self.emit("add sp, sp, #64");
        }

        let fpi = self.resolve_local(callee);
        let is_func_ptr = fpi
            .and_then(|idx| self.locals.get(idx))
            .map(|l| l.ty == TypeKind::FuncPtr)
            .unwrap_or(false);
        if is_func_ptr {
            let o = self.resolved_offset(callee);
            self.emit_local_load("ldr", "x9", o);
            self.emit("blr x9");
        } else {
            self.emitf(format!("bl {callee}"));
        }

        let add = (if ret_struct { buf_size } else { buf_size + asz }) - if n > 8 { 64 } else { 0 };
        if add > 0 {
            self.emit_adjust_sp("add", add);
        }
        if ret_struct {
            self.emit("mov x0, sp");
        }
    }

    fn gen_binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr) {
        if op == BinaryOp::Assign {
            match &left.kind {
                ExprKind::Ident { name } => {
                    let li = self.resolve_local(name);
                    if li.is_none()
                        && let Some(dst) = self.global_type(name)
                    {
                        let rhs_ty =
                            infer_type(self.program, &self.locals, &self.scope_stack, right);
                        self.gen_expr(right);
                        self.emit_conversion(rhs_ty, dst);
                        self.emit_global_store("x0", name, dst);
                        return;
                    }
                    let o = self.resolved_offset(name);
                    let is_struct = li
                        .and_then(|idx| self.locals.get(idx))
                        .map(|l| l.ty == TypeKind::Struct)
                        .unwrap_or(false);
                    let rhs_ty = infer_type(self.program, &self.locals, &self.scope_stack, right);
                    if is_struct && matches!(rhs_ty, TypeKind::Struct | TypeKind::StructPtr) {
                        let sid = li
                            .and_then(|idx| self.locals.get(idx))
                            .map(|l| l.struct_id)
                            .unwrap_or(-1);
                        let mut sz: usize = 8;
                        if sid >= 0
                            && let Some(def) = self.program.structs.get(sid as usize)
                        {
                            sz = def.size;
                        }
                        if sz == 0 {
                            sz = 8;
                        }
                        if rhs_ty == TypeKind::Struct {
                            // Copying struct storage: take the source address.
                            self.gen_addr(right);
                        } else {
                            self.gen_expr(right);
                        }
                        self.emit("sub sp, sp, #16");
                        self.emit("str x0, [sp]");
                        self.emit_local_addr("x1", o);
                        self.emit("ldr x0, [sp]");
                        self.emit("add sp, sp, #16");
                        self.load_imm_reg("x2", sz as u64);
                        let loop_l = self.new_label(".Lcopyloop");
                        let done_l = self.new_label(".Lcopydone");
                        self.emitf(format!("cbz x2, {done_l}"));
                        self.emitf(format!("{loop_l}:"));
                        self.emit("ldrb w3, [x0]");
                        self.emit("strb w3, [x1]");
                        self.emit("add x0, x0, #1");
                        self.emit("add x1, x1, #1");
                        self.emit("sub x2, x2, #1");
                        self.emitf(format!("cbnz x2, {loop_l}"));
                        self.emitf(format!("{done_l}:"));
                        return;
                    }
                    self.gen_expr(right);
                    let dst = self.local_type(name);
                    self.emit_conversion(rhs_ty, dst);
                    self.emit_scalar_store("x0", o, dst);
                    return;
                }
                ExprKind::Index { base, index } => {
                    let bt = infer_type(self.program, &self.locals, &self.scope_stack, base);
                    let mut stride: i32 = 8;
                    if bt == TypeKind::CharPtr {
                        stride = 1;
                    } else if bt == TypeKind::Struct {
                        let sid =
                            infer_struct_id(self.program, &self.locals, &self.scope_stack, base);
                        if sid >= 0
                            && let Some(def) = self.program.structs.get(sid as usize)
                        {
                            stride = def.size as i32;
                        }
                        if stride <= 0 {
                            stride = 8;
                        }
                    }
                    self.gen_expr(base);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(index);
                    self.emit("mov x1, x0");
                    self.emit("ldr x0, [sp]");
                    self.emit("add sp, sp, #16");
                    self.load_imm_reg("x2", stride as u64);
                    self.emit("mul x3, x1, x2");
                    self.emit("add x0, x0, x3");
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(right);
                    let rhs = infer_type(self.program, &self.locals, &self.scope_stack, right);
                    self.emit_conversion(rhs, element_type(bt));
                    self.emit("ldr x1, [sp]");
                    self.emit("add sp, sp, #16");
                    self.emit_index_store(bt);
                    return;
                }
                ExprKind::Deref { operand } => {
                    let pt = infer_type(self.program, &self.locals, &self.scope_stack, operand);
                    self.gen_expr(operand);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(right);
                    let rhs = infer_type(self.program, &self.locals, &self.scope_stack, right);
                    self.emit_conversion(rhs, element_type(pt));
                    self.emit("ldr x1, [sp]");
                    self.emit("add sp, sp, #16");
                    self.emit_index_store(pt);
                    return;
                }
                ExprKind::Member { base, field } => {
                    let base_sid =
                        infer_struct_id(self.program, &self.locals, &self.scope_stack, base);
                    let member_ref = member(self.program, base_sid, field);
                    let mt = member_ref.map(|m| m.ty).unwrap_or(TypeKind::Int);
                    self.gen_addr(left);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(right);
                    let rhs = infer_type(self.program, &self.locals, &self.scope_stack, right);
                    self.emit_conversion(rhs, mt);
                    self.emit("ldr x1, [sp]");
                    self.emit("add sp, sp, #16");
                    if matches!(mt, TypeKind::Char | TypeKind::Bool) {
                        self.emit("strb w0, [x1]");
                    } else if matches!(mt, TypeKind::Short | TypeKind::UnsignedShort) {
                        self.emit("strh w0, [x1]");
                    } else if matches!(mt, TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float)
                    {
                        self.emit("str w0, [x1]");
                    } else {
                        self.emit("str x0, [x1]");
                    }
                    return;
                }
                _ => {
                    return;
                }
            }
        }

        if matches!(
            op,
            BinaryOp::AddAssign
                | BinaryOp::SubAssign
                | BinaryOp::MulAssign
                | BinaryOp::DivAssign
                | BinaryOp::ModAssign
                | BinaryOp::ShlAssign
                | BinaryOp::ShrAssign
                | BinaryOp::AndAssign
                | BinaryOp::OrAssign
                | BinaryOp::XorAssign
        ) {
            if let ExprKind::Member { base, field } = &left.kind {
                let base_sid = infer_struct_id(self.program, &self.locals, &self.scope_stack, base);
                let mt = member(self.program, base_sid, field)
                    .map(|m| m.ty)
                    .unwrap_or(TypeKind::Int);
                self.gen_expr(left);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_addr(left);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_expr(right);
                self.emit("mov x1, x0");
                self.emit("ldr x0, [sp, #16]");
                self.emit_compound(op, right, mt);
                self.emit("ldr x2, [sp]");
                self.emit("add sp, sp, #32");
                if matches!(mt, TypeKind::Char | TypeKind::Bool) {
                    self.emit("strb w0, [x2]");
                } else if matches!(mt, TypeKind::Short | TypeKind::UnsignedShort) {
                    self.emit("strh w0, [x2]");
                } else if matches!(mt, TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float) {
                    self.emit("str w0, [x2]");
                } else {
                    self.emit("str x0, [x2]");
                }
                return;
            }
            if let ExprKind::Ident { name } = &left.kind {
                if self.resolve_local(name).is_none()
                    && let Some(ty) = self.global_type(name)
                {
                    self.emit_global_load("x0", name, ty);
                    self.emit("sub sp, sp, #16");
                    self.emit("str x0, [sp]");
                    self.gen_expr(right);
                    self.emit("mov x1, x0");
                    self.emit("ldr x0, [sp]");
                    self.emit("add sp, sp, #16");
                    self.emit_compound(op, right, ty);
                    self.emit_global_store("x0", name, ty);
                    return;
                }
                let o = self.resolved_offset(name);
                let ty = self.local_type(name);
                self.emit_scalar_load("x0", o, ty);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_expr(right);
                self.emit("mov x1, x0");
                self.emit("ldr x0, [sp]");
                self.emit("add sp, sp, #16");
                self.emit_compound(op, right, ty);
                self.emit_scalar_store("x0", o, ty);
                return;
            }
            if let ExprKind::Index { base, .. } = &left.kind {
                let bt = infer_type(self.program, &self.locals, &self.scope_stack, base);
                self.gen_addr(left);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.emit_index_load(bt);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_expr(right);
                self.emit("mov x1, x0");
                self.emit("ldr x0, [sp]");
                self.emit_compound(op, right, element_type(bt));
                self.emit("ldr x1, [sp, #16]");
                self.emit("add sp, sp, #32");
                self.emit_index_store(bt);
                return;
            }
            if let ExprKind::Deref { operand } = &left.kind {
                let pt = infer_type(self.program, &self.locals, &self.scope_stack, operand);
                self.gen_addr(left);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.emit_index_load(pt);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                self.gen_expr(right);
                self.emit("mov x1, x0");
                self.emit("ldr x0, [sp]");
                self.emit_compound(op, right, element_type(pt));
                self.emit("ldr x1, [sp, #16]");
                self.emit("add sp, sp, #32");
                self.emit_index_store(pt);
                return;
            }
            return;
        }

        if matches!(op, BinaryOp::ShiftLeft | BinaryOp::ShiftRight)
            && let ExprKind::Int { value, .. } = &right.kind
            && (0..64).contains(value)
        {
            let shift_ty = promote_int(infer_type(
                self.program,
                &self.locals,
                &self.scope_stack,
                left,
            ));
            self.gen_expr(left);
            self.emit_integer_cast(shift_ty);
            if op == BinaryOp::ShiftLeft {
                self.emitf(format!("lsl x0, x0, #{value}"));
            } else if is_unsigned_int_kind(shift_ty) {
                self.emitf(format!("lsr x0, x0, #{value}"));
            } else {
                self.emitf(format!("asr x0, x0, #{value}"));
            }
            self.emit_integer_cast(shift_ty);
            return;
        }

        // Logical operators short-circuit: the right operand must not be
        // evaluated when the left operand already decides the result.
        if matches!(op, BinaryOp::LogAnd | BinaryOp::LogOr) {
            let skip_l = self.new_label(".LlogSkip");
            let end_l = self.new_label(".LlogEnd");
            self.gen_expr(left);
            self.emit("cmp x0, #0");
            self.emitf(format!(
                "{} {skip_l}",
                if op == BinaryOp::LogAnd {
                    "beq"
                } else {
                    "b.ne"
                }
            ));
            self.gen_expr(right);
            self.emit("cmp x0, #0");
            self.emit("cset x0, ne");
            self.emitf(format!("b {end_l}"));
            self.emitf(format!("{skip_l}:"));
            self.emitf(format!(
                "mov x0, #{}",
                if op == BinaryOp::LogAnd { 0 } else { 1 }
            ));
            self.emitf(format!("{end_l}:"));
            return;
        }

        self.gen_expr(left);
        self.emit("sub sp, sp, #16");
        self.emit("str x0, [sp]");
        self.gen_expr(right);
        self.emit("mov x1, x0");
        self.emit("ldr x0, [sp]");
        self.emit("add sp, sp, #16");

        let ltt = infer_type(self.program, &self.locals, &self.scope_stack, left);
        let rtt = infer_type(self.program, &self.locals, &self.scope_stack, right);
        let floating = matches!(ltt, TypeKind::Float | TypeKind::Double)
            || matches!(rtt, TypeKind::Float | TypeKind::Double);
        let use_double = ltt == TypeKind::Double || rtt == TypeKind::Double;
        if floating {
            let (freg0, freg1) = if use_double {
                ("d0", "d1")
            } else {
                ("s0", "s1")
            };
            self.emit_fp_operand(freg0, "x0", ltt, use_double);
            self.emit_fp_operand(freg1, "x1", rtt, use_double);
            match op {
                BinaryOp::Add => self.emit(if use_double {
                    "fadd d0, d0, d1"
                } else {
                    "fadd s0, s0, s1"
                }),
                BinaryOp::Sub => self.emit(if use_double {
                    "fsub d0, d0, d1"
                } else {
                    "fsub s0, s0, s1"
                }),
                BinaryOp::Mul => self.emit(if use_double {
                    "fmul d0, d0, d1"
                } else {
                    "fmul s0, s0, s1"
                }),
                BinaryOp::Div => self.emit(if use_double {
                    "fdiv d0, d0, d1"
                } else {
                    "fdiv s0, s0, s1"
                }),
                BinaryOp::Eq => {
                    self.emit(if use_double {
                        "fcmp d0, d1"
                    } else {
                        "fcmp s0, s1"
                    });
                    self.emit("cset x0, eq");
                }
                BinaryOp::Ne => {
                    self.emit(if use_double {
                        "fcmp d0, d1"
                    } else {
                        "fcmp s0, s1"
                    });
                    self.emit("cset x0, ne");
                }
                BinaryOp::Lt => {
                    self.emit(if use_double {
                        "fcmp d0, d1"
                    } else {
                        "fcmp s0, s1"
                    });
                    self.emit("cset x0, mi");
                }
                BinaryOp::Gt => {
                    self.emit(if use_double {
                        "fcmp d0, d1"
                    } else {
                        "fcmp s0, s1"
                    });
                    self.emit("cset x0, gt");
                }
                BinaryOp::Le => {
                    self.emit(if use_double {
                        "fcmp d0, d1"
                    } else {
                        "fcmp s0, s1"
                    });
                    self.emit("cset x0, ls");
                }
                BinaryOp::Ge => {
                    self.emit(if use_double {
                        "fcmp d0, d1"
                    } else {
                        "fcmp s0, s1"
                    });
                    self.emit("cset x0, ge");
                }
                _ => {}
            }
            if matches!(
                op,
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div
            ) {
                if use_double {
                    self.emit("fmov x0, d0");
                } else {
                    self.emit("fmov w0, s0");
                }
            }
            return;
        }

        if matches!(op, BinaryOp::ShiftLeft | BinaryOp::ShiftRight) {
            let shift_ty = promote_int(ltt);
            self.emit_integer_cast(shift_ty);
            self.emit("mov x9, x0");
            self.emit("mov x0, x1");
            if op == BinaryOp::ShiftLeft {
                self.emit("lsl x0, x9, x0");
            } else if is_unsigned_int_kind(shift_ty) {
                self.emit("lsr x0, x9, x0");
            } else {
                self.emit("asr x0, x9, x0");
            }
            self.emit_integer_cast(shift_ty);
            return;
        }
        let common = common_integer_type(ltt, rtt);
        self.emit_integer_cast(common);
        self.emit("mov x9, x0");
        self.emit("mov x0, x1");
        self.emit_integer_cast(common);
        self.emit("mov x1, x0");
        self.emit("mov x0, x9");
        let unsigned = is_unsigned_int_kind(common);
        match op {
            BinaryOp::Add => self.emit("add x0, x0, x1"),
            BinaryOp::Sub => self.emit("sub x0, x0, x1"),
            BinaryOp::Mul => self.emit("mul x0, x0, x1"),
            BinaryOp::Div => self.emit(if unsigned {
                "udiv x0, x0, x1"
            } else {
                "sdiv x0, x0, x1"
            }),
            BinaryOp::Mod => {
                if unsigned {
                    self.emit("udiv x9, x0, x1");
                } else {
                    self.emit("sdiv x9, x0, x1");
                }
                self.emit("msub x0, x9, x1, x0");
            }
            BinaryOp::Eq => {
                self.emit("cmp x0, x1");
                self.emit("cset x0, eq");
            }
            BinaryOp::Ne => {
                self.emit("cmp x0, x1");
                self.emit("cset x0, ne");
            }
            BinaryOp::Lt => {
                self.emit("cmp x0, x1");
                self.emit(if unsigned {
                    "cset x0, lo"
                } else {
                    "cset x0, lt"
                });
            }
            BinaryOp::Gt => {
                self.emit("cmp x0, x1");
                self.emit(if unsigned {
                    "cset x0, hi"
                } else {
                    "cset x0, gt"
                });
            }
            BinaryOp::Le => {
                self.emit("cmp x0, x1");
                self.emit(if unsigned {
                    "cset x0, ls"
                } else {
                    "cset x0, le"
                });
            }
            BinaryOp::Ge => {
                self.emit("cmp x0, x1");
                self.emit(if unsigned {
                    "cset x0, hs"
                } else {
                    "cset x0, ge"
                });
            }
            BinaryOp::LogAnd => {
                self.emit("cmp x0, #0");
                self.emit("cset x0, ne");
                self.emit("cmp x1, #0");
                self.emit("cset x1, ne");
                self.emit("and x0, x0, x1");
            }
            BinaryOp::LogOr => {
                self.emit("cmp x0, #0");
                self.emit("cset x0, ne");
                self.emit("cmp x1, #0");
                self.emit("cset x1, ne");
                self.emit("orr x0, x0, x1");
            }
            BinaryOp::BitAnd => self.emit("and x0, x0, x1"),
            BinaryOp::BitOr => self.emit("orr x0, x0, x1"),
            BinaryOp::BitXor => self.emit("eor x0, x0, x1"),
            _ => {}
        }
        if matches!(
            op,
            BinaryOp::Add
                | BinaryOp::Sub
                | BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Mod
                | BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
        ) {
            self.emit_integer_cast(common);
        }
    }

    fn emit_compound(&mut self, op: BinaryOp, right: &Expr, ty: TypeKind) {
        if is_float_type(ty) {
            let rt = infer_type(self.program, &self.locals, &self.scope_stack, right);
            let use_double = ty == TypeKind::Double;
            let (freg0, freg1) = if use_double {
                ("d0", "d1")
            } else {
                ("s0", "s1")
            };
            self.emit_fp_operand(freg0, "x0", ty, use_double);
            self.emit_fp_operand(freg1, "x1", rt, use_double);
            let opcode = match op {
                BinaryOp::AddAssign => Some(if use_double {
                    "fadd d0, d0, d1"
                } else {
                    "fadd s0, s0, s1"
                }),
                BinaryOp::SubAssign => Some(if use_double {
                    "fsub d0, d0, d1"
                } else {
                    "fsub s0, s0, s1"
                }),
                BinaryOp::MulAssign => Some(if use_double {
                    "fmul d0, d0, d1"
                } else {
                    "fmul s0, s0, s1"
                }),
                BinaryOp::DivAssign => Some(if use_double {
                    "fdiv d0, d0, d1"
                } else {
                    "fdiv s0, s0, s1"
                }),
                _ => None,
            };
            if let Some(insn) = opcode {
                self.emit(insn);
            }
            if use_double {
                self.emit("fmov x0, d0");
            } else {
                self.emit("fmov w0, s0");
            }
            return;
        }
        let unsigned = is_unsigned_int_kind(ty);
        match op {
            BinaryOp::AddAssign => self.emit("add x0, x0, x1"),
            BinaryOp::SubAssign => self.emit("sub x0, x0, x1"),
            BinaryOp::MulAssign => self.emit("mul x0, x0, x1"),
            BinaryOp::DivAssign => self.emit(if unsigned {
                "udiv x0, x0, x1"
            } else {
                "sdiv x0, x0, x1"
            }),
            BinaryOp::ModAssign => {
                if unsigned {
                    self.emit("udiv x9, x0, x1");
                } else {
                    self.emit("sdiv x9, x0, x1");
                }
                self.emit("msub x0, x9, x1, x0");
            }
            BinaryOp::ShlAssign | BinaryOp::ShrAssign => {
                let is_left = op == BinaryOp::ShlAssign;
                if let ExprKind::Int { value: sa, .. } = &right.kind
                    && (0..64).contains(sa)
                {
                    if is_left {
                        self.emitf(format!("lsl x0, x0, #{sa}"));
                    } else if unsigned {
                        self.emitf(format!("lsr x0, x0, #{sa}"));
                    } else {
                        self.emitf(format!("asr x0, x0, #{sa}"));
                    }
                } else if is_left {
                    self.emit("lsl x0, x0, x1");
                } else if unsigned {
                    self.emit("lsr x0, x0, x1");
                } else {
                    self.emit("asr x0, x0, x1");
                }
            }
            BinaryOp::AndAssign => self.emit("and x0, x0, x1"),
            BinaryOp::OrAssign => self.emit("orr x0, x0, x1"),
            BinaryOp::XorAssign => self.emit("eor x0, x0, x1"),
            _ => {}
        }
        if !is_float_type(ty) {
            self.emit_integer_cast(ty);
        }
    }

    fn emit_member_store(&mut self, base: i32, off: usize, ty: TypeKind) {
        let address = base + off as i32;
        if matches!(ty, TypeKind::Char | TypeKind::Bool) {
            self.emit_local_store("strb", "w0", address);
        } else if matches!(ty, TypeKind::Short | TypeKind::UnsignedShort) {
            self.emit_local_store("strh", "w0", address);
        } else if matches!(ty, TypeKind::Int | TypeKind::UnsignedInt | TypeKind::Float) {
            self.emit_local_store("str", "w0", address);
        } else {
            self.emit_local_store("str", "x0", address);
        }
    }

    fn function_returns_struct(&self, name: &str) -> bool {
        self.program
            .functions
            .iter()
            .any(|f| f.name == name && f.return_type == TypeKind::Struct)
    }

    fn gen_stmt(&mut self, s: &Stmt, fn_name: &str) {
        if s.loc.line > 0 {
            self.emitf(format!(".loc {}", s.loc.line));
        }
        match &s.kind {
            StmtKind::Block { statements } => {
                self.scope_counter += 1;
                let block_scope = self.scope_counter;
                self.scope_stack.push(block_scope);
                for st in statements {
                    self.gen_stmt(st, fn_name);
                }
                self.scope_stack.pop();
            }
            StmtKind::VarDecl {
                ty,
                struct_id,
                name,
                init,
                ..
            } => {
                let Some(init_expr) = init else {
                    return;
                };
                if let ExprKind::InitList { items } = &init_expr.kind {
                    let base = self.resolved_offset(name);
                    let sid = *struct_id;
                    if sid >= 0
                        && let Some(def) = self.program.structs.get(sid as usize)
                    {
                        for (i, item) in items.iter().enumerate() {
                            let (off, mt) = match def.members.get(i) {
                                Some(m) => (m.offset, m.ty),
                                None => (0, TypeKind::Int),
                            };
                            self.gen_expr(item);
                            self.emit_member_store(base, off, mt);
                        }
                    }
                } else {
                    let o = self.resolved_offset(name);
                    let is_struct = *ty == TypeKind::Struct;
                    let init_ty =
                        infer_type(self.program, &self.locals, &self.scope_stack, init_expr);
                    if is_struct && matches!(init_ty, TypeKind::Struct | TypeKind::StructPtr) {
                        let sid = *struct_id;
                        let mut sz: usize = 8;
                        if sid >= 0
                            && let Some(def) = self.program.structs.get(sid as usize)
                        {
                            sz = def.size;
                        }
                        if sz == 0 {
                            sz = 8;
                        }
                        self.gen_expr(init_expr);
                        self.emit("sub sp, sp, #16");
                        self.emit("str x0, [sp]");
                        self.emit_local_addr("x1", o);
                        self.emit("ldr x0, [sp]");
                        self.emit("add sp, sp, #16");
                        self.load_imm_reg("x2", sz as u64);
                        let loop_l = self.new_label(".Lcopyloopv");
                        let done_l = self.new_label(".Lcopydonev");
                        self.emitf(format!("cbz x2, {done_l}"));
                        self.emitf(format!("{loop_l}:"));
                        self.emit("ldrb w3, [x0]");
                        self.emit("strb w3, [x1]");
                        self.emit("add x0, x0, #1");
                        self.emit("add x1, x1, #1");
                        self.emit("sub x2, x2, #1");
                        self.emitf(format!("cbnz x2, {loop_l}"));
                        self.emitf(format!("{done_l}:"));
                    } else {
                        self.gen_expr(init_expr);
                        self.emit_conversion(init_ty, *ty);
                        self.emit_scalar_store("x0", o, *ty);
                    }
                }
            }
            StmtKind::Expr { expression } => {
                self.gen_expr(expression);
            }
            StmtKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                if self.optimization_level >= 2
                    && let Some(cv) =
                        eval_const(self.program, &self.locals, &self.scope_stack, condition)
                {
                    if cv != 0 {
                        self.gen_stmt(then_branch, fn_name);
                    } else if let Some(branch) = else_branch {
                        self.gen_stmt(branch, fn_name);
                    }
                    return;
                }
                let else_l = self.new_label(".Lelse");
                let end_l = self.new_label(".Lendif");
                self.gen_expr(condition);
                self.emit("cmp x0, #0");
                self.emitf(format!("beq {else_l}"));
                self.gen_stmt(then_branch, fn_name);
                self.emitf(format!("b {end_l}"));
                self.emitf(format!("{else_l}:"));
                if let Some(branch) = else_branch {
                    self.gen_stmt(branch, fn_name);
                }
                self.emitf(format!("{end_l}:"));
            }
            StmtKind::DoWhile { body, condition } => {
                let start_l = self.new_label(".Ldo");
                let cond_l = self.new_label(".Ldocond");
                let end_l = self.new_label(".Lenddo");
                let saved_break = self.break_stack.len();
                let saved_continue = self.continue_stack.len();
                self.break_stack.push(end_l.clone());
                self.continue_stack.push(cond_l.clone());
                self.emitf(format!("{start_l}:"));
                self.gen_stmt(body, fn_name);
                self.emitf(format!("{cond_l}:"));
                self.gen_expr(condition);
                self.emit("cmp x0, #0");
                self.emitf(format!("b.ne {start_l}"));
                self.emitf(format!("{end_l}:"));
                self.break_stack.truncate(saved_break);
                self.continue_stack.truncate(saved_continue);
            }
            StmtKind::Switch {
                condition,
                cases,
                default_body,
            } => {
                let end_l = self.new_label(".Lendswitch");
                let default_l = self.new_label(".Ldefault");
                let mut body_l: Vec<String> = Vec::new();
                for _ in cases {
                    body_l.push(self.new_label(".Lcasebody"));
                }
                let saved_break = self.break_stack.len();
                self.break_stack.push(end_l.clone());
                self.gen_expr(condition);
                self.emit("sub sp, sp, #16");
                self.emit("str x0, [sp]");
                for (ci, case) in cases.iter().enumerate() {
                    self.emit("ldr x0, [sp]");
                    self.load_imm_reg("x1", case.value as u64);
                    self.emit("cmp x0, x1");
                    if let Some(label) = body_l.get(ci) {
                        self.emitf(format!("b.eq {label}"));
                    }
                }
                if default_body.is_some() {
                    self.emitf(format!("b {default_l}"));
                } else {
                    self.emitf(format!("b {end_l}"));
                }
                for (ci, case) in cases.iter().enumerate() {
                    if let Some(label) = body_l.get(ci) {
                        self.emitf(format!("{label}:"));
                    }
                    if let Some(body) = &case.body {
                        self.gen_stmt(body, fn_name);
                    }
                }
                if let Some(body) = default_body {
                    self.emitf(format!("{default_l}:"));
                    self.gen_stmt(body, fn_name);
                }
                self.emitf(format!("{end_l}:"));
                self.emit("add sp, sp, #16");
                self.break_stack.truncate(saved_break);
            }
            StmtKind::While { condition, body } => {
                let start_l = self.new_label(".Lwhile");
                let end_l = self.new_label(".Lendwhile");
                let saved_break = self.break_stack.len();
                let saved_continue = self.continue_stack.len();
                self.break_stack.push(end_l.clone());
                self.continue_stack.push(start_l.clone());
                self.emitf(format!("{start_l}:"));
                self.gen_expr(condition);
                self.emit("cmp x0, #0");
                self.emitf(format!("beq {end_l}"));
                self.gen_stmt(body, fn_name);
                self.emitf(format!("b {start_l}"));
                self.emitf(format!("{end_l}:"));
                self.break_stack.truncate(saved_break);
                self.continue_stack.truncate(saved_continue);
            }
            StmtKind::For {
                init,
                condition,
                update,
                body,
            } => {
                let start_l = self.new_label(".Lfor");
                let end_l = self.new_label(".Lendfor");
                let incr_l = self.new_label(".LforIncr");
                let saved_break = self.break_stack.len();
                let saved_continue = self.continue_stack.len();
                self.break_stack.push(end_l.clone());
                self.continue_stack.push(incr_l.clone());
                self.scope_counter += 1;
                let for_scope = self.scope_counter;
                self.scope_stack.push(for_scope);
                if let Some(init_stmt) = init {
                    self.gen_stmt(init_stmt, fn_name);
                }
                self.emitf(format!("{start_l}:"));
                if let Some(condition_expr) = condition {
                    self.gen_expr(condition_expr);
                    self.emit("cmp x0, #0");
                    self.emitf(format!("beq {end_l}"));
                }
                self.gen_stmt(body, fn_name);
                self.emitf(format!("{incr_l}:"));
                if let Some(update_expr) = update {
                    self.gen_expr(update_expr);
                }
                self.emitf(format!("b {start_l}"));
                self.emitf(format!("{end_l}:"));
                self.scope_stack.pop();
                self.break_stack.truncate(saved_break);
                self.continue_stack.truncate(saved_continue);
            }
            StmtKind::Break => {
                if let Some(label) = self.break_stack.last() {
                    self.emitf(format!("b {label}"));
                }
            }
            StmtKind::Continue => {
                if let Some(label) = self.continue_stack.last() {
                    self.emitf(format!("b {label}"));
                }
            }
            StmtKind::Goto { label } => {
                self.emitf(format!("b {label}"));
            }
            StmtKind::Label { label, stmt: inner } => {
                self.emitf(format!("{label}:"));
                if let Some(inner_stmt) = inner {
                    self.gen_stmt(inner_stmt, fn_name);
                }
            }
            StmtKind::Return { value } => {
                let returns_struct = self.function_returns_struct(fn_name);
                if let Some(value_expr) = value {
                    let mut sz: usize = 8;
                    let mut sid: i32 = -1;
                    if let Some(f) = self.program.functions.iter().find(|f| f.name == fn_name) {
                        sid = f.return_struct_id;
                    }
                    if sid >= 0
                        && let Some(def) = self.program.structs.get(sid as usize)
                    {
                        sz = def.size;
                    }
                    if sz == 0 {
                        sz = 8;
                    }
                    let value_ty =
                        infer_type(self.program, &self.locals, &self.scope_stack, value_expr);
                    if returns_struct && value_ty == TypeKind::Struct {
                        self.gen_addr(value_expr);
                    } else {
                        self.gen_expr(value_expr);
                        if let Some(ret_ty) = self
                            .program
                            .functions
                            .iter()
                            .find(|f| f.name == fn_name)
                            .map(|f| f.return_type)
                        {
                            self.emit_conversion(value_ty, ret_ty);
                        }
                    }
                    if returns_struct {
                        self.emit("sub sp, sp, #16");
                        self.emit("str x0, [sp]");
                        let ret_off = self.resolved_offset("__ret");
                        self.emit_local_load("ldr", "x1", ret_off);
                        self.emit("ldr x0, [sp]");
                        self.emit("add sp, sp, #16");
                        self.load_imm_reg("x2", sz as u64);
                        let loop_l = self.new_label(".Lretcopyloop");
                        let done_l = self.new_label(".Lretcopydone");
                        self.emitf(format!("cbz x2, {done_l}"));
                        self.emitf(format!("{loop_l}:"));
                        self.emit("ldrb w3, [x0]");
                        self.emit("strb w3, [x1]");
                        self.emit("add x0, x0, #1");
                        self.emit("add x1, x1, #1");
                        self.emit("sub x2, x2, #1");
                        self.emitf(format!("cbnz x2, {loop_l}"));
                        self.emitf(format!("{done_l}:"));
                    }
                }
                self.emitf(format!("b {fn_name}_ret"));
            }
        }
    }
}

/* ------------------------------------------------------------------ */
/* Prologue helpers writing directly to the output string             */
/* ------------------------------------------------------------------ */

fn out_load_imm_reg(out: &mut String, reg: &str, bits: u64) {
    out.push_str(&format!("    mov {reg}, #{}\n", bits & 0xFFFF));
    out.push_str(&format!(
        "    movk {reg}, #{}, lsl #16\n",
        (bits >> 16) & 0xFFFF
    ));
    out.push_str(&format!(
        "    movk {reg}, #{}, lsl #32\n",
        (bits >> 32) & 0xFFFF
    ));
    out.push_str(&format!(
        "    movk {reg}, #{}, lsl #48\n",
        (bits >> 48) & 0xFFFF
    ));
}

fn out_local_addr(out: &mut String, reg: &str, off: i32) {
    if off < 0 {
        let magnitude = (-(off as i64)) as u64;
        if magnitude <= 4095 {
            out.push_str(&format!("    sub {reg}, x29, #{magnitude}\n"));
            return;
        }
        out_load_imm_reg(out, "x16", magnitude);
        out.push_str(&format!("    sub {reg}, x29, x16\n"));
        return;
    }
    if (off as u64) <= 4095 {
        out.push_str(&format!("    add {reg}, x29, #{off}\n"));
        return;
    }
    out_load_imm_reg(out, "x16", off as u64);
    out.push_str(&format!("    add {reg}, x29, x16\n"));
}

fn out_local_load_x(out: &mut String, reg: &str, off: i32) {
    if (-256..=255).contains(&off) {
        out.push_str(&format!("    ldr {reg}, [x29, #{off}]\n"));
        return;
    }
    out_local_addr(out, "x16", off);
    out.push_str(&format!("    ldr {reg}, [x16]\n"));
}

fn out_local_store_x(out: &mut String, reg: &str, off: i32) {
    if (-256..=255).contains(&off) {
        out.push_str(&format!("    str {reg}, [x29, #{off}]\n"));
        return;
    }
    out_local_addr(out, "x16", off);
    out.push_str(&format!("    str {reg}, [x16]\n"));
}

fn out_struct_param_copy(
    out: &mut String,
    fn_name: &str,
    index: usize,
    dst_off: i32,
    size: i32,
    src: &str,
) {
    if size <= 0 {
        return;
    }
    out_local_addr(out, "x10", dst_off);
    out.push_str(&format!("    mov x11, {src}\n"));
    out_load_imm_reg(out, "x12", size as u64);
    out.push_str(&format!(".Lpcopy_{fn_name}_{index}:\n"));
    out.push_str(&format!("    cbz x12, .Lpcopy_done_{fn_name}_{index}\n"));
    out.push_str("    ldrb w13, [x11]\n");
    out.push_str("    strb w13, [x10]\n");
    out.push_str("    add x11, x11, #1\n");
    out.push_str("    add x10, x10, #1\n");
    out.push_str("    sub x12, x12, #1\n");
    out.push_str(&format!("    b .Lpcopy_{fn_name}_{index}\n"));
    out.push_str(&format!(".Lpcopy_done_{fn_name}_{index}:\n"));
}

fn global_init_bits(g: &GlobalDecl) -> u64 {
    let Some(init) = &g.init else {
        return 0;
    };
    match g.ty {
        TypeKind::Float => {
            let v = eval_float_const(init)
                .or_else(|| eval_int_const(init).map(|i| i as f64))
                .unwrap_or(0.0);
            (v as f32).to_bits() as u64
        }
        TypeKind::Double => {
            let v = eval_float_const(init)
                .or_else(|| eval_int_const(init).map(|i| i as f64))
                .unwrap_or(0.0);
            v.to_bits()
        }
        TypeKind::Bool => u64::from(eval_int_const(init).unwrap_or(0) != 0),
        TypeKind::Char => i64::from(eval_int_const(init).unwrap_or(0) as i8) as u64,
        TypeKind::Short => i64::from(eval_int_const(init).unwrap_or(0) as i16) as u64,
        TypeKind::UnsignedShort => u64::from(eval_int_const(init).unwrap_or(0) as u16),
        TypeKind::Int => i64::from(eval_int_const(init).unwrap_or(0) as i32) as u64,
        TypeKind::UnsignedInt => u64::from(eval_int_const(init).unwrap_or(0) as u32),
        _ => eval_int_const(init).unwrap_or(0) as u64,
    }
}

fn emit_global_table(out: &mut String, module_id: i32, globals: &[GlobalDecl]) {
    if globals.is_empty() {
        return;
    }
    out.push_str("    .data\n");
    for g in globals {
        out.push_str(&format!("L{module_id}glob_{}:\n", g.name));
        out.push_str(&format!("    .quad {}\n", global_init_bits(g)));
    }
}

fn emit_string_table(out: &mut String, module_id: i32, strtab: &[StrEntry]) {
    if strtab.is_empty() {
        return;
    }
    out.push_str("    .data\n");
    for entry in strtab {
        out.push_str(&format!("L{module_id}str{}:\n", entry.index));
        out.push_str("    .asciz \"");
        for ch in entry.value.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => out.push_str("\\r"),
                other => out.push(other),
            }
        }
        out.push_str("\"\n");
    }
}

/// Generate AArch64 assembly for `program`.
pub fn generate(
    program: &Program,
    arch: TargetArch,
    options: &CodegenOptions<'_>,
) -> Result<String, CodegenError> {
    if arch != TargetArch::AArch64 {
        return Err(CodegenError::UnsupportedArch);
    }

    let mut ctx = Ctx {
        body: String::new(),
        optimization_level: options.optimization_level,
        locals: Vec::new(),
        strtab: Vec::new(),
        label_counter: 0,
        frame_size: 0,
        module_id: options.module_id,
        break_stack: Vec::new(),
        continue_stack: Vec::new(),
        scope_stack: Vec::new(),
        scope_counter: 0,
        program,
    };

    let mut out = String::new();
    out.push_str("    .text\n");
    out.push_str(&format!(
        "    .file \"{}\"\n",
        if options.source_name.is_empty() {
            "<input>"
        } else {
            options.source_name
        }
    ));

    for fn_decl in &program.functions {
        let Some(body) = &fn_decl.body else {
            continue;
        };
        ctx.locals.clear();
        ctx.label_counter = 0;
        ctx.body.clear();
        ctx.break_stack.clear();
        ctx.continue_stack.clear();

        for param in &fn_decl.params {
            let mut psz: i32 = 8;
            if param.ty == TypeKind::Struct {
                let sid = param.struct_id;
                let mut ssz: usize = 8;
                if sid >= 0
                    && let Some(def) = program.structs.get(sid as usize)
                {
                    ssz = def.size;
                }
                if ssz == 0 {
                    ssz = 8;
                }
                psz = ssz as i32;
            }
            ctx.add_local(&param.name, psz, false, param.ty, param.struct_id, 0);
        }
        let returns_struct = program
            .functions
            .iter()
            .any(|f| f.name == fn_decl.name && f.return_type == TypeKind::Struct);
        if returns_struct {
            ctx.add_local(
                "__ret",
                8,
                false,
                TypeKind::StructPtr,
                fn_decl.return_struct_id,
                0,
            );
        }
        ctx.scope_stack.clear();
        ctx.scope_stack.push(0);
        ctx.scope_counter = 0;
        let mut next_scope = 0;
        ctx.collect_vars_stmt(body, 0, &mut next_scope)?;

        let mut cursor: i32 = 0;
        for local in &mut ctx.locals {
            cursor = cursor
                .checked_add(local.size)
                .ok_or(CodegenError::FrameTooLarge)?;
            let rem = cursor % 8;
            if rem != 0 {
                cursor = cursor
                    .checked_add(8 - rem)
                    .ok_or(CodegenError::FrameTooLarge)?;
            }
            local.offset = -cursor;
        }
        let rem = cursor % 16;
        let frame_size = if rem != 0 {
            cursor
                .checked_add(16 - rem)
                .ok_or(CodegenError::FrameTooLarge)?
        } else {
            cursor
        };
        ctx.frame_size = frame_size;

        ctx.gen_stmt(body, &fn_decl.name);

        out.push_str(&format!("    .globl {}\n", fn_decl.name));
        out.push_str(&format!("{}:\n", fn_decl.name));
        out.push_str("    stp x29, x30, [sp, #-16]!\n");
        out.push_str("    mov x29, sp\n");
        let mut remaining = frame_size;
        while remaining > 0 {
            let chunk = if remaining > 4095 { 4095 } else { remaining };
            out.push_str(&format!("    sub sp, sp, #{chunk}\n"));
            remaining -= chunk;
        }
        for (i, param) in fn_decl.params.iter().enumerate().take(8) {
            let off = ctx.resolved_offset(&param.name);
            if param.ty == TypeKind::Struct {
                let sz = ctx
                    .resolve_local(&param.name)
                    .and_then(|li| ctx.locals.get(li))
                    .map(|l| l.size)
                    .unwrap_or(8);
                let reg = format!("x{i}");
                out_struct_param_copy(&mut out, &fn_decl.name, i, off, sz, &reg);
            } else {
                let reg = format!("x{i}");
                out_local_store_x(&mut out, &reg, off);
            }
        }
        for (i, param) in fn_decl.params.iter().enumerate().skip(8) {
            let off = ctx.resolved_offset(&param.name);
            out_local_load_x(&mut out, "x9", 16 + ((i - 8) * 8) as i32);
            if param.ty == TypeKind::Struct {
                let sz = ctx
                    .resolve_local(&param.name)
                    .and_then(|li| ctx.locals.get(li))
                    .map(|l| l.size)
                    .unwrap_or(8);
                out_struct_param_copy(&mut out, &fn_decl.name, i, off, sz, "x9");
            } else {
                out_local_store_x(&mut out, "x9", off);
            }
        }
        if returns_struct {
            let off = ctx.resolved_offset("__ret");
            out_local_store_x(&mut out, "x8", off);
        }
        if fn_decl.loc.line > 0 {
            out.push_str(&format!("    .loc {}\n", fn_decl.loc.line));
        }
        out.push_str(&ctx.body);
        out.push_str(&format!("{}_ret:\n", fn_decl.name));
        out.push_str("    mov sp, x29\n");
        out.push_str("    ldp x29, x30, [sp], #16\n");
        out.push_str("    ret\n");
    }

    if options.emit_runtime_helpers {
        crate::runtime::emit_runtime_helpers(&mut out, arch);
    }

    emit_global_table(&mut out, options.module_id, &program.globals);
    emit_string_table(&mut out, options.module_id, &ctx.strtab);
    Ok(out)
}
