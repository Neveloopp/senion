use std::rc::Rc;

use crate::ast::*;
use crate::bytecode::{BinCode, Const, FunctionProto, Instr, Op, Pat, ProgramImage, UnCode};
use crate::diag::{Diagnostic, PResult, Pos, SourceMap};

/// Compile a fully loaded program. `keep_last_value` is used by the REPL so the
/// final expression can be printed.
pub fn compile_program(
    program: &Program,
    sources: SourceMap,
    keep_last_value: bool,
) -> PResult<ProgramImage> {
    let mut compiler = Compiler {
        protos: Vec::new(),
        temp_counter: 0,
    };
    let mut ctx = FnCtx::default();
    if keep_last_value {
        compiler.block_value(&mut ctx, &program.stmts)?;
    } else {
        compiler.block_stmt(&mut ctx, &program.stmts)?;
        let pos = program
            .stmts
            .first()
            .map(|s| s.pos)
            .unwrap_or(Pos { file: 0, line: 1 });
        ctx.emit(Op::Lit(Const::Nil), pos);
    }
    let pos = program
        .stmts
        .first()
        .map(|s| s.pos)
        .unwrap_or(Pos { file: 0, line: 1 });
    ctx.emit(Op::Return, pos);
    let root = compiler.protos.len();
    let has_closures = ctx
        .code
        .iter()
        .any(|instr| matches!(instr.op, Op::MakeClosure(_)));
    compiler.protos.push(Rc::new(FunctionProto {
        name: "<script>".into(),
        params: Vec::new(),
        required: 0,
        variadic: false,
        code: ctx.code,
        has_closures,
        pos,
    }));
    Ok(ProgramImage {
        sources,
        protos: compiler.protos,
        root,
    })
}

/// Compile one function body. Shared by the REPL's incremental compiler and
/// the normal front end.
pub fn compile_entry(
    body: &[Stmt],
    sources: SourceMap,
    keep_last_value: bool,
) -> PResult<ProgramImage> {
    let program = Program {
        stmts: body.to_vec(),
    };
    compile_program(&program, sources, keep_last_value)
}

#[derive(Default)]
struct FnCtx {
    code: Vec<Instr>,
    loops: Vec<LoopCtx>,
    /// While compiling the left side of `??`, field and index reads tolerate
    /// missing values so `map.optional ?? default` works as documented.
    safe_access: bool,
}

impl FnCtx {
    fn emit(&mut self, op: Op, pos: Pos) -> usize {
        let index = self.code.len();
        self.code.push(Instr {
            op,
            pos,
            cache: std::cell::Cell::new(crate::value::NO_CACHE),
            cache2: std::cell::Cell::new(crate::value::NO_CACHE),
            cache3: std::cell::Cell::new(crate::value::NO_CACHE),
            cache4: std::cell::Cell::new(crate::value::NO_CACHE),
        });
        index
    }

    fn patch(&mut self, index: usize, target: usize) {
        match &mut self.code[index].op {
            Op::Jump(a) | Op::JumpIfFalse(a) | Op::JumpIfNotNil(a) | Op::IterNext(a) => *a = target,
            Op::TryPat(_, a) => *a = target,
            _ => panic!("attempt to patch a non-jump instruction"),
        }
    }

    fn here(&self) -> usize {
        self.code.len()
    }
}

struct LoopCtx {
    continue_target: usize,
    scope: LoopScope,
    break_patches: Vec<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopScope {
    None,
    /// One fresh environment per iteration so closures capture that value.
    PerIteration,
    /// One environment around the whole loop: no per-iteration allocation,
    /// while the loop variable still does not leak into the outer scope.
    PerLoop,
}

struct Compiler {
    protos: Vec<Rc<FunctionProto>>,
    temp_counter: usize,
}

impl Compiler {
    fn fresh_temp(&mut self, hint: &str) -> String {
        let n = self.temp_counter;
        self.temp_counter += 1;
        format!("%{hint}{n}")
    }

    fn block_stmt(&mut self, ctx: &mut FnCtx, stmts: &[Stmt]) -> PResult<()> {
        for stmt in stmts {
            self.stmt(ctx, stmt, false)?;
        }
        Ok(())
    }

    /// Compile a block that should leave one value on the stack.
    fn block_value(&mut self, ctx: &mut FnCtx, stmts: &[Stmt]) -> PResult<()> {
        let Some((last, rest)) = stmts.split_last() else {
            let pos = Pos { file: 0, line: 1 };
            ctx.emit(Op::Lit(Const::Nil), pos);
            return Ok(());
        };
        for stmt in rest {
            self.stmt(ctx, stmt, false)?;
        }
        self.stmt(ctx, last, true)?;
        Ok(())
    }

    fn stmt(&mut self, ctx: &mut FnCtx, stmt: &Stmt, want_value: bool) -> PResult<()> {
        match &stmt.kind {
            StmtKind::Fn { name, params, body } => {
                let idx = self.compile_function(name, params, body, stmt.pos)?;
                ctx.emit(Op::MakeClosure(idx), stmt.pos);
                ctx.emit(Op::Define(Rc::from(name.as_str())), stmt.pos);
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), stmt.pos);
                }
            }
            StmtKind::Define { target, value } => {
                self.expr(ctx, value)?;
                ctx.emit(Op::BindPat(to_pat(target)), stmt.pos);
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), stmt.pos);
                }
            }
            StmtKind::Assign { target, op, value } => {
                self.assign(ctx, target, *op, value)?;
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), stmt.pos);
                }
            }
            StmtKind::Expr(expr) => {
                if want_value {
                    self.expr(ctx, expr)?;
                } else {
                    self.expr_stmt(ctx, expr)?;
                }
            }
            StmtKind::While { cond, body } => {
                self.while_loop(ctx, cond, body, stmt.pos)?;
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), stmt.pos);
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                self.for_loop(ctx, pattern, iter, body, stmt.pos)?;
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), stmt.pos);
                }
            }
            StmtKind::Return(value) => {
                // `return` never falls through, so it can always use the
                // fused forms even when the enclosing block wanted a value.
                let mut fused = false;
                if let Some(value) = value {
                    match &value.kind {
                        ExprKind::Ident(name) => {
                            ctx.emit(Op::ReturnName(Rc::from(name.as_str())), stmt.pos);
                            fused = true;
                        }
                        ExprKind::Binary { op, lhs, rhs } => {
                            if let Some(code) = BinCode::from_ast(*op) {
                                self.expr(ctx, lhs)?;
                                self.expr(ctx, rhs)?;
                                ctx.emit(Op::ReturnBinary(code), stmt.pos);
                                fused = true;
                            }
                        }
                        ExprKind::Lit(lit) => {
                            ctx.emit(Op::ReturnConst(to_const(lit)), stmt.pos);
                            fused = true;
                        }
                        _ => {}
                    }
                }
                if !fused {
                    if let Some(value) = value {
                        self.expr(ctx, value)?;
                    } else {
                        ctx.emit(Op::Lit(Const::Nil), stmt.pos);
                    }
                    ctx.emit(Op::Return, stmt.pos);
                }
            }
            StmtKind::Break => {
                let pos = stmt.pos;
                let loop_ctx = ctx.loops.last_mut().ok_or_else(|| {
                    Diagnostic::error("`break` can only be used inside a loop", pos)
                })?;
                if loop_ctx.scope == LoopScope::PerIteration {
                    ctx.emit(Op::ExitScope, pos);
                }
                let jump = ctx.emit(Op::Jump(0), pos);
                // Re-borrow, since emitting above borrowed ctx mutably.
                ctx.loops.last_mut().unwrap().break_patches.push(jump);
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), pos);
                }
            }
            StmtKind::Continue => {
                let pos = stmt.pos;
                let (target, scoped) = {
                    let loop_ctx = ctx.loops.last().ok_or_else(|| {
                        Diagnostic::error("`continue` can only be used inside a loop", pos)
                    })?;
                    (loop_ctx.continue_target, loop_ctx.scope)
                };
                if scoped == LoopScope::PerIteration {
                    ctx.emit(Op::ExitScope, pos);
                }
                ctx.emit(Op::Jump(target), pos);
                if want_value {
                    ctx.emit(Op::Lit(Const::Nil), pos);
                }
            }
            StmtKind::Export(inner) => {
                self.stmt(ctx, inner, want_value)?;
            }
            StmtKind::Use { path, .. } => {
                return Err(Diagnostic::error(
                    format!("module `{path}` was not loaded before compilation"),
                    stmt.pos,
                ))
            }
        }
        Ok(())
    }

    fn while_loop(&mut self, ctx: &mut FnCtx, cond: &Expr, body: &[Stmt], pos: Pos) -> PResult<()> {
        let start = ctx.here();
        self.expr(ctx, cond)?;
        let exit = ctx.emit(Op::JumpIfFalse(0), pos);
        ctx.loops.push(LoopCtx {
            continue_target: start,
            scope: LoopScope::None,
            break_patches: Vec::new(),
        });
        let result = self.block_stmt(ctx, body);
        let loop_ctx = ctx.loops.pop().unwrap();
        result?;
        ctx.emit(Op::Jump(start), pos);
        let end = ctx.here();
        ctx.patch(exit, end);
        for patch in loop_ctx.break_patches {
            ctx.patch(patch, end);
        }
        Ok(())
    }

    fn for_loop(
        &mut self,
        ctx: &mut FnCtx,
        pattern: &Pattern,
        iter: &Expr,
        body: &[Stmt],
        pos: Pos,
    ) -> PResult<()> {
        self.expr(ctx, iter)?;
        ctx.emit(Op::IterInit, pos);
        // Per-iteration environments are only required when the body creates
        // a closure. Otherwise one scope around the whole loop preserves name
        // visibility without allocating an Rc<RefCell<Env>> per item.
        let scope = if stmts_have_closure(body) {
            LoopScope::PerIteration
        } else {
            LoopScope::PerLoop
        };
        if scope == LoopScope::PerLoop {
            ctx.emit(Op::EnterScope, pos);
        }
        let start = ctx.here();
        let exhausted = ctx.emit(Op::IterNext(0), pos);
        if scope == LoopScope::PerIteration {
            ctx.emit(Op::EnterScope, pos);
        }
        ctx.emit(Op::BindPat(to_pat(pattern)), pos);
        ctx.loops.push(LoopCtx {
            continue_target: start,
            scope,
            break_patches: Vec::new(),
        });
        let result = self.block_stmt(ctx, body);
        let loop_ctx = ctx.loops.pop().unwrap();
        result?;
        if scope == LoopScope::PerIteration {
            ctx.emit(Op::ExitScope, pos);
        }
        ctx.emit(Op::Jump(start), pos);
        let cleanup = ctx.here();
        ctx.patch(exhausted, cleanup);
        if scope == LoopScope::PerLoop {
            ctx.emit(Op::ExitScope, pos);
        }
        ctx.emit(Op::Pop, pos); // iterator
        for patch in loop_ctx.break_patches {
            ctx.patch(patch, cleanup);
        }
        Ok(())
    }

    fn assign(
        &mut self,
        ctx: &mut FnCtx,
        target: &Expr,
        op: AssignOp,
        value: &Expr,
    ) -> PResult<()> {
        match &target.kind {
            ExprKind::Ident(name) => match op {
                AssignOp::Set => {
                    self.expr(ctx, value)?;
                    ctx.emit(Op::Set(name.clone()), target.pos);
                }
                other => {
                    let code = bin_code(other, target.pos)?;
                    if let ExprKind::Lit(lit) = &value.kind {
                        ctx.emit(
                            Op::SetBinaryConst(Rc::from(name.as_str()), code, to_const(lit)),
                            target.pos,
                        );
                    } else if let ExprKind::Ident(rhs) = &value.kind {
                        ctx.emit(
                            Op::SetBinaryVar(Rc::from(name.as_str()), Rc::from(rhs.as_str()), code),
                            target.pos,
                        );
                    } else {
                        ctx.emit(Op::Get(name.clone()), target.pos);
                        self.expr(ctx, value)?;
                        ctx.emit(Op::Binary(code), target.pos);
                        ctx.emit(Op::Set(name.clone()), target.pos);
                    }
                }
            },
            ExprKind::Index { obj, index } => {
                let obj_t = self.fresh_temp("obj");
                let idx_t = self.fresh_temp("idx");
                self.expr(ctx, obj)?;
                ctx.emit(Op::Define(Rc::from(obj_t.as_str())), target.pos);
                self.expr(ctx, index)?;
                ctx.emit(Op::Define(Rc::from(idx_t.as_str())), target.pos);
                if op == AssignOp::Set {
                    ctx.emit(Op::Get(obj_t), target.pos);
                    ctx.emit(Op::Get(idx_t), target.pos);
                    self.expr(ctx, value)?;
                    ctx.emit(Op::SetIndex, target.pos);
                } else {
                    let val_t = self.fresh_temp("val");
                    ctx.emit(Op::Get(obj_t.clone()), target.pos);
                    ctx.emit(Op::Get(idx_t.clone()), target.pos);
                    ctx.emit(Op::Index, target.pos);
                    self.expr(ctx, value)?;
                    ctx.emit(Op::Binary(bin_code(op, target.pos)?), target.pos);
                    ctx.emit(Op::Define(Rc::from(val_t.as_str())), target.pos);
                    ctx.emit(Op::Get(obj_t), target.pos);
                    ctx.emit(Op::Get(idx_t), target.pos);
                    ctx.emit(Op::Get(val_t), target.pos);
                    ctx.emit(Op::SetIndex, target.pos);
                }
            }
            ExprKind::Field { obj, name } => {
                let obj_t = self.fresh_temp("obj");
                self.expr(ctx, obj)?;
                ctx.emit(Op::Define(Rc::from(obj_t.as_str())), target.pos);
                if op == AssignOp::Set {
                    ctx.emit(Op::Get(obj_t), target.pos);
                    self.expr(ctx, value)?;
                    ctx.emit(Op::SetField(name.clone()), target.pos);
                } else {
                    let val_t = self.fresh_temp("val");
                    ctx.emit(Op::Get(obj_t.clone()), target.pos);
                    ctx.emit(Op::Field(name.clone()), target.pos);
                    self.expr(ctx, value)?;
                    ctx.emit(Op::Binary(bin_code(op, target.pos)?), target.pos);
                    ctx.emit(Op::Define(Rc::from(val_t.as_str())), target.pos);
                    ctx.emit(Op::Get(obj_t), target.pos);
                    ctx.emit(Op::Get(val_t), target.pos);
                    ctx.emit(Op::SetField(name.clone()), target.pos);
                }
            }
            _ => return Err(Diagnostic::error("invalid assignment target", target.pos)),
        }
        Ok(())
    }

    /// Compile an expression whose result is discarded. Conditional
    /// expressions compile their branches as statements so they do not build
    /// and immediately pop a nil value on every path.
    fn expr_stmt(&mut self, ctx: &mut FnCtx, expr: &Expr) -> PResult<()> {
        match &expr.kind {
            ExprKind::When {
                branches,
                otherwise,
            } => {
                if otherwise.is_none() && branches.len() == 1 {
                    let branch = &branches[0];
                    if let ExprKind::Binary { op, lhs, rhs } = &branch.cond.kind {
                        if let (ExprKind::Ident(cond_name), ExprKind::Lit(lit)) =
                            (&lhs.kind, &rhs.kind)
                        {
                            if let Some(code) = BinCode::from_ast(*op) {
                                if let [stmt] = branch.body.as_slice() {
                                    if let StmtKind::Return(Some(value)) = &stmt.kind {
                                        if let ExprKind::Ident(ret_name) = &value.kind {
                                            let ret = if ret_name == cond_name {
                                                None
                                            } else {
                                                Some(Rc::from(ret_name.as_str()))
                                            };
                                            ctx.emit(
                                                Op::ReturnIfBinaryConst(
                                                    Rc::from(cond_name.as_str()),
                                                    code,
                                                    to_const(lit),
                                                    ret,
                                                ),
                                                branch.cond.pos,
                                            );
                                            return Ok(());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let mut end_jumps = Vec::new();
                for (index, branch) in branches.iter().enumerate() {
                    self.expr(ctx, &branch.cond)?;
                    let next = ctx.emit(Op::JumpIfFalse(0), branch.cond.pos);
                    self.block_stmt(ctx, &branch.body)?;
                    let last = index + 1 == branches.len();
                    if !last || otherwise.is_some() {
                        end_jumps.push(ctx.emit(Op::Jump(0), branch.cond.pos));
                    }
                    let here = ctx.here();
                    ctx.patch(next, here);
                }
                if let Some(otherwise) = otherwise {
                    self.block_stmt(ctx, otherwise)?;
                }
                let end = ctx.here();
                for jump in end_jumps {
                    ctx.patch(jump, end);
                }
            }
            _ => {
                self.expr(ctx, expr)?;
                ctx.emit(Op::Pop, expr.pos);
            }
        }
        Ok(())
    }

    fn expr(&mut self, ctx: &mut FnCtx, expr: &Expr) -> PResult<()> {
        match &expr.kind {
            ExprKind::Lit(lit) => {
                ctx.emit(Op::Lit(to_const(lit)), expr.pos);
            }
            ExprKind::Interp(parts) => {
                if parts.is_empty() {
                    ctx.emit(Op::Lit(Const::Text(String::new())), expr.pos);
                    return Ok(());
                }
                for (i, part) in parts.iter().enumerate() {
                    match part {
                        InterpPart::Text(text) => {
                            ctx.emit(Op::Lit(Const::Text(text.clone())), expr.pos);
                        }
                        InterpPart::Expr(e) => {
                            self.expr(ctx, e)?;
                            ctx.emit(Op::ToText, e.pos);
                        }
                    }
                    if i > 0 {
                        ctx.emit(Op::Binary(BinCode::Add), expr.pos);
                    }
                }
            }
            ExprKind::List(items) => {
                for item in items {
                    self.expr(ctx, item)?;
                }
                ctx.emit(Op::MakeList(items.len()), expr.pos);
            }
            ExprKind::Map(entries) => {
                let keys = entries.iter().map(|(k, _)| k.clone()).collect();
                for (_, value) in entries {
                    self.expr(ctx, value)?;
                }
                ctx.emit(Op::MakeMap(keys), expr.pos);
            }
            ExprKind::Ident(name) => {
                ctx.emit(Op::Get(name.clone()), expr.pos);
            }
            ExprKind::Lambda { params, body } => {
                let idx = self.compile_function("<lambda>", params, body, expr.pos)?;
                ctx.emit(Op::MakeClosure(idx), expr.pos);
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Ident(name) = &callee.kind {
                    if let [arg] = args.as_slice() {
                        if let ExprKind::Binary { op, lhs, rhs } = &arg.kind {
                            if let (ExprKind::Ident(arg_name), ExprKind::Lit(lit)) =
                                (&lhs.kind, &rhs.kind)
                            {
                                if let Some(code) = BinCode::from_ast(*op) {
                                    ctx.emit(
                                        Op::CallNameBinaryConstArg(
                                            Rc::from(name.as_str()),
                                            Rc::from(arg_name.as_str()),
                                            code,
                                            to_const(lit),
                                        ),
                                        expr.pos,
                                    );
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
                self.expr(ctx, callee)?;
                for arg in args {
                    self.expr(ctx, arg)?;
                }
                ctx.emit(Op::Call(args.len()), expr.pos);
            }
            ExprKind::OptionalCall { callee, args } => {
                // `m.f?.()` is optional also when the key/index is absent, not
                // only when it exists with a nil value. As with `??`, compile
                // the callee chain in safe-access mode; arguments stay lazy.
                let previous = ctx.safe_access;
                ctx.safe_access = true;
                let callee_result = self.expr(ctx, callee);
                ctx.safe_access = previous;
                callee_result?;
                let call_jump = ctx.emit(Op::JumpIfNotNil(0), expr.pos);
                // Callee is nil: the arguments are not evaluated and the
                // whole expression is nil.
                ctx.emit(Op::Lit(Const::Nil), expr.pos);
                let end_jump = ctx.emit(Op::Jump(0), expr.pos);
                let call_at = ctx.code.len();
                ctx.patch(call_jump, call_at);
                for arg in args {
                    self.expr(ctx, arg)?;
                }
                ctx.emit(Op::Call(args.len()), expr.pos);
                let end = ctx.code.len();
                ctx.patch(end_jump, end);
            }
            ExprKind::Index { obj, index } => {
                self.expr(ctx, obj)?;
                self.expr(ctx, index)?;
                ctx.emit(
                    if ctx.safe_access {
                        Op::IndexOpt
                    } else {
                        Op::Index
                    },
                    expr.pos,
                );
            }
            ExprKind::Field { obj, name } => {
                self.expr(ctx, obj)?;
                ctx.emit(
                    if ctx.safe_access {
                        Op::FieldOpt(name.clone())
                    } else {
                        Op::Field(name.clone())
                    },
                    expr.pos,
                );
            }
            ExprKind::OptionalIndex { obj, index } => {
                self.expr(ctx, obj)?;
                self.expr(ctx, index)?;
                ctx.emit(Op::IndexOpt, expr.pos);
            }
            ExprKind::OptionalField { obj, name } => {
                self.expr(ctx, obj)?;
                ctx.emit(Op::FieldOpt(name.clone()), expr.pos);
            }
            ExprKind::Unary { op, expr: inner } => {
                self.expr(ctx, inner)?;
                ctx.emit(
                    Op::Unary(match op {
                        UnOp::Neg => UnCode::Neg,
                        UnOp::Not => UnCode::Not,
                        UnOp::BitNot => UnCode::BitNot,
                    }),
                    expr.pos,
                );
            }
            ExprKind::Binary { op, lhs, rhs } => match op {
                BinOp::And | BinOp::Or => {
                    self.short_circuit(ctx, *op, lhs, rhs, expr.pos)?;
                }
                BinOp::Coalesce => {
                    let previous = ctx.safe_access;
                    ctx.safe_access = true;
                    let lhs_result = self.expr(ctx, lhs);
                    ctx.safe_access = previous;
                    lhs_result?;
                    let done = ctx.emit(Op::JumpIfNotNil(0), expr.pos);
                    self.expr(ctx, rhs)?;
                    let end = ctx.here();
                    ctx.patch(done, end);
                }
                other => {
                    let code = BinCode::from_ast(*other).ok_or_else(|| {
                        Diagnostic::error("unsupported binary operator", expr.pos)
                    })?;
                    match (&lhs.kind, &rhs.kind) {
                        (ExprKind::Ident(name), ExprKind::Lit(lit)) => {
                            ctx.emit(
                                Op::GetBinaryConst(Rc::from(name.as_str()), code, to_const(lit)),
                                expr.pos,
                            );
                        }
                        (ExprKind::Ident(left), ExprKind::Ident(right)) => {
                            ctx.emit(
                                Op::GetBinaryVar(
                                    Rc::from(left.as_str()),
                                    Rc::from(right.as_str()),
                                    code,
                                ),
                                expr.pos,
                            );
                        }
                        (_, ExprKind::Lit(lit)) => {
                            self.expr(ctx, lhs)?;
                            ctx.emit(Op::BinaryConst(code, to_const(lit)), expr.pos);
                        }
                        _ => {
                            self.expr(ctx, lhs)?;
                            self.expr(ctx, rhs)?;
                            ctx.emit(Op::Binary(code), expr.pos);
                        }
                    }
                }
            },
            ExprKind::When {
                branches,
                otherwise,
            } => {
                let mut end_jumps = Vec::new();
                for branch in branches {
                    self.expr(ctx, &branch.cond)?;
                    let next = ctx.emit(Op::JumpIfFalse(0), branch.cond.pos);
                    self.block_value(ctx, &branch.body)?;
                    end_jumps.push(ctx.emit(Op::Jump(0), branch.cond.pos));
                    let here = ctx.here();
                    ctx.patch(next, here);
                }
                if let Some(otherwise) = otherwise {
                    self.block_value(ctx, otherwise)?;
                } else {
                    ctx.emit(Op::Lit(Const::Nil), expr.pos);
                }
                let end = ctx.here();
                for jump in end_jumps {
                    ctx.patch(jump, end);
                }
            }
            ExprKind::Match {
                subject,
                cases,
                otherwise,
            } => {
                let temp = self.fresh_temp("match");
                self.expr(ctx, subject)?;
                ctx.emit(Op::Define(Rc::from(temp.as_str())), expr.pos);
                let mut end_jumps = Vec::new();
                for case in cases {
                    ctx.emit(Op::Get(temp.clone()), case.pattern.pos);
                    let fail = ctx.emit(Op::TryPat(to_pat(&case.pattern), 0), case.pattern.pos);
                    let mut nexts = vec![fail];
                    if let Some(guard) = &case.guard {
                        self.expr(ctx, guard)?;
                        nexts.push(ctx.emit(Op::JumpIfFalse(0), guard.pos));
                    }
                    self.block_value(ctx, &case.body)?;
                    end_jumps.push(ctx.emit(Op::Jump(0), case.pattern.pos));
                    let here = ctx.here();
                    for next in nexts {
                        ctx.patch(next, here);
                    }
                }
                if let Some(otherwise) = otherwise {
                    self.block_value(ctx, otherwise)?;
                } else {
                    ctx.emit(Op::Fail("no match case matched the value".into()), expr.pos);
                }
                let end = ctx.here();
                for jump in end_jumps {
                    ctx.patch(jump, end);
                }
            }
        }
        Ok(())
    }

    fn short_circuit(
        &mut self,
        ctx: &mut FnCtx,
        op: BinOp,
        lhs: &Expr,
        rhs: &Expr,
        pos: Pos,
    ) -> PResult<()> {
        match op {
            BinOp::And => {
                self.expr(ctx, lhs)?;
                let false_jump = ctx.emit(Op::JumpIfFalse(0), pos);
                self.expr(ctx, rhs)?;
                let rhs_false = ctx.emit(Op::JumpIfFalse(0), pos);
                ctx.emit(Op::Lit(Const::Bool(true)), pos);
                let end_jump = ctx.emit(Op::Jump(0), pos);
                let false_at = ctx.here();
                ctx.patch(false_jump, false_at);
                ctx.patch(rhs_false, false_at);
                ctx.emit(Op::Lit(Const::Bool(false)), pos);
                let end = ctx.here();
                ctx.patch(end_jump, end);
            }
            BinOp::Or => {
                self.expr(ctx, lhs)?;
                let lhs_false = ctx.emit(Op::JumpIfFalse(0), pos);
                ctx.emit(Op::Lit(Const::Bool(true)), pos);
                let true_end = ctx.emit(Op::Jump(0), pos);
                let rhs_at = ctx.here();
                ctx.patch(lhs_false, rhs_at);
                self.expr(ctx, rhs)?;
                let rhs_false = ctx.emit(Op::JumpIfFalse(0), pos);
                ctx.emit(Op::Lit(Const::Bool(true)), pos);
                let rhs_true_end = ctx.emit(Op::Jump(0), pos);
                let false_at = ctx.here();
                ctx.patch(rhs_false, false_at);
                ctx.emit(Op::Lit(Const::Bool(false)), pos);
                let end = ctx.here();
                ctx.patch(true_end, end);
                ctx.patch(rhs_true_end, end);
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn compile_function(
        &mut self,
        name: &str,
        params: &[Param],
        body: &[Stmt],
        pos: Pos,
    ) -> PResult<usize> {
        let variadic = params.last().map(|p| p.variadic).unwrap_or(false);
        let fixed = if variadic {
            params.len().saturating_sub(1)
        } else {
            params.len()
        };
        let required = params
            .iter()
            .take(fixed)
            .position(|p| p.default.is_some())
            .unwrap_or(fixed);
        let mut ctx = FnCtx::default();
        for (i, param) in params.iter().take(fixed).enumerate() {
            if let Some(default) = &param.default {
                ctx.emit(Op::HasArg(i), pos);
                ctx.emit(Op::Unary(UnCode::Not), pos);
                let missing = ctx.emit(Op::JumpIfFalse(0), pos);
                self.expr(&mut ctx, default)?;
                ctx.emit(Op::Define(Rc::from(param.name.as_str())), pos);
                let after = ctx.here();
                ctx.patch(missing, after);
            }
        }
        self.block_value(&mut ctx, body)?;
        ctx.emit(Op::Return, pos);
        let index = self.protos.len();
        let has_closures = ctx
            .code
            .iter()
            .any(|instr| matches!(instr.op, Op::MakeClosure(_)));
        self.protos.push(Rc::new(FunctionProto {
            name: name.to_string(),
            params: params.iter().map(|p| Rc::from(p.name.as_str())).collect(),
            required,
            variadic,
            code: ctx.code,
            has_closures,
            pos,
        }));
        Ok(index)
    }
}

fn to_const(lit: &Lit) -> Const {
    match lit {
        Lit::Nil => Const::Nil,
        Lit::Bool(b) => Const::Bool(*b),
        Lit::Int(n) => Const::Int(*n),
        Lit::BigInt(n) => Const::BigInt(n.clone()),
        Lit::Float(f) => Const::Float(*f),
        Lit::Text(s) => Const::Text(s.clone()),
    }
}

/// Whether a loop body can create a closure. Only those bodies need a fresh
/// environment per iteration; this syntactic check keeps ordinary `for` loops
/// allocation-free without changing their variable visibility.
fn stmts_have_closure(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|stmt| match &stmt.kind {
        StmtKind::Fn { .. } => true,
        StmtKind::Define { value, .. } => expr_has_closure(value),
        StmtKind::Assign { target, value, .. } => {
            expr_has_closure(target) || expr_has_closure(value)
        }
        StmtKind::Expr(expr) => expr_has_closure(expr),
        StmtKind::While { cond, body, .. } => expr_has_closure(cond) || stmts_have_closure(body),
        StmtKind::For { iter, body, .. } => expr_has_closure(iter) || stmts_have_closure(body),
        StmtKind::Return(value) => value.as_ref().is_some_and(expr_has_closure),
        StmtKind::Export(inner) => stmts_have_closure(std::slice::from_ref(inner.as_ref())),
        StmtKind::Break | StmtKind::Continue | StmtKind::Use { .. } => false,
    })
}

fn expr_has_closure(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Lambda { .. } => true,
        ExprKind::Interp(parts) => parts.iter().any(|part| match part {
            InterpPart::Text(_) => false,
            InterpPart::Expr(expr) => expr_has_closure(expr),
        }),
        ExprKind::List(items) => items.iter().any(expr_has_closure),
        ExprKind::Map(entries) => entries.iter().any(|(_, value)| expr_has_closure(value)),
        ExprKind::Call { callee, args } | ExprKind::OptionalCall { callee, args } => {
            expr_has_closure(callee) || args.iter().any(expr_has_closure)
        }
        ExprKind::Index { obj, index } | ExprKind::OptionalIndex { obj, index } => {
            expr_has_closure(obj) || expr_has_closure(index)
        }
        ExprKind::Field { obj, .. } | ExprKind::OptionalField { obj, .. } => expr_has_closure(obj),
        ExprKind::Unary { expr, .. } => expr_has_closure(expr),
        ExprKind::Binary { lhs, rhs, .. } => expr_has_closure(lhs) || expr_has_closure(rhs),
        ExprKind::When {
            branches,
            otherwise,
        } => {
            branches
                .iter()
                .any(|branch| expr_has_closure(&branch.cond) || stmts_have_closure(&branch.body))
                || otherwise
                    .as_ref()
                    .is_some_and(|body| stmts_have_closure(body))
        }
        ExprKind::Match {
            subject,
            cases,
            otherwise,
        } => {
            expr_has_closure(subject)
                || cases.iter().any(|case| {
                    case.guard.as_ref().is_some_and(expr_has_closure)
                        || stmts_have_closure(&case.body)
                })
                || otherwise
                    .as_ref()
                    .is_some_and(|body| stmts_have_closure(body))
        }
        ExprKind::Lit(_) | ExprKind::Ident(_) => false,
    }
}

fn to_pat(pattern: &Pattern) -> Pat {
    match &pattern.kind {
        PatternKind::Wildcard => Pat::Wildcard,
        PatternKind::Bind(name) => Pat::Bind(name.clone()),
        PatternKind::Lit(lit) => Pat::Lit(to_const(lit)),
        PatternKind::List { items, rest } => Pat::List {
            items: items.iter().map(to_pat).collect(),
            rest: rest.as_ref().map(|p| Box::new(to_pat(p))),
        },
        PatternKind::Map { entries } => Pat::Map {
            entries: entries
                .iter()
                .map(|(key, pattern)| (key.clone(), to_pat(pattern)))
                .collect(),
        },
    }
}

fn bin_code(op: AssignOp, pos: Pos) -> PResult<BinCode> {
    Ok(match op {
        AssignOp::Add => BinCode::Add,
        AssignOp::Sub => BinCode::Sub,
        AssignOp::Mul => BinCode::Mul,
        AssignOp::Div => BinCode::Div,
        AssignOp::FloorDiv => BinCode::FloorDiv,
        AssignOp::Mod => BinCode::Mod,
        AssignOp::Pow => BinCode::Pow,
        AssignOp::BitOr => BinCode::BitOr,
        AssignOp::BitXor => BinCode::BitXor,
        AssignOp::BitAnd => BinCode::BitAnd,
        AssignOp::ShiftLeft => BinCode::ShiftLeft,
        AssignOp::ShiftRight => BinCode::ShiftRight,
        AssignOp::Set => {
            return Err(Diagnostic::error(
                "internal compiler error: compound assignment expected",
                pos,
            ))
        }
    })
}
