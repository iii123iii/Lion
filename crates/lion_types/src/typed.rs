use lion_ast::{BinOp, Span, UnaryOp};
use lion_hir::{BindingId, Builtin, ExprId, FnId};

use crate::Type;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedModule {
    pub file_id: u32,
    pub functions: Vec<TypedFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedParam {
    pub binding: BindingId,
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedFunction {
    pub id: FnId,
    pub name: String,
    pub params: Vec<TypedParam>,
    pub body: Vec<TypedStmt>,
    pub return_type: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedStmt {
    pub span: Span,
    pub kind: TypedStmtKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedStmtKind {
    Let {
        binding: BindingId,
        name: String,
        mutable: bool,
        ty: Type,
        value: TypedExpr,
    },
    Assign {
        binding: BindingId,
        value: TypedExpr,
    },
    Print(TypedExpr),
    Return(Option<TypedExpr>),
    Expr(TypedExpr),
    If {
        condition: TypedExpr,
        then_body: Vec<TypedStmt>,
        elif_branches: Vec<(TypedExpr, Vec<TypedStmt>)>,
        else_body: Option<Vec<TypedStmt>>,
    },
    While {
        condition: TypedExpr,
        body: Vec<TypedStmt>,
    },
    For {
        binding: BindingId,
        name: String,
        item_ty: Type,
        iter: TypedExpr,
        body: Vec<TypedStmt>,
    },
    Break,
    Continue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedExpr {
    pub id: ExprId,
    pub span: Span,
    pub ty: Type,
    pub kind: TypedExprKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedExprKind {
    String(String),
    Integer(i64),
    Bool(bool),
    Array(Vec<TypedExpr>),
    Binding(BindingId),
    UserCall {
        callee: FnId,
        args: Vec<TypedExpr>,
    },
    BuiltinCall {
        builtin: Builtin,
        args: Vec<TypedExpr>,
    },
    Index {
        target: Box<TypedExpr>,
        index: Box<TypedExpr>,
    },
    BinOp {
        op: BinOp,
        left: Box<TypedExpr>,
        right: Box<TypedExpr>,
    },
    UnaryOp {
        op: UnaryOp,
        expr: Box<TypedExpr>,
    },
}
