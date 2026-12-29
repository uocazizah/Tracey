//! Abstract syntax tree mirroring `include/tracey/ast.h`.

use crate::diagnostics::Span;

/// Source location attached to AST nodes (alias for the diagnostic span).
pub type SourceLoc = Span;

/// Built-in, pointer, aggregate and function-pointer type kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(clippy::upper_case_acronyms)]
pub enum TypeKind {
    #[default]
    Void,
    Int,
    UnsignedInt,
    Bool,
    Char,
    Short,
    UnsignedShort,
    Long,
    UnsignedLong,
    LongLong,
    UnsignedLongLong,
    SizeT,
    CharPtr,
    BoolPtr,
    IntPtr,
    UnsignedIntPtr,
    ShortPtr,
    UnsignedShortPtr,
    LongPtr,
    UnsignedLongPtr,
    LongLongPtr,
    UnsignedLongLongPtr,
    SizeTPtr,
    Float,
    Double,
    FloatPtr,
    DoublePtr,
    Struct,
    StructPtr,
    FuncPtr,
    PtrPtr,
}

/// True for the unsigned integer kinds.
pub fn is_unsigned_int_kind(t: TypeKind) -> bool {
    matches!(
        t,
        TypeKind::UnsignedInt
            | TypeKind::UnsignedShort
            | TypeKind::UnsignedLong
            | TypeKind::UnsignedLongLong
            | TypeKind::SizeT
    )
}

/// Integer promotion: narrow types promote to `int`, wider types are unchanged.
pub fn promote_int(t: TypeKind) -> TypeKind {
    match t {
        TypeKind::Char | TypeKind::Short | TypeKind::UnsignedShort | TypeKind::Bool => {
            TypeKind::Int
        }
        other => other,
    }
}

fn int_rank(t: TypeKind) -> u8 {
    match t {
        TypeKind::Int | TypeKind::UnsignedInt => 1,
        TypeKind::Long | TypeKind::UnsignedLong => 2,
        TypeKind::LongLong | TypeKind::UnsignedLongLong | TypeKind::SizeT => 3,
        _ => 0,
    }
}

fn int_width(t: TypeKind) -> u8 {
    match t {
        TypeKind::Int | TypeKind::UnsignedInt => 4,
        _ => 8,
    }
}

/// Usual arithmetic conversion for two integer operand types.
pub fn common_integer_type(lt: TypeKind, rt: TypeKind) -> TypeKind {
    let lt = promote_int(lt);
    let rt = promote_int(rt);
    if lt == rt {
        return lt;
    }
    let lu = is_unsigned_int_kind(lt);
    let ru = is_unsigned_int_kind(rt);
    if lu == ru {
        if int_rank(lt) >= int_rank(rt) {
            return lt;
        }
        return rt;
    }
    let (signed, unsigned) = if lu { (rt, lt) } else { (lt, rt) };
    if int_rank(unsigned) >= int_rank(signed) {
        return unsigned;
    }
    if int_width(signed) > int_width(unsigned) {
        return signed;
    }
    match signed {
        TypeKind::Long => TypeKind::UnsignedLong,
        TypeKind::LongLong => TypeKind::UnsignedLongLong,
        _ => TypeKind::UnsignedInt,
    }
}

/// Returns the pointer type whose pointee is `base`, when one exists.
pub fn pointer_to(base: TypeKind) -> Option<TypeKind> {
    match base {
        TypeKind::Int => Some(TypeKind::IntPtr),
        TypeKind::UnsignedInt => Some(TypeKind::UnsignedIntPtr),
        TypeKind::Char => Some(TypeKind::CharPtr),
        TypeKind::Bool => Some(TypeKind::BoolPtr),
        TypeKind::Short => Some(TypeKind::ShortPtr),
        TypeKind::UnsignedShort => Some(TypeKind::UnsignedShortPtr),
        TypeKind::Long => Some(TypeKind::LongPtr),
        TypeKind::UnsignedLong => Some(TypeKind::UnsignedLongPtr),
        TypeKind::LongLong => Some(TypeKind::LongLongPtr),
        TypeKind::UnsignedLongLong => Some(TypeKind::UnsignedLongLongPtr),
        TypeKind::SizeT => Some(TypeKind::SizeTPtr),
        TypeKind::Float => Some(TypeKind::FloatPtr),
        TypeKind::Double => Some(TypeKind::DoublePtr),
        TypeKind::Struct => Some(TypeKind::StructPtr),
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
        | TypeKind::PtrPtr => Some(TypeKind::PtrPtr),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    LogNot,
    BitNot,
    PreInc,
    PreDec,
    PostInc,
    PostDec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    LogAnd,
    LogOr,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    ModAssign,
    ShlAssign,
    ShrAssign,
    AndAssign,
    OrAssign,
    XorAssign,
}

/// Function signature used for function-pointer and sizeof(type) nodes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FuncSig {
    pub return_type: TypeKind,
    pub param_types: Vec<TypeKind>,
}

/// Expression node with its kind and source location.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub loc: Span,
}

impl Expr {
    pub fn new(kind: ExprKind, loc: Span) -> Self {
        Expr { kind, loc }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Int {
        value: i64,
        ty: TypeKind,
    },
    Bool {
        value: bool,
    },
    Real {
        value: f64,
        is_float: bool,
    },
    String {
        value: String,
    },
    Char {
        value: i32,
    },
    Ident {
        name: String,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Addr {
        operand: Box<Expr>,
    },
    Deref {
        operand: Box<Expr>,
    },
    Call {
        callee: String,
        args: Vec<Expr>,
    },
    Ternary {
        condition: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
    },
    Member {
        base: Box<Expr>,
        field: String,
    },
    InitList {
        items: Vec<Expr>,
    },
    Cast {
        ty: TypeKind,
        struct_id: i32,
        operand: Box<Expr>,
    },
    Sizeof {
        is_type: bool,
        ty: TypeKind,
        struct_id: i32,
        fn_sig: Option<Box<FuncSig>>,
        operand: Option<Box<Expr>>,
    },
}

/// Switch case arm.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchCase {
    pub value: i64,
    pub has_value: bool,
    pub body: Option<Box<Stmt>>,
}

/// Statement node with its kind and source location.
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub loc: Span,
}

impl Stmt {
    pub fn new(kind: StmtKind, loc: Span) -> Self {
        Stmt { kind, loc }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Block {
        statements: Vec<Stmt>,
    },
    VarDecl {
        ty: TypeKind,
        struct_id: i32,
        fn_sig: Option<Box<FuncSig>>,
        name: String,
        array_size: usize,
        init: Option<Box<Expr>>,
    },
    Expr {
        expression: Box<Expr>,
    },
    If {
        condition: Box<Expr>,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    While {
        condition: Box<Expr>,
        body: Box<Stmt>,
    },
    Switch {
        condition: Box<Expr>,
        cases: Vec<SwitchCase>,
        default_body: Option<Box<Stmt>>,
    },
    DoWhile {
        body: Box<Stmt>,
        condition: Box<Expr>,
    },
    For {
        init: Option<Box<Stmt>>,
        condition: Option<Box<Expr>>,
        update: Option<Box<Expr>>,
        body: Box<Stmt>,
    },
    Break,
    Continue,
    Goto {
        label: String,
    },
    Label {
        label: String,
        stmt: Option<Box<Stmt>>,
    },
    Return {
        value: Option<Box<Expr>>,
    },
}

/// Function parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub ty: TypeKind,
    pub struct_id: i32,
    pub fn_sig: Option<Box<FuncSig>>,
    pub name: String,
}

/// Top-level function declaration/definition.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    pub return_type: TypeKind,
    pub return_struct_id: i32,
    pub return_fn_sig: Option<Box<FuncSig>>,
    pub name: String,
    pub params: Vec<Param>,
    pub variadic: bool,
    pub body: Option<Box<Stmt>>,
    pub loc: Span,
}

/// Top-level (file-scope) variable declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalDecl {
    pub ty: TypeKind,
    pub struct_id: i32,
    pub fn_sig: Option<Box<FuncSig>>,
    pub name: String,
    pub array_size: usize,
    pub init: Option<Box<Expr>>,
    pub loc: Span,
}

/// Struct member with computed layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructMember {
    pub ty: TypeKind,
    pub struct_id: i32,
    pub is_array: bool,
    pub element_count: usize,
    pub name: String,
    pub offset: usize,
}

/// Struct definition with computed layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub name: String,
    pub members: Vec<StructMember>,
    pub size: usize,
    pub alignment: usize,
}

impl StructDef {
    pub fn new(name: &str) -> Self {
        StructDef {
            name: name.to_string(),
            members: Vec::new(),
            size: 0,
            alignment: 1,
        }
    }

    /// Append a member, computing aligned layout with overflow checks.
    #[allow(clippy::too_many_arguments)]
    pub fn add_member(
        &mut self,
        name: &str,
        ty: TypeKind,
        struct_id: i32,
        is_array: bool,
        element_count: usize,
        size: usize,
        alignment: usize,
    ) -> bool {
        if element_count == 0 || size == 0 || alignment == 0 {
            return false;
        }
        if self.members.iter().any(|m| m.name == name) {
            return false;
        }

        let mut offset = self.size;
        if !offset.is_multiple_of(alignment) {
            let pad = alignment - (offset % alignment);
            match offset.checked_add(pad) {
                Some(v) => offset = v,
                None => return false,
            }
        }
        let Some(mut new_size) = offset.checked_add(size) else {
            return false;
        };
        let mut new_alignment = self.alignment.max(alignment);
        if new_alignment == 0 {
            new_alignment = 1;
        }
        if !new_size.is_multiple_of(new_alignment) {
            let pad = new_alignment - (new_size % new_alignment);
            match new_size.checked_add(pad) {
                Some(v) => new_size = v,
                None => return false,
            }
        }

        self.members.push(StructMember {
            ty,
            struct_id,
            is_array,
            element_count,
            name: name.to_string(),
            offset,
        });
        self.alignment = new_alignment;
        self.size = new_size;
        true
    }
}

/// Parsed translation unit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    pub functions: Vec<FunctionDecl>,
    pub structs: Vec<StructDef>,
    pub globals: Vec<GlobalDecl>,
}

/// Evaluate an integer constant expression, returning `None` for anything
/// that depends on runtime state (identifiers, calls, ...).
pub fn eval_int_const(expr: &Expr) -> Option<i64> {
    match &expr.kind {
        ExprKind::Int { value, .. } => Some(*value),
        ExprKind::Bool { value } => Some(i64::from(*value)),
        ExprKind::Char { value } => Some(i64::from(*value)),
        ExprKind::Unary { op, operand } => {
            let v = eval_int_const(operand)?;
            match op {
                UnaryOp::Neg => Some(v.wrapping_neg()),
                UnaryOp::LogNot => Some(i64::from(v == 0)),
                UnaryOp::BitNot => Some(!v),
                _ => None,
            }
        }
        ExprKind::Binary { op, left, right } => {
            let a = eval_int_const(left)?;
            let b = eval_int_const(right)?;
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
        ExprKind::Cast { ty, operand, .. } => {
            let v = eval_int_const(operand)?;
            Some(match ty {
                TypeKind::Bool => i64::from(v != 0),
                TypeKind::Char => i64::from(v as i8),
                TypeKind::Short => i64::from(v as i16),
                TypeKind::UnsignedShort => i64::from(v as u16),
                TypeKind::Int => i64::from(v as i32),
                TypeKind::UnsignedInt => i64::from(v as u32),
                _ => v,
            })
        }
        _ => None,
    }
}

/// Evaluate a floating-point constant expression.
pub fn eval_float_const(expr: &Expr) -> Option<f64> {
    match &expr.kind {
        ExprKind::Real { value, .. } => Some(*value),
        ExprKind::Int { value, .. } => Some(*value as f64),
        ExprKind::Bool { value } => Some(if *value { 1.0 } else { 0.0 }),
        ExprKind::Char { value } => Some(f64::from(*value)),
        ExprKind::Unary {
            op: UnaryOp::Neg,
            operand,
        } => Some(-eval_float_const(operand)?),
        ExprKind::Cast { operand, .. } => eval_float_const(operand),
        _ => None,
    }
}

impl Program {
    pub fn new() -> Self {
        Program::default()
    }

    /// Declare a struct tag and return its id.
    pub fn add_struct(&mut self, name: &str) -> i32 {
        let id = self.structs.len();
        self.structs.push(StructDef::new(name));
        i32::try_from(id).unwrap_or(-1)
    }

    /// Look up a struct tag by name (first match).
    pub fn find_struct(&self, name: &str) -> Option<&StructDef> {
        self.structs.iter().find(|s| s.name == name)
    }

    /// Resolve a struct tag to its index, or -1 when unknown.
    pub fn find_struct_id(&self, name: &str) -> i32 {
        match self.structs.iter().position(|s| s.name == name) {
            Some(id) => i32::try_from(id).unwrap_or(-1),
            None => -1,
        }
    }
}
