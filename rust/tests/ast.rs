#![allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing)]

use tracey::ast::{
    BinaryOp, Expr, ExprKind, FuncSig, FunctionDecl, Param, Program, Stmt, StmtKind, StructDef,
    TypeKind, UnaryOp,
};
use tracey::diagnostics::Span;

#[test]
fn program_adds_struct_and_finds_by_name_and_id() {
    let mut program = Program::default();
    let id = program.add_struct("Point");
    assert_eq!(id, 0);
    assert_eq!(program.find_struct_id("Point"), 0);
    assert_eq!(program.find_struct_id("Missing"), -1);
    let def = program.find_struct("Point").expect("struct must exist");
    assert_eq!(def.name, "Point");
    assert_eq!(def.name, "Point");
    assert_eq!(program.find_struct("Missing"), None);
}

#[test]
fn program_duplicate_struct_tag_resolves_first() {
    let mut program = Program::default();
    let first = program.add_struct("Dup");
    let second = program.add_struct("Dup");
    assert_ne!(first, second);
    assert_eq!(program.find_struct_id("Dup"), first);
}

#[test]
fn struct_member_layout_matches_expected() {
    let mut def = StructDef::new("S");
    assert!(def.add_member(
        "c",
        TypeKind::Char,
        -1,
        false,
        1,
        1,
        1
    ));
    assert!(def.add_member(
        "vals",
        TypeKind::Int,
        -1,
        true,
        3,
        24,
        8
    ));
    assert_eq!(def.members.len(), 2);
    assert_eq!(def.members[0].name, "c");
    assert_eq!(def.members[0].offset, 0);
    assert!(!def.members[0].is_array);
    assert_eq!(def.members[0].element_count, 1);
    assert_eq!(def.members[1].name, "vals");
    assert_eq!(def.members[1].offset, 8);
    assert!(def.members[1].is_array);
    assert_eq!(def.members[1].element_count, 3);
    assert_eq!(def.size, 32);
    assert_eq!(def.alignment, 8);
}

#[test]
fn struct_member_rejects_duplicate_zero_and_overflow() {
    let mut def = StructDef::new("Bad");
    assert!(!def.add_member("x", TypeKind::Int, -1, false, 1, 0, 4));
    assert!(!def.add_member("x", TypeKind::Int, -1, false, 1, 4, 0));
    assert!(!def.add_member("x", TypeKind::Int, -1, false, 0, 4, 4));
    assert!(def.add_member("x", TypeKind::Int, -1, false, 1, 4, 4));
    assert!(!def.add_member("x", TypeKind::Int, -1, false, 1, 4, 4));
    let before = def.size;
    assert!(!def.add_member(
        "huge",
        TypeKind::Int,
        -1,
        false,
        1,
        usize::MAX,
        4
    ));
    assert_eq!(def.size, before);
    assert_eq!(def.members.len(), 1);
}

#[test]
fn function_decl_and_expr_stmt_construction() {
    let sig = FuncSig {
        return_type: TypeKind::Int,
        param_types: vec![TypeKind::Int, TypeKind::CharPtr],
    };
    let param = Param {
        ty: TypeKind::CharPtr,
        struct_id: -1,
        fn_sig: None,
        name: "s".to_string(),
    };
    let call = Expr::new(
        ExprKind::Call {
            callee: "puts".to_string(),
            args: vec![Expr::new(
                ExprKind::Ident {
                    name: "s".to_string(),
                },
                Span::point(2, 12),
            )],
        },
        Span::point(2, 5),
    );
    let body = Stmt::new(
        StmtKind::Block {
            statements: vec![
                Stmt::new(
                    StmtKind::Expr {
                        expression: Box::new(call),
                    },
                    Span::point(2, 5),
                ),
                Stmt::new(
                    StmtKind::Return {
                        value: Some(Box::new(Expr::new(
                            ExprKind::Int {
                                value: 0,
                                ty: TypeKind::Int,
                            },
                            Span::point(3, 12),
                        ))),
                    },
                    Span::point(3, 5),
                ),
            ],
        },
        Span::point(1, 1),
    );
    let func = FunctionDecl {
        return_type: TypeKind::Int,
        return_struct_id: -1,
        return_fn_sig: None,
        name: "main".to_string(),
        params: vec![param],
        variadic: false,
        body: Some(Box::new(body)),
        loc: Span::point(1, 1),
    };
    assert_eq!(sig.param_types.len(), 2);
    assert_eq!(func.name, "main");
    assert_eq!(func.params[0].name, "s");
    let program = Program {
        functions: vec![func],
        structs: Vec::new(),
    };
    assert_eq!(program.functions.len(), 1);
    match program.functions[0].body.as_deref().map(|s| &s.kind) {
        Some(StmtKind::Block { statements }) => assert_eq!(statements.len(), 2),
        _ => panic!("expected block body"),
    }
}

#[test]
fn unary_and_binary_op_variants_are_constructible() {
    let expr = Expr::new(
        ExprKind::Binary {
            op: BinaryOp::Add,
            left: Box::new(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(Expr::new(
                        ExprKind::Int {
                            value: 1,
                            ty: TypeKind::Int,
                        },
                        Span::point(1, 1),
                    )),
                },
                Span::point(1, 1),
            )),
            right: Box::new(Expr::new(
                ExprKind::Bool { value: true },
                Span::point(1, 3),
            )),
        },
        Span::point(1, 2),
    );
    match expr.kind {
        ExprKind::Binary { op, .. } => assert_eq!(op, BinaryOp::Add),
        _ => panic!("expected binary"),
    }
}
