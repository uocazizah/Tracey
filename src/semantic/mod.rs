//! Semantic analyzer mirroring `general/semantic/`.

use crate::ast::{
    BinaryOp, Expr, ExprKind, FuncSig, FunctionDecl, Program, Stmt, StmtKind, StructMember,
    TypeKind, UnaryOp,
};
use crate::diagnostics::{DiagnosticEngine, Severity, Span};

#[derive(Debug, Clone)]
struct Symbol {
    ty: TypeKind,
    is_function: bool,
    arity: i32,
    struct_id: i32,
    fn_sig: Option<Box<FuncSig>>,
}

#[derive(Debug, Clone)]
struct Binding {
    name: String,
    symbol: Symbol,
}

pub fn is_numeric(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::Int
            | TypeKind::UnsignedInt
            | TypeKind::Bool
            | TypeKind::Char
            | TypeKind::Short
            | TypeKind::UnsignedShort
            | TypeKind::Long
            | TypeKind::UnsignedLong
            | TypeKind::LongLong
            | TypeKind::UnsignedLongLong
            | TypeKind::SizeT
            | TypeKind::Float
            | TypeKind::Double
    )
}

pub fn is_integer(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::Int
            | TypeKind::UnsignedInt
            | TypeKind::Char
            | TypeKind::Short
            | TypeKind::UnsignedShort
            | TypeKind::Long
            | TypeKind::UnsignedLong
            | TypeKind::LongLong
            | TypeKind::UnsignedLongLong
            | TypeKind::SizeT
    )
}

pub fn is_pointer(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::CharPtr
            | TypeKind::IntPtr
            | TypeKind::ShortPtr
            | TypeKind::UnsignedShortPtr
            | TypeKind::LongPtr
            | TypeKind::UnsignedLongPtr
            | TypeKind::LongLongPtr
            | TypeKind::UnsignedLongLongPtr
            | TypeKind::SizeTPtr
            | TypeKind::FloatPtr
            | TypeKind::DoublePtr
            | TypeKind::PtrPtr
    )
}

pub fn decay_array_type(t: TypeKind) -> TypeKind {
    match t {
        TypeKind::Int | TypeKind::UnsignedInt => TypeKind::IntPtr,
        TypeKind::Char => TypeKind::CharPtr,
        TypeKind::Short | TypeKind::UnsignedShort => TypeKind::ShortPtr,
        TypeKind::Long | TypeKind::UnsignedLong => TypeKind::LongPtr,
        TypeKind::LongLong | TypeKind::UnsignedLongLong => TypeKind::LongLongPtr,
        TypeKind::SizeT => TypeKind::SizeTPtr,
        TypeKind::Float => TypeKind::FloatPtr,
        TypeKind::Double => TypeKind::DoublePtr,
        other => other,
    }
}

pub fn pointer_element_type(t: TypeKind) -> TypeKind {
    match t {
        TypeKind::CharPtr => TypeKind::Char,
        TypeKind::IntPtr => TypeKind::Int,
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

/// Source spelling for a scalar type, used in fix-it suggestions.
fn type_display(t: TypeKind) -> &'static str {
    match t {
        TypeKind::Int => "int",
        TypeKind::UnsignedInt => "unsigned int",
        TypeKind::Bool => "bool",
        TypeKind::Char => "char",
        TypeKind::Short => "short",
        TypeKind::UnsignedShort => "unsigned short",
        TypeKind::Long => "long",
        TypeKind::UnsignedLong => "unsigned long",
        TypeKind::LongLong => "long long",
        TypeKind::UnsignedLongLong => "unsigned long long",
        TypeKind::SizeT => "size_t",
        TypeKind::Float => "float",
        TypeKind::Double => "double",
        _ => "int",
    }
}

pub fn is_float_type(t: TypeKind) -> bool {
    matches!(t, TypeKind::Float | TypeKind::Double)
}

/// Converts `src` to `dst` without losing the numeric value.
///
/// Integer-to-float and float-to-double conversions are widening; double-to-
/// float and float-to-integer conversions lose information and go through
/// `is_narrowing_conversion` instead.
fn is_widening_float_conversion(dst: TypeKind, src: TypeKind) -> bool {
    (is_integer(src) && is_float_type(dst)) || (src == TypeKind::Float && dst == TypeKind::Double)
}

pub fn types_assignable(dst: TypeKind, src: TypeKind) -> bool {
    if dst == src {
        return true;
    }
    if is_integer(dst) && is_integer(src) {
        return !is_narrowing_conversion(dst, src);
    }
    if is_widening_float_conversion(dst, src) {
        return true;
    }
    dst == TypeKind::FuncPtr && src == TypeKind::FuncPtr
}

pub fn is_narrowing_conversion(dst: TypeKind, src: TypeKind) -> bool {
    if dst == src {
        return false;
    }
    if dst == TypeKind::Float && src == TypeKind::Double {
        return true;
    }
    if !matches!(dst, TypeKind::Int | TypeKind::Float) && is_float_type(src) {
        return true;
    }
    if dst != TypeKind::Int {
        return false;
    }
    matches!(
        src,
        TypeKind::Float
            | TypeKind::Double
            | TypeKind::Long
            | TypeKind::UnsignedLong
            | TypeKind::LongLong
            | TypeKind::UnsignedLongLong
    )
}

fn expr_struct_id(program: &Program, analyzer: &Analyzer<'_>, expr: &Expr) -> i32 {
    match &expr.kind {
        ExprKind::Ident { name } => match analyzer.lookup(name) {
            Some(sym) if matches!(sym.ty, TypeKind::Struct | TypeKind::StructPtr) => sym.struct_id,
            _ => -1,
        },
        ExprKind::Index { base, .. } => {
            let base_sid = expr_struct_id(program, analyzer, base);
            if base_sid < 0
                && let ExprKind::Ident { name } = &base.kind
                && let Some(sym) = analyzer.lookup(name)
                && sym.ty == TypeKind::Struct
            {
                return sym.struct_id;
            }
            base_sid
        }
        ExprKind::Deref { operand } => {
            if let ExprKind::Ident { name } = &operand.kind
                && let Some(sym) = analyzer.lookup(name)
                && matches!(sym.ty, TypeKind::StructPtr | TypeKind::Struct)
            {
                return sym.struct_id;
            }
            expr_struct_id(program, analyzer, operand)
        }
        ExprKind::Addr { operand } => expr_struct_id(program, analyzer, operand),
        ExprKind::Call { callee, .. } => {
            for f in &program.functions {
                if f.name == *callee && f.return_type == TypeKind::Struct {
                    return f.return_struct_id;
                }
            }
            -1
        }
        ExprKind::Member { base, field } => {
            let base_sid = expr_struct_id(program, analyzer, base);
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

fn find_member<'a>(program: &'a Program, base_sid: i32, field: &str) -> Option<&'a StructMember> {
    if base_sid < 0 {
        return None;
    }
    let def = program.structs.get(base_sid as usize)?;
    def.members.iter().find(|m| m.name == field)
}

fn is_assignable_expr(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Ident { .. }
            | ExprKind::Index { .. }
            | ExprKind::Deref { .. }
            | ExprKind::Member { .. }
    )
}

struct Analyzer<'d> {
    diag: &'d mut DiagnosticEngine,
    had_error: bool,
    scopes: Vec<Vec<Binding>>,
    loop_depth: i32,
    switch_depth: i32,
    goto_labels: Vec<(String, usize)>,
    declared_labels: Vec<(String, usize)>,
}

impl<'d> Analyzer<'d> {
    fn new(diag: &'d mut DiagnosticEngine) -> Self {
        Analyzer {
            diag,
            had_error: false,
            scopes: Vec::new(),
            loop_depth: 0,
            switch_depth: 0,
            goto_labels: Vec::new(),
            declared_labels: Vec::new(),
        }
    }

    fn error(&mut self, msg: &str, loc: Span) {
        self.diag.emit(Severity::Error, None, loc, msg);
        self.had_error = true;
    }

    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: &str, sym: Symbol, loc: Span) -> bool {
        if self.scopes.is_empty() {
            self.push_scope();
        }
        let scope_index = self.scopes.len() - 1;
        let existing = match self.scopes.get(scope_index) {
            Some(scope) => scope
                .iter()
                .find(|b| b.name == name)
                .map(|b| b.symbol.clone()),
            None => None,
        };
        if let Some(old) = existing {
            if old.is_function && sym.is_function && old.ty == sym.ty && old.arity == sym.arity {
                return true;
            }
            let msg = format!("Redeclaration of '{name}'");
            self.error(&msg, loc);
            return false;
        }
        if let Some(scope) = self.scopes.get_mut(scope_index) {
            scope.push(Binding {
                name: name.to_string(),
                symbol: sym,
            });
        }
        true
    }

    fn lookup(&self, name: &str) -> Option<Symbol> {
        for scope in self.scopes.iter().rev() {
            if let Some(binding) = scope.iter().find(|b| b.name == name) {
                return Some(binding.symbol.clone());
            }
        }
        None
    }

    fn check_expr(&mut self, program: &Program, expr: &Expr) -> TypeKind {
        match &expr.kind {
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
            ExprKind::Ident { name } => match self.lookup(name) {
                None => {
                    let msg = format!("Undefined identifier '{name}'");
                    self.error(&msg, expr.loc);
                    TypeKind::Int
                }
                Some(sym) => {
                    if sym.is_function {
                        TypeKind::FuncPtr
                    } else {
                        sym.ty
                    }
                }
            },
            ExprKind::Index { base, index } => {
                let bt = self.check_expr(program, base);
                let it = self.check_expr(program, index);
                if it != TypeKind::Int {
                    self.error("Array index must be int", expr.loc);
                }
                match bt {
                    TypeKind::IntPtr => TypeKind::Int,
                    TypeKind::CharPtr => TypeKind::Char,
                    TypeKind::ShortPtr => TypeKind::Short,
                    TypeKind::UnsignedShortPtr => TypeKind::Short,
                    TypeKind::LongPtr => TypeKind::Long,
                    TypeKind::UnsignedLongPtr => TypeKind::Long,
                    TypeKind::LongLongPtr => TypeKind::LongLong,
                    TypeKind::UnsignedLongLongPtr => TypeKind::LongLong,
                    TypeKind::SizeTPtr => TypeKind::SizeT,
                    TypeKind::FloatPtr => TypeKind::Float,
                    TypeKind::Struct => TypeKind::Struct,
                    TypeKind::DoublePtr => TypeKind::Double,
                    _ => {
                        self.error("Subscript requires array or pointer", expr.loc);
                        TypeKind::Int
                    }
                }
            }
            ExprKind::InitList { .. } => TypeKind::Void,
            ExprKind::Cast { ty, operand, .. } => {
                let ot = self.check_expr(program, operand);
                if !is_numeric(*ty) || !is_numeric(ot) {
                    self.error("Cast requires numeric types", expr.loc);
                    return TypeKind::Int;
                }
                *ty
            }
            ExprKind::Member { base, field } => {
                let _ = self.check_expr(program, base);
                let base_sid = expr_struct_id(program, self, base);
                if base_sid < 0 {
                    self.error("Member access requires a struct value", expr.loc);
                    return TypeKind::Int;
                }
                let Some(member) = find_member(program, base_sid, field) else {
                    let tag = program
                        .structs
                        .get(base_sid as usize)
                        .map(|s| s.name.as_str())
                        .unwrap_or("");
                    let msg = format!("Struct '{tag}' has no member named '{field}'");
                    self.error(&msg, expr.loc);
                    return TypeKind::Int;
                };
                if member.is_array {
                    decay_array_type(member.ty)
                } else {
                    member.ty
                }
            }
            ExprKind::Addr { operand } => {
                let t = self.check_expr(program, operand);
                match t {
                    TypeKind::Int => TypeKind::IntPtr,
                    TypeKind::Char => TypeKind::CharPtr,
                    TypeKind::Float => TypeKind::FloatPtr,
                    TypeKind::Double => TypeKind::DoublePtr,
                    TypeKind::Struct => TypeKind::StructPtr,
                    _ if is_pointer(t) => TypeKind::PtrPtr,
                    _ => {
                        self.error("Cannot take address", expr.loc);
                        TypeKind::IntPtr
                    }
                }
            }
            ExprKind::Deref { operand } => {
                let t = self.check_expr(program, operand);
                match t {
                    TypeKind::IntPtr => TypeKind::Int,
                    TypeKind::CharPtr => TypeKind::Char,
                    TypeKind::ShortPtr => TypeKind::Short,
                    TypeKind::LongPtr => TypeKind::Long,
                    TypeKind::SizeTPtr => TypeKind::SizeT,
                    TypeKind::FloatPtr => TypeKind::Float,
                    TypeKind::DoublePtr => TypeKind::Double,
                    TypeKind::StructPtr => TypeKind::Struct,
                    TypeKind::PtrPtr => TypeKind::IntPtr,
                    _ => {
                        self.error("Cannot dereference non-pointer", expr.loc);
                        TypeKind::Int
                    }
                }
            }
            ExprKind::Unary { op, operand } => {
                let t = self.check_expr(program, operand);
                match op {
                    UnaryOp::Neg => {
                        if is_numeric(t) {
                            t
                        } else {
                            self.error("Unary '-' requires numeric", expr.loc);
                            TypeKind::Int
                        }
                    }
                    UnaryOp::LogNot => {
                        if t != TypeKind::Bool {
                            self.error("'!' requires bool", expr.loc);
                        }
                        TypeKind::Bool
                    }
                    UnaryOp::PreInc | UnaryOp::PreDec | UnaryOp::PostInc | UnaryOp::PostDec => {
                        if !is_integer(t) {
                            self.error("Increment/decrement requires integer", expr.loc);
                        }
                        if !is_assignable_expr(operand) {
                            self.error("Increment/decrement requires assignable lvalue", expr.loc);
                        }
                        t
                    }
                    UnaryOp::BitNot => {
                        if is_integer(t) {
                            t
                        } else {
                            self.error("Unary '~' requires integer", expr.loc);
                            TypeKind::Int
                        }
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                self.check_binary(program, *op, left, right, expr.loc)
            }
            ExprKind::Call { callee, args } => self.check_call(program, callee, args, expr.loc),
            ExprKind::Ternary {
                condition,
                then_branch,
                else_branch,
            } => {
                let ct = self.check_expr(program, condition);
                if ct != TypeKind::Bool {
                    self.error("Ternary condition must be bool", expr.loc);
                }
                let tt = self.check_expr(program, then_branch);
                let et = self.check_expr(program, else_branch);
                if tt != et {
                    self.error("Ternary branches must have same type", expr.loc);
                }
                tt
            }
            ExprKind::Sizeof {
                is_type, operand, ..
            } => {
                if !*is_type && let Some(inner) = operand {
                    let _ = self.check_expr(program, inner);
                }
                TypeKind::Int
            }
        }
    }

    fn check_assignability(&mut self, dst: TypeKind, src: TypeKind, loc: Span, warning_loc: Span) {
        if !types_assignable(dst, src) {
            if is_narrowing_conversion(dst, src) {
                self.error(
                    "Narrowing conversion requires an explicit cast",
                    warning_loc,
                );
                self.diag.tip("insert an explicit cast such as (int)value");
            } else {
                self.error("Type mismatch in assignment", loc);
            }
        }
    }

    fn check_conversion(&mut self, dst: TypeKind, src: TypeKind, loc: Span, mismatch: &str) {
        if types_assignable(dst, src) {
            return;
        }
        if is_narrowing_conversion(dst, src) {
            self.error("Narrowing conversion requires an explicit cast", loc);
            self.diag.tip("insert an explicit cast such as (int)value");
        } else {
            self.error(mismatch, loc);
        }
    }

    fn check_binary(
        &mut self,
        program: &Program,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        loc: Span,
    ) -> TypeKind {
        if op == BinaryOp::Assign {
            if let ExprKind::Ident { name } = &left.kind {
                let sym = self.lookup(name);
                let valid = match &sym {
                    Some(s) => !s.is_function,
                    None => false,
                };
                if !valid {
                    let msg = format!("Undefined variable '{name}'");
                    self.error(&msg, loc);
                    let _ = self.check_expr(program, right);
                    return TypeKind::Int;
                }
                let Some(sym) = sym else {
                    return TypeKind::Int;
                };
                if sym.ty == TypeKind::FuncPtr
                    && let ExprKind::Ident { name: rhs_name } = &right.kind
                    && let Some(rhs_sym) = self.lookup(rhs_name)
                    && rhs_sym.is_function
                    && let Some(fdecl) = program.functions.iter().find(|f| f.name == *rhs_name)
                    && let Some(sig) = &sym.fn_sig
                    && fdecl.return_type == sig.return_type
                    && fdecl.params.len() == sig.param_types.len()
                    && fdecl
                        .params
                        .iter()
                        .zip(sig.param_types.iter())
                        .all(|(p, t)| p.ty == *t)
                {
                    return sym.ty;
                }
                let rt = self.check_expr(program, right);
                if !types_assignable(sym.ty, rt) {
                    if is_narrowing_conversion(sym.ty, rt) {
                        self.error("Narrowing conversion requires an explicit cast", loc);
                        self.diag.tip("insert an explicit cast such as (int)value");
                    } else {
                        self.error("Type mismatch in assignment", loc);
                    }
                }
                return sym.ty;
            }
            if let ExprKind::Index { base, index } = &left.kind {
                let bt = self.check_expr(program, base);
                let it = self.check_expr(program, index);
                let mut elem = TypeKind::Int;
                if it != TypeKind::Int {
                    self.error("Array index must be int", left.loc);
                }
                if !is_pointer(bt) {
                    self.error("Subscript requires array or pointer", left.loc);
                } else {
                    elem = pointer_element_type(bt);
                }
                let rt = self.check_expr(program, right);
                if !types_assignable(elem, rt) {
                    if is_narrowing_conversion(elem, rt) {
                        self.error("Narrowing conversion requires an explicit cast", loc);
                        self.diag.tip("insert an explicit cast such as (int)value");
                    } else {
                        self.error("Type mismatch in assignment", loc);
                    }
                }
                return elem;
            }
            if let ExprKind::Deref { operand } = &left.kind {
                let pt = self.check_expr(program, operand);
                let mut elem = TypeKind::Int;
                if pt == TypeKind::CharPtr {
                    elem = TypeKind::Char;
                } else if pt == TypeKind::FloatPtr {
                    elem = TypeKind::Float;
                } else if pt == TypeKind::DoublePtr {
                    elem = TypeKind::Double;
                } else if pt != TypeKind::IntPtr {
                    self.error("Cannot dereference non-pointer", left.loc);
                }
                let rt = self.check_expr(program, right);
                if rt != elem {
                    if is_narrowing_conversion(elem, rt) {
                        self.error("Narrowing conversion requires an explicit cast", left.loc);
                        self.diag.tip("insert an explicit cast such as (int)value");
                    } else {
                        self.error("Type mismatch in assignment", left.loc);
                    }
                }
                return elem;
            }
            if let ExprKind::Member { base, field } = &left.kind {
                let msid = expr_struct_id(program, self, base);
                if let Some(am) = find_member(program, msid, field)
                    && am.is_array
                {
                    self.error("Cannot assign to an array member", left.loc);
                    let _ = self.check_expr(program, right);
                    return TypeKind::Int;
                }
                let lhs_t = self.check_expr(program, left);
                let rt = self.check_expr(program, right);
                if !types_assignable(lhs_t, rt) {
                    if is_narrowing_conversion(lhs_t, rt) {
                        self.error("Narrowing conversion requires an explicit cast", loc);
                        self.diag.tip("insert an explicit cast such as (int)value");
                    } else {
                        self.error("Type mismatch in assignment", loc);
                    }
                }
                return lhs_t;
            }
            self.error("Invalid assignment target", loc);
            let _ = self.check_expr(program, right);
            return TypeKind::Int;
        }

        let lt = self.check_expr(program, left);
        let rt = self.check_expr(program, right);
        match op {
            BinaryOp::Assign
            | BinaryOp::AddAssign
            | BinaryOp::SubAssign
            | BinaryOp::MulAssign
            | BinaryOp::DivAssign
            | BinaryOp::ModAssign
            | BinaryOp::ShlAssign
            | BinaryOp::ShrAssign
            | BinaryOp::AndAssign
            | BinaryOp::OrAssign
            | BinaryOp::XorAssign => {
                if let ExprKind::Ident { name } = &left.kind {
                    let sym = self.lookup(name);
                    let valid = match &sym {
                        Some(s) => !s.is_function,
                        None => false,
                    };
                    if !valid {
                        let msg = format!("Undefined variable '{name}'");
                        self.error(&msg, loc);
                        let _ = self.check_expr(program, right);
                        return TypeKind::Int;
                    }
                    let Some(sym) = sym else {
                        return TypeKind::Int;
                    };
                    let rt2 = self.check_expr(program, right);
                    self.check_assignability(sym.ty, rt2, loc, loc);
                    return sym.ty;
                }
                if let ExprKind::Index { base, index } = &left.kind {
                    let bt = self.check_expr(program, base);
                    let it = self.check_expr(program, index);
                    let mut elem = TypeKind::Int;
                    if it != TypeKind::Int {
                        self.error("Array index must be int", left.loc);
                    }
                    match bt {
                        TypeKind::CharPtr => elem = TypeKind::Char,
                        TypeKind::FloatPtr => elem = TypeKind::Float,
                        TypeKind::DoublePtr => elem = TypeKind::Double,
                        TypeKind::LongPtr => elem = TypeKind::Long,
                        TypeKind::UnsignedLongPtr => elem = TypeKind::UnsignedLong,
                        TypeKind::LongLongPtr => elem = TypeKind::LongLong,
                        TypeKind::UnsignedLongLongPtr => elem = TypeKind::UnsignedLongLong,
                        TypeKind::ShortPtr => elem = TypeKind::Short,
                        TypeKind::UnsignedShortPtr => elem = TypeKind::UnsignedShort,
                        TypeKind::SizeTPtr => elem = TypeKind::SizeT,
                        TypeKind::IntPtr => {}
                        _ => self.error("Subscript requires array or pointer", left.loc),
                    }
                    let rt2 = self.check_expr(program, right);
                    self.check_assignability(elem, rt2, loc, loc);
                    return elem;
                }
                if let ExprKind::Deref { operand } = &left.kind {
                    let pt = self.check_expr(program, operand);
                    let elem = pointer_element_type(pt);
                    if !is_pointer(pt) {
                        self.error("Cannot dereference non-pointer", left.loc);
                    }
                    let rt2 = self.check_expr(program, right);
                    self.check_assignability(elem, rt2, loc, loc);
                    return elem;
                }
                if let ExprKind::Member { base, field } = &left.kind {
                    let msid = expr_struct_id(program, self, base);
                    if let Some(am) = find_member(program, msid, field)
                        && am.is_array
                    {
                        self.error("Cannot assign to an array member", left.loc);
                        let _ = self.check_expr(program, right);
                        return TypeKind::Int;
                    }
                    let lhs_t = self.check_expr(program, left);
                    let rt2 = self.check_expr(program, right);
                    self.check_assignability(lhs_t, rt2, loc, loc);
                    return lhs_t;
                }
                self.error("Invalid assignment target", loc);
                let _ = self.check_expr(program, right);
                TypeKind::Int
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
                if lt == TypeKind::Double || rt == TypeKind::Double {
                    if is_numeric(lt) && is_numeric(rt) {
                        return TypeKind::Double;
                    }
                    self.error("Arithmetic requires numeric operands", loc);
                    return TypeKind::Double;
                }
                if lt == TypeKind::Float || rt == TypeKind::Float {
                    if is_numeric(lt) && is_numeric(rt) {
                        return TypeKind::Float;
                    }
                    self.error("Arithmetic requires numeric operands", loc);
                    return TypeKind::Float;
                }
                if is_integer(lt) && is_integer(rt) {
                    if lt == TypeKind::LongLong || rt == TypeKind::LongLong {
                        return TypeKind::LongLong;
                    }
                    if lt == TypeKind::Long || rt == TypeKind::Long {
                        return TypeKind::Long;
                    }
                    if lt == TypeKind::SizeT || rt == TypeKind::SizeT {
                        return TypeKind::SizeT;
                    }
                    return TypeKind::Int;
                }
                self.error("Arithmetic requires numeric operands", loc);
                TypeKind::Int
            }
            BinaryOp::Mod => {
                if is_integer(lt) && is_integer(rt) {
                    TypeKind::Int
                } else {
                    self.error("Modulo requires integer operands", loc);
                    TypeKind::Int
                }
            }
            BinaryOp::Eq | BinaryOp::Ne => {
                if lt != rt && !(is_numeric(lt) && is_numeric(rt)) {
                    self.error("Comparison requires same types", loc);
                }
                TypeKind::Bool
            }
            BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => {
                if is_numeric(lt) && is_numeric(rt) {
                    TypeKind::Bool
                } else {
                    self.error("Relational requires numeric operands", loc);
                    TypeKind::Bool
                }
            }
            BinaryOp::LogAnd | BinaryOp::LogOr => {
                if lt != TypeKind::Bool || rt != TypeKind::Bool {
                    self.error("Logical requires bool operands", loc);
                }
                TypeKind::Bool
            }
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                if is_integer(lt) && is_integer(rt) {
                    if lt == TypeKind::LongLong || rt == TypeKind::LongLong {
                        return TypeKind::LongLong;
                    }
                    if lt == TypeKind::Long || rt == TypeKind::Long {
                        return TypeKind::Long;
                    }
                    return TypeKind::Int;
                }
                self.error("Bitwise requires integer operands", loc);
                TypeKind::Int
            }
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                if is_integer(lt) && is_integer(rt) {
                    return lt;
                }
                self.error("Shift requires integer operands", loc);
                TypeKind::Int
            }
        }
    }

    fn check_call(&mut self, program: &Program, name: &str, args: &[Expr], loc: Span) -> TypeKind {
        let argc = args.len();
        match name {
            "print" => {
                for arg in args {
                    let _ = self.check_expr(program, arg);
                }
                TypeKind::Void
            }
            "input_int" => {
                if argc != 0 {
                    self.error("Wrong number of arguments to 'input_int'", loc);
                }
                TypeKind::Int
            }
            "input_str" => {
                if argc != 2 {
                    self.error("Wrong number of arguments to 'input_str'", loc);
                }
                if argc >= 1
                    && let Some(arg0) = args.first()
                {
                    let t = self.check_expr(program, arg0);
                    if t != TypeKind::CharPtr {
                        self.error("Input_str requires char* buffer", arg0.loc);
                    }
                }
                if argc >= 2
                    && let Some(arg1) = args.get(1)
                {
                    let t = self.check_expr(program, arg1);
                    if t != TypeKind::Int {
                        self.error("Input_str size must be int", arg1.loc);
                    }
                }
                TypeKind::Int
            }
            "puts" => {
                if argc != 1 {
                    self.error("Wrong number of arguments to 'puts'", loc);
                }
                if let Some(arg0) = args.first() {
                    let t = self.check_expr(program, arg0);
                    if t != TypeKind::CharPtr {
                        self.error("puts requires char*", arg0.loc);
                    }
                }
                TypeKind::Int
            }
            "putchar" => {
                if argc != 1 {
                    self.error("Wrong number of arguments to 'putchar'", loc);
                }
                if let Some(arg0) = args.first() {
                    let _ = self.check_expr(program, arg0);
                }
                TypeKind::Int
            }
            "getchar" => {
                if argc != 0 {
                    self.error("Wrong number of arguments to 'getchar'", loc);
                }
                TypeKind::Int
            }
            "fget" => {
                if argc != 1 {
                    self.error("Wrong number of arguments to 'fget'", loc);
                }
                if let Some(arg0) = args.first() {
                    let t = self.check_expr(program, arg0);
                    if t != TypeKind::CharPtr {
                        self.error("fget requires char* buffer", arg0.loc);
                    }
                }
                TypeKind::CharPtr
            }
            "fgets" => {
                if argc != 2 {
                    self.error("Wrong number of arguments to 'fgets'", loc);
                }
                if let Some(arg0) = args.first() {
                    let t = self.check_expr(program, arg0);
                    if t != TypeKind::CharPtr {
                        self.error("fgets requires char* buffer", arg0.loc);
                    }
                }
                if let Some(arg1) = args.get(1) {
                    let t = self.check_expr(program, arg1);
                    if t != TypeKind::Int {
                        self.error("fgets size must be int", arg1.loc);
                    }
                }
                TypeKind::CharPtr
            }
            "scanf" | "scanfs" => {
                if argc < 2 {
                    self.error("Wrong number of arguments", loc);
                }
                if let Some(arg0) = args.first() {
                    let t = self.check_expr(program, arg0);
                    if t != TypeKind::CharPtr {
                        self.error("Format must be char*", arg0.loc);
                    }
                }
                for arg in args.iter().skip(1) {
                    let _ = self.check_expr(program, arg);
                }
                TypeKind::Int
            }
            "printf" => {
                for arg in args {
                    let _ = self.check_expr(program, arg);
                }
                TypeKind::Int
            }
            _ => {
                let sym = self.lookup(name);
                if let Some(sym) = &sym
                    && sym.ty == TypeKind::FuncPtr
                    && !sym.is_function
                {
                    let sig = sym.fn_sig.clone();
                    let param_count = sig.as_ref().map(|s| s.param_types.len());
                    if param_count != Some(argc) {
                        let msg = format!("Wrong number of arguments to '{name}'");
                        self.error(&msg, loc);
                    }
                    for (i, arg) in args.iter().enumerate() {
                        let at = self.check_expr(program, arg);
                        if let Some(sig) = &sig
                            && let Some(pt) = sig.param_types.get(i)
                        {
                            self.check_conversion(
                                *pt,
                                at,
                                arg.loc,
                                "Type mismatch in function pointer call",
                            );
                        }
                    }
                    return sig.as_ref().map(|s| s.return_type).unwrap_or(TypeKind::Int);
                }
                let valid = match &sym {
                    Some(s) => s.is_function,
                    None => false,
                };
                if !valid {
                    let msg = format!("Undefined function '{name}'");
                    self.error(&msg, loc);
                    for arg in args {
                        let _ = self.check_expr(program, arg);
                    }
                    return TypeKind::Int;
                }
                let Some(sym) = sym else {
                    return TypeKind::Int;
                };
                if argc as i32 != sym.arity {
                    let msg = format!("Wrong number of arguments to '{name}'");
                    self.error(&msg, loc);
                }
                let param_types: Vec<TypeKind> = program
                    .functions
                    .iter()
                    .find(|f| f.name == name)
                    .map(|f| f.params.iter().map(|p| p.ty).collect())
                    .unwrap_or_default();
                for (i, arg) in args.iter().enumerate() {
                    let at = self.check_expr(program, arg);
                    if let Some(pt) = param_types.get(i).copied() {
                        self.check_conversion(pt, at, arg.loc, "Type mismatch in call argument");
                    }
                }
                sym.ty
            }
        }
    }

    fn check_stmt(&mut self, program: &Program, stmt: &Stmt, expected_return: TypeKind) {
        match &stmt.kind {
            StmtKind::Block { statements } => {
                self.push_scope();
                for s in statements {
                    self.check_stmt(program, s, expected_return);
                }
                self.pop_scope();
            }
            StmtKind::VarDecl {
                ty,
                struct_id,
                fn_sig,
                name,
                array_size,
                init,
            } => {
                let mut vt = *ty;
                if vt == TypeKind::Void {
                    self.error("Variable cannot have type void", stmt.loc);
                    return;
                }
                if *array_size > 0 {
                    vt = match vt {
                        TypeKind::Int | TypeKind::UnsignedInt => TypeKind::IntPtr,
                        TypeKind::Char => TypeKind::CharPtr,
                        TypeKind::Short | TypeKind::UnsignedShort => TypeKind::ShortPtr,
                        TypeKind::Long | TypeKind::UnsignedLong => TypeKind::LongPtr,
                        TypeKind::LongLong | TypeKind::UnsignedLongLong => TypeKind::LongLongPtr,
                        TypeKind::SizeT => TypeKind::SizeTPtr,
                        TypeKind::Float => TypeKind::FloatPtr,
                        TypeKind::Double => TypeKind::DoublePtr,
                        other => other,
                    };
                }
                let sym = Symbol {
                    ty: vt,
                    is_function: false,
                    arity: 0,
                    struct_id: *struct_id,
                    fn_sig: fn_sig.clone(),
                };
                if vt == TypeKind::Struct
                    && let Some(init_expr) = init
                    && !matches!(init_expr.kind, ExprKind::InitList { .. })
                {
                    let t1 = self.check_expr(program, init_expr);
                    let t2 = self.check_expr(program, init_expr);
                    if t1 != TypeKind::Struct && t2 != TypeKind::StructPtr {
                        self.error("Struct initialization is not supported yet", stmt.loc);
                        return;
                    }
                }
                if vt == TypeKind::Struct
                    && let Some(init_expr) = init
                    && !matches!(init_expr.kind, ExprKind::InitList { .. })
                {
                    let _ = self.check_expr(program, init_expr);
                }
                if let Some(init_expr) = init
                    && matches!(init_expr.kind, ExprKind::InitList { .. })
                    && vt != TypeKind::Struct
                {
                    self.error("Initializer list requires a struct type", stmt.loc);
                    return;
                }
                if vt == TypeKind::Struct
                    && let Some(init_expr) = init
                    && let ExprKind::InitList { items } = &init_expr.kind
                {
                    let def = if *struct_id >= 0 {
                        program.structs.get(*struct_id as usize)
                    } else {
                        None
                    };
                    if let Some(d) = def
                        && items.len() > d.members.len()
                    {
                        self.error("Too many initializers for struct", stmt.loc);
                        return;
                    }
                    for (i, item) in items.iter().enumerate() {
                        let it = self.check_expr(program, item);
                        if let Some(d) = def
                            && let Some(member) = d.members.get(i)
                            && !types_assignable(member.ty, it)
                        {
                            if is_narrowing_conversion(member.ty, it) {
                                self.error(
                                    "Narrowing conversion requires an explicit cast",
                                    item.loc,
                                );
                                self.diag.tip("insert an explicit cast such as (int)value");
                            } else {
                                self.error("Type mismatch in struct initializer", item.loc);
                            }
                        }
                    }
                }
                if !self.declare(name, sym, stmt.loc) {
                    return;
                }
                if let Some(init_expr) = init
                    && !matches!(init_expr.kind, ExprKind::InitList { .. })
                {
                    let t = self.check_expr(program, init_expr);
                    if !types_assignable(vt, t) {
                        if is_narrowing_conversion(vt, t) {
                            self.error(
                                "Narrowing conversion requires an explicit cast",
                                init_expr.loc,
                            );
                            self.diag.fix(&format!("({})%s", type_display(vt)));
                            self.diag.tip("insert an explicit cast such as (int)value");
                        } else {
                            self.error("Type mismatch in initializer", stmt.loc);
                        }
                    }
                } else if let Some(init_expr) = init
                    && matches!(init_expr.kind, ExprKind::InitList { .. })
                {
                    let _ = self.check_expr(program, init_expr);
                }
            }
            StmtKind::Expr { expression } => {
                let _ = self.check_expr(program, expression);
            }
            StmtKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let t = self.check_expr(program, condition);
                if t != TypeKind::Bool {
                    self.error("If condition must be bool", stmt.loc);
                }
                self.check_stmt(program, then_branch, expected_return);
                if let Some(branch) = else_branch {
                    self.check_stmt(program, branch, expected_return);
                }
            }
            StmtKind::DoWhile { body, condition } => {
                self.loop_depth += 1;
                self.check_stmt(program, body, expected_return);
                let t = self.check_expr(program, condition);
                if t != TypeKind::Bool {
                    self.error("Do-while condition must be bool", stmt.loc);
                }
                self.loop_depth -= 1;
            }
            StmtKind::Switch {
                condition,
                cases,
                default_body,
            } => {
                let t = self.check_expr(program, condition);
                if !is_integer(t) {
                    self.error("Switch condition must be integer", stmt.loc);
                }
                self.switch_depth += 1;
                for (ci, case) in cases.iter().enumerate() {
                    for other in cases.iter().skip(ci + 1) {
                        if case.value == other.value {
                            self.error("Duplicate case value", stmt.loc);
                        }
                    }
                    if let Some(body) = &case.body {
                        self.check_stmt(program, body, expected_return);
                    }
                }
                if let Some(body) = default_body {
                    self.check_stmt(program, body, expected_return);
                }
                self.switch_depth -= 1;
            }
            StmtKind::While { condition, body } => {
                self.loop_depth += 1;
                let t = self.check_expr(program, condition);
                if t != TypeKind::Bool {
                    self.error("While condition must be bool", stmt.loc);
                }
                self.check_stmt(program, body, expected_return);
                self.loop_depth -= 1;
            }
            StmtKind::Return { value } => {
                if let Some(value) = value {
                    let t = self.check_expr(program, value);
                    self.check_conversion(expected_return, t, stmt.loc, "Return type mismatch");
                } else if expected_return != TypeKind::Void {
                    self.error("Expected return value", stmt.loc);
                }
            }
            StmtKind::For {
                init,
                condition,
                update,
                body,
            } => {
                self.loop_depth += 1;
                if let Some(init_stmt) = init {
                    self.check_stmt(program, init_stmt, expected_return);
                }
                if let Some(condition_expr) = condition {
                    let t = self.check_expr(program, condition_expr);
                    if t != TypeKind::Bool {
                        self.error("For condition must be bool", stmt.loc);
                    }
                }
                if let Some(update_expr) = update {
                    let _ = self.check_expr(program, update_expr);
                }
                self.check_stmt(program, body, expected_return);
                self.loop_depth -= 1;
            }
            StmtKind::Break => {
                if self.loop_depth <= 0 && self.switch_depth <= 0 {
                    self.error("'break' must be inside a loop or switch", stmt.loc);
                }
            }
            StmtKind::Continue => {
                if self.loop_depth <= 0 {
                    self.error("'continue' must be inside a loop", stmt.loc);
                }
            }
            StmtKind::Goto { label } => {
                if !label.is_empty() && !self.goto_labels.iter().any(|(l, _)| l == label) {
                    self.goto_labels.push((label.clone(), stmt.loc.line));
                }
            }
            StmtKind::Label { label, stmt: inner } => {
                if !label.is_empty() && !self.declared_labels.iter().any(|(l, _)| l == label) {
                    self.declared_labels.push((label.clone(), stmt.loc.line));
                }
                if let Some(inner_stmt) = inner {
                    self.check_stmt(program, inner_stmt, expected_return);
                }
            }
        }
    }

    fn check_function(&mut self, program: &Program, fn_decl: &FunctionDecl) {
        self.push_scope();
        for param in &fn_decl.params {
            if param.ty == TypeKind::Void {
                self.error("Parameter cannot have type void", fn_decl.loc);
            }
            let sym = Symbol {
                ty: param.ty,
                is_function: false,
                arity: 0,
                struct_id: param.struct_id,
                fn_sig: param.fn_sig.clone(),
            };
            self.declare(&param.name, sym, fn_decl.loc);
        }
        if let Some(body) = &fn_decl.body {
            self.goto_labels.clear();
            self.declared_labels.clear();
            self.check_stmt(program, body, fn_decl.return_type);

            let gotos = self.goto_labels.clone();
            let decls = self.declared_labels.clone();
            for (glabel, gline) in &gotos {
                let mut found = false;
                for (dlabel, dline) in &decls {
                    if dlabel == glabel {
                        found = true;
                        if dline < gline {
                            let msg = format!("Backward goto to label '{glabel}' is not allowed");
                            self.error(&msg, fn_decl.loc);
                        }
                        break;
                    }
                }
                if !found {
                    let msg = format!("Goto label '{glabel}' is not declared");
                    self.error(&msg, fn_decl.loc);
                }
            }
            for (dlabel, _) in &decls {
                if !gotos.iter().any(|(glabel, _)| glabel == dlabel) {
                    let msg = format!("Label '{dlabel}' is declared but not used");
                    self.error(&msg, fn_decl.loc);
                }
            }
        }
        self.pop_scope();
    }
}

/// Analyze `program`, emitting diagnostics into `diag`.
///
/// Returns true when no error-level diagnostics were produced.
pub fn analyze(program: &mut Program, diag: &mut DiagnosticEngine) -> bool {
    let mut analyzer = Analyzer::new(diag);
    analyzer.push_scope();
    for f in &program.functions {
        let sym = Symbol {
            ty: f.return_type,
            is_function: true,
            arity: f.params.len() as i32,
            struct_id: f.return_struct_id,
            fn_sig: f.return_fn_sig.clone(),
        };
        let name = f.name.clone();
        let loc = f.loc;
        analyzer.declare(&name, sym, loc);
    }
    for i in 0..program.functions.len() {
        let fn_decl = match program.functions.get(i) {
            Some(f) => f,
            None => continue,
        };
        analyzer.check_function(program, fn_decl);
    }
    analyzer.pop_scope();
    !analyzer.had_error
}
