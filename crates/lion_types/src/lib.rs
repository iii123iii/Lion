mod diagnostic;
mod model;
mod type_module_impl;
mod typed;

pub use diagnostic::{
    Diagnostic, DiagnosticBundle, DiagnosticLabel, DiagnosticPhase, RenderedDiagnosticOptions,
    Severity,
};
pub use lion_hir::Builtin;
pub use model::{Type, type_from_name};
pub use type_module_impl::type_module;
pub use typed::{
    TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedParam, TypedStmt, TypedStmtKind,
};
