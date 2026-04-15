use std::collections::HashMap;

use lion_ast::{BinOp, Span, UnaryOp};
use lion_hir::{BindingId, Builtin, FnId};
use lion_types::{
    Type, TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt, TypedStmtKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub usize);

#[derive(Debug, Clone)]
pub struct MirProgram {
    pub functions: Vec<MirFunction>,
}

#[derive(Debug, Clone)]
pub struct MirFunction {
    pub id: FnId,
    pub name: String,
    pub params: Vec<LocalId>,
    pub locals: Vec<MirLocal>,
    pub blocks: Vec<BasicBlock>,
    pub entry: BlockId,
    pub return_type: Type,
}

#[derive(Debug, Clone)]
pub struct MirLocal {
    pub id: LocalId,
    pub name_debug: String,
    pub ty: Type,
    pub kind: MirLocalKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirLocalKind {
    Param,
    UserLocal,
    Temp,
}

#[derive(Debug, Clone)]
pub struct BasicBlock {
    pub id: BlockId,
    pub insts: Vec<MirInst>,
    pub terminator: MirTerminator,
}

#[derive(Debug, Clone)]
pub enum MirInst {
    ConstString {
        dst: LocalId,
        value: String,
        span: Span,
    },
    ConstInt {
        dst: LocalId,
        value: i64,
        span: Span,
    },
    ConstBool {
        dst: LocalId,
        value: bool,
        span: Span,
    },
    Copy {
        dst: LocalId,
        src: LocalId,
        span: Span,
    },
    Array {
        dst: LocalId,
        items: Vec<LocalId>,
        span: Span,
    },
    BuiltinCall {
        dst: LocalId,
        builtin: Builtin,
        args: Vec<LocalId>,
        span: Span,
    },
    UserCall {
        dst: LocalId,
        callee: FnId,
        args: Vec<LocalId>,
        span: Span,
    },
    Index {
        dst: LocalId,
        target: LocalId,
        index: LocalId,
        span: Span,
    },
    BinOp {
        dst: LocalId,
        op: BinOp,
        left: LocalId,
        right: LocalId,
        span: Span,
    },
    UnaryOp {
        dst: LocalId,
        op: UnaryOp,
        src: LocalId,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub enum MirTerminator {
    Goto(BlockId),
    Branch {
        cond: LocalId,
        then_bb: BlockId,
        else_bb: BlockId,
    },
    Return(Option<LocalId>),
    Unreachable,
}

pub fn lower(module: &TypedModule) -> MirProgram {
    MirProgram {
        functions: module.functions.iter().map(lower_function).collect(),
    }
}

fn lower_function(function: &TypedFunction) -> MirFunction {
    let entry = BlockId(0);
    let mut builder = FunctionBuilder {
        locals: Vec::new(),
        blocks: vec![BasicBlock {
            id: entry,
            insts: Vec::new(),
            terminator: MirTerminator::Unreachable,
        }],
        binding_locals: HashMap::new(),
        current: entry,
        loop_stack: Vec::new(),
    };

    let mut params = Vec::new();
    for param in &function.params {
        let local = builder.new_local(&param.name, param.ty.clone(), MirLocalKind::Param);
        builder.binding_locals.insert(param.binding, local);
        params.push(local);
    }

    builder.lower_stmts(&function.body);
    if matches!(builder.current().terminator, MirTerminator::Unreachable) {
        builder.current_mut().terminator = MirTerminator::Return(None);
    }

    MirFunction {
        id: function.id,
        name: function.name.clone(),
        params,
        locals: builder.locals,
        blocks: builder.blocks,
        entry,
        return_type: function.return_type.clone(),
    }
}

struct FunctionBuilder {
    locals: Vec<MirLocal>,
    blocks: Vec<BasicBlock>,
    binding_locals: HashMap<BindingId, LocalId>,
    current: BlockId,
    loop_stack: Vec<(BlockId, BlockId)>,
}

impl FunctionBuilder {
    fn new_local(&mut self, name_debug: &str, ty: Type, kind: MirLocalKind) -> LocalId {
        let id = LocalId(self.locals.len());
        self.locals.push(MirLocal {
            id,
            name_debug: name_debug.to_string(),
            ty,
            kind,
        });
        id
    }

    fn new_temp(&mut self, ty: Type) -> LocalId {
        self.new_local("__tmp", ty, MirLocalKind::Temp)
    }

    fn new_block(&mut self) -> BlockId {
        let id = BlockId(self.blocks.len());
        self.blocks.push(BasicBlock {
            id,
            insts: Vec::new(),
            terminator: MirTerminator::Unreachable,
        });
        id
    }

    fn current(&self) -> &BasicBlock {
        &self.blocks[self.current.0]
    }

    fn current_mut(&mut self) -> &mut BasicBlock {
        &mut self.blocks[self.current.0]
    }

    fn set_current(&mut self, block: BlockId) {
        self.current = block;
    }

    fn push_inst(&mut self, inst: MirInst) {
        self.current_mut().insts.push(inst);
    }

    fn lower_stmts(&mut self, body: &[TypedStmt]) {
        for stmt in body {
            self.lower_stmt(stmt);
        }
    }

    fn ensure_open_block(&mut self) {
        if !matches!(self.current().terminator, MirTerminator::Unreachable) {
            let next = self.new_block();
            self.set_current(next);
        }
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        self.ensure_open_block();
        match &stmt.kind {
            TypedStmtKind::Let {
                binding,
                name,
                ty,
                value,
                ..
            } => {
                let local = self.new_local(name, ty.clone(), MirLocalKind::UserLocal);
                self.binding_locals.insert(*binding, local);
                let src = self.lower_expr(value);
                self.push_inst(MirInst::Copy {
                    dst: local,
                    src,
                    span: stmt.span,
                });
            }
            TypedStmtKind::Assign { binding, value } => {
                let dst = self.binding_locals[binding];
                let src = self.lower_expr(value);
                self.push_inst(MirInst::Copy {
                    dst,
                    src,
                    span: stmt.span,
                });
            }
            TypedStmtKind::Print(expr) => {
                let value = self.lower_expr(expr);
                let dst = self.new_temp(Type::Unit);
                self.push_inst(MirInst::BuiltinCall {
                    dst,
                    builtin: Builtin::Print,
                    args: vec![value],
                    span: stmt.span,
                });
            }
            TypedStmtKind::Expr(expr) => {
                let _ = self.lower_expr(expr);
            }
            TypedStmtKind::Return(expr) => {
                let value = expr.as_ref().map(|expr| self.lower_expr(expr));
                self.current_mut().terminator = MirTerminator::Return(value);
            }
            TypedStmtKind::If {
                condition,
                then_body,
                elif_branches,
                else_body,
            } => {
                self.lower_if(condition, then_body, elif_branches, else_body.as_deref());
            }
            TypedStmtKind::While { condition, body } => self.lower_while(condition, body),
            TypedStmtKind::For {
                binding,
                name,
                item_ty,
                iter,
                body,
            } => self.lower_for(*binding, name, item_ty.clone(), iter, body),
            TypedStmtKind::Break => {
                if let Some((break_bb, _)) = self.loop_stack.last().copied() {
                    self.current_mut().terminator = MirTerminator::Goto(break_bb);
                }
            }
            TypedStmtKind::Continue => {
                if let Some((_, continue_bb)) = self.loop_stack.last().copied() {
                    self.current_mut().terminator = MirTerminator::Goto(continue_bb);
                }
            }
        }
    }

    fn lower_if(
        &mut self,
        condition: &TypedExpr,
        then_body: &[TypedStmt],
        elif_branches: &[(TypedExpr, Vec<TypedStmt>)],
        else_body: Option<&[TypedStmt]>,
    ) {
        let then_bb = self.new_block();
        let else_bb = self.new_block();
        let join_bb = self.new_block();
        let cond = self.lower_expr(condition);
        self.current_mut().terminator = MirTerminator::Branch {
            cond,
            then_bb,
            else_bb,
        };

        self.set_current(then_bb);
        self.lower_stmts(then_body);
        if matches!(self.current().terminator, MirTerminator::Unreachable) {
            self.current_mut().terminator = MirTerminator::Goto(join_bb);
        }

        self.set_current(else_bb);
        if let Some((elif_cond, elif_body)) = elif_branches.first() {
            self.lower_if(elif_cond, elif_body, &elif_branches[1..], else_body);
        } else if let Some(body) = else_body {
            self.lower_stmts(body);
            if matches!(self.current().terminator, MirTerminator::Unreachable) {
                self.current_mut().terminator = MirTerminator::Goto(join_bb);
            }
        } else {
            self.current_mut().terminator = MirTerminator::Goto(join_bb);
        }

        self.set_current(join_bb);
    }

    fn lower_while(&mut self, condition: &TypedExpr, body: &[TypedStmt]) {
        let cond_bb = self.new_block();
        let body_bb = self.new_block();
        let exit_bb = self.new_block();
        self.current_mut().terminator = MirTerminator::Goto(cond_bb);

        self.set_current(cond_bb);
        let cond = self.lower_expr(condition);
        self.current_mut().terminator = MirTerminator::Branch {
            cond,
            then_bb: body_bb,
            else_bb: exit_bb,
        };

        self.set_current(body_bb);
        self.loop_stack.push((exit_bb, cond_bb));
        self.lower_stmts(body);
        self.loop_stack.pop();
        if matches!(self.current().terminator, MirTerminator::Unreachable) {
            self.current_mut().terminator = MirTerminator::Goto(cond_bb);
        }

        self.set_current(exit_bb);
    }

    fn lower_for(
        &mut self,
        binding: BindingId,
        name: &str,
        item_ty: Type,
        iter: &TypedExpr,
        body: &[TypedStmt],
    ) {
        let iter_local =
            self.new_local(&format!("{name}_iter"), iter.ty.clone(), MirLocalKind::Temp);
        let index_local =
            self.new_local(&format!("{name}_index"), Type::Integer, MirLocalKind::Temp);
        let len_local = self.new_local(&format!("{name}_len"), Type::Integer, MirLocalKind::Temp);
        let item_local = self.new_local(name, item_ty, MirLocalKind::UserLocal);
        self.binding_locals.insert(binding, item_local);

        let iter_value = self.lower_expr(iter);
        self.push_inst(MirInst::Copy {
            dst: iter_local,
            src: iter_value,
            span: iter.span,
        });
        self.push_inst(MirInst::ConstInt {
            dst: index_local,
            value: 0,
            span: iter.span,
        });
        self.push_inst(MirInst::BuiltinCall {
            dst: len_local,
            builtin: Builtin::Len,
            args: vec![iter_local],
            span: iter.span,
        });

        let cond_bb = self.new_block();
        let body_bb = self.new_block();
        let exit_bb = self.new_block();
        self.current_mut().terminator = MirTerminator::Goto(cond_bb);

        self.set_current(cond_bb);
        let cond_local = self.new_temp(Type::Bool);
        self.push_inst(MirInst::BinOp {
            dst: cond_local,
            op: BinOp::Lt,
            left: index_local,
            right: len_local,
            span: iter.span,
        });
        self.current_mut().terminator = MirTerminator::Branch {
            cond: cond_local,
            then_bb: body_bb,
            else_bb: exit_bb,
        };

        self.set_current(body_bb);
        self.push_inst(MirInst::Index {
            dst: item_local,
            target: iter_local,
            index: index_local,
            span: iter.span,
        });
        self.loop_stack.push((exit_bb, cond_bb));
        self.lower_stmts(body);
        self.loop_stack.pop();
        if matches!(self.current().terminator, MirTerminator::Unreachable) {
            let one = self.new_temp(Type::Integer);
            let next = self.new_temp(Type::Integer);
            self.push_inst(MirInst::ConstInt {
                dst: one,
                value: 1,
                span: iter.span,
            });
            self.push_inst(MirInst::BinOp {
                dst: next,
                op: BinOp::Add,
                left: index_local,
                right: one,
                span: iter.span,
            });
            self.push_inst(MirInst::Copy {
                dst: index_local,
                src: next,
                span: iter.span,
            });
            self.current_mut().terminator = MirTerminator::Goto(cond_bb);
        }

        self.set_current(exit_bb);
    }

    fn lower_expr(&mut self, expr: &TypedExpr) -> LocalId {
        match &expr.kind {
            TypedExprKind::String(value) => {
                let dst = self.new_temp(expr.ty.clone());
                self.push_inst(MirInst::ConstString {
                    dst,
                    value: value.clone(),
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::Integer(value) => {
                let dst = self.new_temp(expr.ty.clone());
                self.push_inst(MirInst::ConstInt {
                    dst,
                    value: *value,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::Bool(value) => {
                let dst = self.new_temp(expr.ty.clone());
                self.push_inst(MirInst::ConstBool {
                    dst,
                    value: *value,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::Array(items) => {
                let items = items
                    .iter()
                    .map(|item| self.lower_expr(item))
                    .collect::<Vec<_>>();
                let dst = self.new_temp(expr.ty.clone());
                self.push_inst(MirInst::Array {
                    dst,
                    items,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::Binding(binding) => self.binding_locals[binding],
            TypedExprKind::UserCall { callee, args } => {
                let dst = self.new_temp(expr.ty.clone());
                let args = args
                    .iter()
                    .map(|arg| self.lower_expr(arg))
                    .collect::<Vec<_>>();
                self.push_inst(MirInst::UserCall {
                    dst,
                    callee: *callee,
                    args,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::BuiltinCall { builtin, args } => {
                let dst = self.new_temp(expr.ty.clone());
                let args = args
                    .iter()
                    .map(|arg| self.lower_expr(arg))
                    .collect::<Vec<_>>();
                self.push_inst(MirInst::BuiltinCall {
                    dst,
                    builtin: *builtin,
                    args,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::Index { target, index } => {
                let dst = self.new_temp(expr.ty.clone());
                let target = self.lower_expr(target);
                let index = self.lower_expr(index);
                self.push_inst(MirInst::Index {
                    dst,
                    target,
                    index,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::BinOp { op, left, right } => {
                let dst = self.new_temp(expr.ty.clone());
                let left = self.lower_expr(left);
                let right = self.lower_expr(right);
                self.push_inst(MirInst::BinOp {
                    dst,
                    op: op.clone(),
                    left,
                    right,
                    span: expr.span,
                });
                dst
            }
            TypedExprKind::UnaryOp { op, expr: inner } => {
                let dst = self.new_temp(expr.ty.clone());
                let src = self.lower_expr(inner);
                self.push_inst(MirInst::UnaryOp {
                    dst,
                    op: op.clone(),
                    src,
                    span: expr.span,
                });
                dst
            }
        }
    }
}
