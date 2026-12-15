use crate::ast::*;
use crate::diag::{Diagnostic, PResult, Pos};
use crate::lexer::{Lexer, RawPart, Token, TokenKind};

pub fn parse(tokens: Vec<Token>, file: u16) -> PResult<Program> {
    Parser::new(tokens, file).program()
}

pub fn parse_expression_source(src: &str, file: u16, line: u32) -> PResult<Expr> {
    let tokens = Lexer::new(src, file, line).tokenize()?;
    Parser::new(tokens, file).single_expression()
}

const MAX_EXPR_DEPTH: usize = 64;

struct Parser {
    tokens: Vec<Token>,
    i: usize,
    file: u16,
    depth: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>, file: u16) -> Parser {
        Parser {
            tokens,
            i: 0,
            file,
            depth: 0,
        }
    }

    fn cur(&self) -> &Token {
        &self.tokens[self.i.min(self.tokens.len() - 1)]
    }

    fn kind(&self) -> &TokenKind {
        &self.cur().kind
    }

    fn pos(&self) -> Pos {
        self.cur().pos
    }

    fn is_eof(&self) -> bool {
        matches!(self.kind(), TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let t = self.cur().clone();
        if self.i + 1 < self.tokens.len() {
            self.i += 1;
        }
        t
    }

    fn at(&self, pred: impl FnOnce(&TokenKind) -> bool) -> bool {
        pred(self.kind())
    }

    fn eat(&mut self, pred: impl FnOnce(&TokenKind) -> bool) -> bool {
        if pred(self.kind()) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.kind(), TokenKind::Newline) {
            self.bump();
        }
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        let message = message.into();
        if self.is_eof() {
            Diagnostic::incomplete(format!("{message} (reached end of input)"), self.pos())
        } else {
            Diagnostic::error(message, self.pos())
        }
    }

    fn expect_kind(&mut self, pred: impl FnOnce(&TokenKind) -> bool, what: &str) -> PResult<Token> {
        if pred(self.kind()) {
            Ok(self.bump())
        } else {
            Err(self.error(format!("expected {what}, found {}", self.kind().describe())))
        }
    }

    fn expect_ident(&mut self, what: &str) -> PResult<(String, Pos)> {
        let pos = self.pos();
        if let TokenKind::Ident(name) = self.kind() {
            let name = name.clone();
            self.bump();
            Ok((name, pos))
        } else {
            Err(self.error(format!("expected {what}, found {}", self.kind().describe())))
        }
    }

    /// Field names after `.` may be keywords, so `web.match(...)` and
    /// `record.type` work without quoting.
    fn expect_field_name(&mut self, what: &str) -> PResult<(String, Pos)> {
        let pos = self.pos();
        let name = match self.kind() {
            TokenKind::Ident(name) => name.clone(),
            TokenKind::Fn => "fn".into(),
            TokenKind::Shape => "shape".into(),
            TokenKind::When => "when".into(),
            TokenKind::Elsewhen => "elsewhen".into(),
            TokenKind::Otherwise => "otherwise".into(),
            TokenKind::Then => "then".into(),
            TokenKind::End => "end".into(),
            TokenKind::While => "while".into(),
            TokenKind::Do => "do".into(),
            TokenKind::For => "for".into(),
            TokenKind::In => "in".into(),
            TokenKind::Match => "match".into(),
            TokenKind::Case => "case".into(),
            TokenKind::Return => "return".into(),
            TokenKind::Break => "break".into(),
            TokenKind::Continue => "continue".into(),
            TokenKind::Use => "use".into(),
            TokenKind::True => "true".into(),
            TokenKind::False => "false".into(),
            TokenKind::Nil => "nil".into(),
            TokenKind::And => "and".into(),
            TokenKind::Or => "or".into(),
            TokenKind::Not => "not".into(),
            other => return Err(self.error(format!("expected {what}, found {}", other.describe()))),
        };
        self.bump();
        Ok((name, pos))
    }

    fn expect_end(&mut self, opener: &str) -> PResult<()> {
        self.skip_newlines();
        self.expect_kind(
            |k| matches!(k, TokenKind::End),
            &format!("`end` to close {opener}"),
        )?;
        Ok(())
    }

    fn program(mut self) -> PResult<Program> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !self.is_eof() {
            stmts.push(self.stmt()?);
            self.statement_end()?;
        }
        Ok(Program { stmts })
    }

    /// Statements must be separated by a new line or `;`. This catches
    /// accidental command-style calls such as `echo "hi"`, which are not part
    /// of the language: every call uses parentheses.
    fn statement_end(&mut self) -> PResult<()> {
        match self.kind() {
            TokenKind::Newline => {
                self.skip_newlines();
                Ok(())
            }
            TokenKind::Semi => {
                while matches!(self.kind(), TokenKind::Semi | TokenKind::Newline) {
                    self.bump();
                }
                Ok(())
            }
            TokenKind::Eof
            | TokenKind::End
            | TokenKind::Elsewhen
            | TokenKind::Otherwise
            | TokenKind::Case => Ok(()),
            _ => Err(Diagnostic::error(
                format!(
                    "expected a new line or `;` after a statement, found {}",
                    self.kind().describe()
                ),
                self.pos(),
            )
            .with_hint(
                "Senion calls always use parentheses and commas, for example `echo(\"hi\")`",
            )),
        }
    }

    fn single_expression(mut self) -> PResult<Expr> {
        self.skip_newlines();
        if self.is_eof() {
            return Err(self.error("expected an expression"));
        }
        let expr = self.expr()?;
        self.skip_newlines();
        if !self.is_eof() {
            return Err(self.error(format!(
                "unexpected {} after interpolation expression",
                self.kind().describe()
            )));
        }
        Ok(expr)
    }

    // ------------------------------------------------------------------
    // Statements
    // ------------------------------------------------------------------

    fn stmt(&mut self) -> PResult<Stmt> {
        self.skip_newlines();
        let pos = self.pos();
        match self.kind() {
            TokenKind::Fn
                if matches!(
                    self.tokens.get(self.i + 1).map(|t| &t.kind),
                    Some(TokenKind::Ident(_))
                ) =>
            {
                self.fn_decl()
            }
            TokenKind::Shape => self.shape_decl(),
            TokenKind::While => self.while_stmt(),
            TokenKind::For => self.for_stmt(),
            TokenKind::Return => self.return_stmt(),
            TokenKind::Break => {
                self.bump();
                Ok(Stmt {
                    kind: StmtKind::Break,
                    pos,
                })
            }
            TokenKind::Continue => {
                self.bump();
                Ok(Stmt {
                    kind: StmtKind::Continue,
                    pos,
                })
            }
            TokenKind::Use => self.use_stmt(),
            TokenKind::Export => self.export_stmt(),
            TokenKind::End => Err(self.error("unexpected `end`; no block is open")),
            TokenKind::Elsewhen => {
                Err(self.error("unexpected `elsewhen`; it must follow a `when` branch"))
            }
            TokenKind::Otherwise => Err(self.error("unexpected `otherwise`")),
            TokenKind::Case => Err(self.error("unexpected `case` outside a `match`")),
            _ => self.expr_stmt(),
        }
    }

    fn expr_stmt(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        let target = self.expr()?;
        if self.at(|k| {
            matches!(
                k,
                TokenKind::Define
                    | TokenKind::Assign
                    | TokenKind::PlusEq
                    | TokenKind::MinusEq
                    | TokenKind::StarEq
                    | TokenKind::SlashEq
                    | TokenKind::SlashSlashEq
                    | TokenKind::PercentEq
                    | TokenKind::StarStarEq
                    | TokenKind::PipeEq
                    | TokenKind::CaretEq
                    | TokenKind::AmpEq
                    | TokenKind::ShiftLeftEq
                    | TokenKind::ShiftRightEq
            )
        }) {
            let op_tok = self.bump();
            self.skip_newlines();
            let value = self.expr()?;
            match op_tok.kind {
                TokenKind::Define => {
                    let pattern = expr_to_pattern(target)?;
                    Ok(Stmt {
                        kind: StmtKind::Define {
                            target: pattern,
                            value,
                        },
                        pos,
                    })
                }
                other => {
                    let op = match other {
                        TokenKind::Assign => AssignOp::Set,
                        TokenKind::PlusEq => AssignOp::Add,
                        TokenKind::MinusEq => AssignOp::Sub,
                        TokenKind::StarEq => AssignOp::Mul,
                        TokenKind::SlashEq => AssignOp::Div,
                        TokenKind::SlashSlashEq => AssignOp::FloorDiv,
                        TokenKind::PercentEq => AssignOp::Mod,
                        TokenKind::StarStarEq => AssignOp::Pow,
                        TokenKind::PipeEq => AssignOp::BitOr,
                        TokenKind::CaretEq => AssignOp::BitXor,
                        TokenKind::AmpEq => AssignOp::BitAnd,
                        TokenKind::ShiftLeftEq => AssignOp::ShiftLeft,
                        TokenKind::ShiftRightEq => AssignOp::ShiftRight,
                        _ => unreachable!(),
                    };
                    if !matches!(
                        target.kind,
                        ExprKind::Ident(_) | ExprKind::Index { .. } | ExprKind::Field { .. }
                    ) {
                        return Err(Diagnostic::error(
                            "the left side of an assignment must be a name, an index, or a field",
                            target.pos,
                        ));
                    }
                    Ok(Stmt {
                        kind: StmtKind::Assign { target, op, value },
                        pos,
                    })
                }
            }
        } else {
            Ok(Stmt {
                kind: StmtKind::Expr(target),
                pos,
            })
        }
    }

    fn fn_decl(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump(); // fn
        let (name, _) = self.expect_ident("a function name")?;
        let params = self.params()?;
        // A line break is allowed before the arrow shorthand.
        let save = self.i;
        self.skip_newlines();
        if self.eat(|k| matches!(k, TokenKind::Arrow)) {
            self.skip_newlines();
            let value = self.expr()?;
            return Ok(Stmt {
                kind: StmtKind::Fn {
                    name,
                    params,
                    body: vec![Stmt {
                        kind: StmtKind::Expr(value.clone()),
                        pos: value.pos,
                    }],
                },
                pos,
            });
        }
        self.i = save;
        let body = self.block(false, false)?;
        self.expect_end("function")?;
        Ok(Stmt {
            kind: StmtKind::Fn { name, params, body },
            pos,
        })
    }

    fn shape_decl(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump(); // shape
        let (name, _) = self.expect_ident("a shape name")?;
        self.expect_kind(|k| matches!(k, TokenKind::LParen), "`(` after shape name")?;
        let mut fields = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::RParen)) {
                break;
            }
            let (field, field_pos) = self.expect_ident("a field name")?;
            if fields.iter().any(|f| f == &field) {
                return Err(Diagnostic::error(
                    format!("duplicate field `{field}` in shape `{name}`"),
                    field_pos,
                ));
            }
            fields.push(field);
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Comma)) {
                continue;
            }
            self.expect_kind(|k| matches!(k, TokenKind::RParen), "`)` after shape fields")?;
            break;
        }
        let map_entries = fields
            .iter()
            .map(|f| (f.clone(), Expr::new(ExprKind::Ident(f.clone()), pos)))
            .collect();
        let body_expr = Expr::new(ExprKind::Map(map_entries), pos);
        let params = fields
            .iter()
            .map(|f| Param {
                name: f.clone(),
                default: None,
                variadic: false,
            })
            .collect();
        Ok(Stmt {
            kind: StmtKind::Fn {
                name,
                params,
                body: vec![Stmt {
                    kind: StmtKind::Expr(body_expr),
                    pos,
                }],
            },
            pos,
        })
    }

    fn while_stmt(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump(); // while
        self.skip_newlines();
        let cond = self.expr()?;
        self.skip_newlines();
        self.expect_kind(
            |k| matches!(k, TokenKind::Do),
            "`do` after the while condition",
        )?;
        self.skip_newlines();
        let body = self.block(false, false)?;
        self.expect_end("while")?;
        Ok(Stmt {
            kind: StmtKind::While { cond, body },
            pos,
        })
    }

    fn for_stmt(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump(); // for
        let pattern = self.pattern()?;
        self.skip_newlines();
        self.expect_kind(
            |k| matches!(k, TokenKind::In),
            "`in` after the loop pattern",
        )?;
        self.skip_newlines();
        let iter = self.expr()?;
        self.skip_newlines();
        self.expect_kind(
            |k| matches!(k, TokenKind::Do),
            "`do` after the for iterable",
        )?;
        self.skip_newlines();
        let body = self.block(false, false)?;
        self.expect_end("for")?;
        Ok(Stmt {
            kind: StmtKind::For {
                pattern,
                iter,
                body,
            },
            pos,
        })
    }

    fn return_stmt(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump();
        let has_value = !matches!(
            self.kind(),
            TokenKind::Newline
                | TokenKind::Eof
                | TokenKind::End
                | TokenKind::Elsewhen
                | TokenKind::Otherwise
                | TokenKind::Case
        );
        let value = if has_value { Some(self.expr()?) } else { None };
        Ok(Stmt {
            kind: StmtKind::Return(value),
            pos,
        })
    }

    fn export_stmt(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump();
        let inner = if matches!(self.kind(), TokenKind::Fn) {
            self.fn_decl()?
        } else {
            let stmt = self.expr_stmt()?;
            if !matches!(stmt.kind, StmtKind::Define { .. }) {
                return Err(Diagnostic::error(
                    "`export` must be followed by `fn nombre(...)` or `nombre := valor`",
                    pos,
                ));
            }
            stmt
        };
        Ok(Stmt {
            kind: StmtKind::Export(Box::new(inner)),
            pos,
        })
    }

    fn use_stmt(&mut self) -> PResult<Stmt> {
        let pos = self.pos();
        self.bump();
        let path = match self.kind().clone() {
            TokenKind::Ident(name) => {
                self.bump();
                name
            }
            TokenKind::RawText(s) => {
                self.bump();
                s
            }
            TokenKind::Text(parts) => {
                self.bump();
                let mut s = String::new();
                for part in parts {
                    match part {
                        RawPart::Text(t) => s.push_str(&t),
                        RawPart::Expr { .. } => {
                            return Err(Diagnostic::error(
                                "module paths cannot contain interpolation",
                                pos,
                            ))
                        }
                    }
                }
                s
            }
            _ => {
                return Err(self.error(format!(
                    "expected a quoted module path after `use`, found {}",
                    self.kind().describe()
                )))
            }
        };
        if path.is_empty() {
            return Err(Diagnostic::error("module path cannot be empty", pos));
        }
        let alias = match self.kind().clone() {
            TokenKind::Ident(name) if name == "as" => {
                self.bump();
                match self.kind().clone() {
                    TokenKind::Ident(alias) => {
                        self.bump();
                        Some(alias)
                    }
                    _ => {
                        return Err(self.error(format!(
                            "expected a name after `as`, found {}",
                            self.kind().describe()
                        )))
                    }
                }
            }
            _ => None,
        };
        Ok(Stmt {
            kind: StmtKind::Use { path, alias },
            pos,
        })
    }

    /// Parse statements until `end` (always) and optionally `elsewhen`,
    /// `otherwise`, or `case`. Terminators are left in the stream.
    fn block(&mut self, stop_when: bool, stop_case: bool) -> PResult<Vec<Stmt>> {
        let mut stmts = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.kind(), TokenKind::Eof) {
                return Err(self.error("expected `end` before end of input"));
            }
            if matches!(self.kind(), TokenKind::End) {
                break;
            }
            if stop_when && matches!(self.kind(), TokenKind::Elsewhen | TokenKind::Otherwise) {
                break;
            }
            if stop_case && matches!(self.kind(), TokenKind::Case | TokenKind::Otherwise) {
                break;
            }
            stmts.push(self.stmt()?);
            self.statement_end()?;
        }
        Ok(stmts)
    }

    fn params(&mut self) -> PResult<Vec<Param>> {
        self.expect_kind(
            |k| matches!(k, TokenKind::LParen),
            "`(` to start parameters",
        )?;
        let mut params: Vec<Param> = Vec::new();
        let mut seen_optional = false;
        let mut seen_variadic = false;
        loop {
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::RParen)) {
                break;
            }
            if seen_variadic {
                return Err(self.error("no parameters may follow a variadic `...rest` parameter"));
            }
            let variadic = self.eat(|k| matches!(k, TokenKind::Ellipsis));
            let (name, pos) = self.expect_ident("a parameter name")?;
            if params.iter().any(|p| p.name == name) {
                return Err(Diagnostic::error(
                    format!("duplicate parameter `{name}`"),
                    pos,
                ));
            }
            let mut default = None;
            if !variadic && self.eat(|k| matches!(k, TokenKind::Assign)) {
                self.skip_newlines();
                default = Some(self.expr()?);
                seen_optional = true;
            } else if !variadic && seen_optional {
                return Err(Diagnostic::error(
                    format!("required parameter `{name}` cannot follow an optional parameter"),
                    pos,
                ));
            }
            if variadic {
                seen_variadic = true;
            }
            params.push(Param {
                name,
                default,
                variadic,
            });
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Comma)) {
                continue;
            }
            self.expect_kind(|k| matches!(k, TokenKind::RParen), "`)` after parameters")?;
            break;
        }
        Ok(params)
    }

    // ------------------------------------------------------------------
    // Expressions
    // ------------------------------------------------------------------

    fn expr(&mut self) -> PResult<Expr> {
        if self.depth >= MAX_EXPR_DEPTH {
            return Err(Diagnostic::error(
                format!("expression nesting is too deep (limit {MAX_EXPR_DEPTH})"),
                self.pos(),
            ));
        }
        self.depth += 1;
        let result = self.expr_inner();
        self.depth -= 1;
        result
    }

    fn expr_inner(&mut self) -> PResult<Expr> {
        if let Some(lam) = self.try_lambda()? {
            return Ok(lam);
        }
        self.pipe()
    }

    fn try_lambda(&mut self) -> PResult<Option<Expr>> {
        let pos = self.pos();
        if let TokenKind::Ident(name) = self.kind().clone() {
            if matches!(
                self.tokens.get(self.i + 1).map(|t| &t.kind),
                Some(TokenKind::Arrow)
            ) {
                self.bump();
                self.bump();
                self.skip_newlines();
                let params = vec![Param {
                    name,
                    default: None,
                    variadic: false,
                }];
                let body_expr = self.expr()?;
                return Ok(Some(Expr::new(
                    ExprKind::Lambda {
                        params,
                        body: vec![Stmt {
                            kind: StmtKind::Expr(body_expr.clone()),
                            pos: body_expr.pos,
                        }],
                    },
                    pos,
                )));
            }
            return Ok(None);
        }
        if matches!(self.kind(), TokenKind::LParen) && self.paren_then_arrow() {
            let params = self.params()?;
            self.expect_kind(
                |k| matches!(k, TokenKind::Arrow),
                "`->` after lambda parameters",
            )?;
            self.skip_newlines();
            let body_expr = self.expr()?;
            return Ok(Some(Expr::new(
                ExprKind::Lambda {
                    params,
                    body: vec![Stmt {
                        kind: StmtKind::Expr(body_expr.clone()),
                        pos: body_expr.pos,
                    }],
                },
                pos,
            )));
        }
        Ok(None)
    }

    fn paren_then_arrow(&self) -> bool {
        if !matches!(self.kind(), TokenKind::LParen) {
            return false;
        }
        let mut depth = 0i32;
        let mut j = self.i;
        while j < self.tokens.len() {
            match &self.tokens[j].kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return matches!(
                            self.tokens.get(j + 1).map(|t| &t.kind),
                            Some(TokenKind::Arrow)
                        );
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
            j += 1;
        }
        false
    }

    fn pipe(&mut self) -> PResult<Expr> {
        let mut lhs = self.coalesce()?;
        loop {
            let save = self.i;
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Pipe)) {
                self.skip_newlines();
                let rhs = self.coalesce()?;
                let pos = lhs.pos;
                lhs = desugar_pipe(lhs, rhs, pos);
            } else {
                self.i = save;
                break;
            }
        }
        Ok(lhs)
    }

    fn coalesce(&mut self) -> PResult<Expr> {
        let lhs = self.or_expr()?;
        if self.eat(|k| matches!(k, TokenKind::Coalesce)) {
            self.skip_newlines();
            let rhs = self.coalesce()?;
            let pos = lhs.pos;
            Ok(Expr::new(
                ExprKind::Binary {
                    op: BinOp::Coalesce,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            ))
        } else {
            Ok(lhs)
        }
    }

    fn or_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.and_expr()?;
        while self.eat(|k| matches!(k, TokenKind::Or)) {
            self.skip_newlines();
            let rhs = self.and_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op: BinOp::Or,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn and_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.not_expr()?;
        while self.eat(|k| matches!(k, TokenKind::And)) {
            self.skip_newlines();
            let rhs = self.not_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op: BinOp::And,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn not_expr(&mut self) -> PResult<Expr> {
        if self.eat(|k| matches!(k, TokenKind::Not)) {
            let pos = self.pos();
            self.skip_newlines();
            let inner = self.not_expr()?;
            return Ok(Expr::new(
                ExprKind::Unary {
                    op: UnOp::Not,
                    expr: Box::new(inner),
                },
                pos,
            ));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> PResult<Expr> {
        let mut lhs = self.range_expr()?;
        loop {
            let op = match self.kind() {
                TokenKind::EqEq => Some(BinOp::Eq),
                TokenKind::NotEq => Some(BinOp::Ne),
                TokenKind::Lt => Some(BinOp::Lt),
                TokenKind::Le => Some(BinOp::Le),
                TokenKind::Gt => Some(BinOp::Gt),
                TokenKind::Ge => Some(BinOp::Ge),
                TokenKind::In => Some(BinOp::In),
                _ => None,
            };
            let Some(op) = op else { break };
            self.bump();
            self.skip_newlines();
            let rhs = self.range_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn range_expr(&mut self) -> PResult<Expr> {
        let lhs = self.bit_or_expr()?;
        let inclusive = match self.kind() {
            TokenKind::DotDot => Some(false),
            TokenKind::DotDotEq => Some(true),
            _ => None,
        };
        if let Some(inclusive) = inclusive {
            self.bump();
            self.skip_newlines();
            let rhs = self.bit_or_expr()?;
            let pos = lhs.pos;
            return Ok(Expr::new(
                ExprKind::Binary {
                    op: if inclusive {
                        BinOp::RangeInclusive
                    } else {
                        BinOp::Range
                    },
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            ));
        }
        Ok(lhs)
    }

    /// Bitwise OR/XOR/AND and shifts, with the usual precedence
    /// (`|` < `^` < `&` < `<<`/`>>` < additive).
    fn bit_or_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.bit_xor_expr()?;
        while self.eat(|k| matches!(k, TokenKind::PipeOr)) {
            self.skip_newlines();
            let rhs = self.bit_xor_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op: BinOp::BitOr,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn bit_xor_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.bit_and_expr()?;
        while self.eat(|k| matches!(k, TokenKind::Caret)) {
            self.skip_newlines();
            let rhs = self.bit_and_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op: BinOp::BitXor,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn bit_and_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.shift_expr()?;
        while self.eat(|k| matches!(k, TokenKind::Ampersand)) {
            self.skip_newlines();
            let rhs = self.shift_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op: BinOp::BitAnd,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn shift_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.add_expr()?;
        loop {
            let op = match self.kind() {
                TokenKind::ShiftLeft => BinOp::ShiftLeft,
                TokenKind::ShiftRight => BinOp::ShiftRight,
                _ => break,
            };
            self.bump();
            self.skip_newlines();
            let rhs = self.add_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn add_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.mul_expr()?;
        loop {
            let op = match self.kind() {
                TokenKind::Plus => Some(BinOp::Add),
                TokenKind::Minus => Some(BinOp::Sub),
                _ => None,
            };
            let Some(op) = op else { break };
            self.bump();
            self.skip_newlines();
            let rhs = self.mul_expr()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn mul_expr(&mut self) -> PResult<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.kind() {
                TokenKind::Star => Some(BinOp::Mul),
                TokenKind::Slash => Some(BinOp::Div),
                TokenKind::SlashSlash => Some(BinOp::FloorDiv),
                TokenKind::Percent => Some(BinOp::Mod),
                _ => None,
            };
            let Some(op) = op else { break };
            self.bump();
            self.skip_newlines();
            let rhs = self.unary()?;
            let pos = lhs.pos;
            lhs = Expr::new(
                ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            );
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> PResult<Expr> {
        if self.eat(|k| matches!(k, TokenKind::Minus)) {
            let pos = self.pos();
            self.skip_newlines();
            let inner = self.unary()?;
            return Ok(Expr::new(
                ExprKind::Unary {
                    op: UnOp::Neg,
                    expr: Box::new(inner),
                },
                pos,
            ));
        }
        if self.eat(|k| matches!(k, TokenKind::Tilde)) {
            let pos = self.pos();
            self.skip_newlines();
            let inner = self.unary()?;
            return Ok(Expr::new(
                ExprKind::Unary {
                    op: UnOp::BitNot,
                    expr: Box::new(inner),
                },
                pos,
            ));
        }
        if self.eat(|k| matches!(k, TokenKind::Plus)) {
            self.skip_newlines();
            return self.unary();
        }
        self.pow_expr()
    }

    fn pow_expr(&mut self) -> PResult<Expr> {
        let lhs = self.postfix()?;
        if self.eat(|k| matches!(k, TokenKind::StarStar)) {
            self.skip_newlines();
            let rhs = self.unary()?;
            let pos = lhs.pos;
            return Ok(Expr::new(
                ExprKind::Binary {
                    op: BinOp::Pow,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                pos,
            ));
        }
        Ok(lhs)
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let mut expr = self.primary()?;
        loop {
            match self.kind() {
                TokenKind::LParen => {
                    self.bump();
                    let args = self.call_args()?;
                    let pos = expr.pos;
                    expr = Expr::new(
                        ExprKind::Call {
                            callee: Box::new(expr),
                            args,
                        },
                        pos,
                    );
                }
                TokenKind::LBracket => {
                    self.bump();
                    let index = self.expr()?;
                    self.expect_kind(|k| matches!(k, TokenKind::RBracket), "`]` after index")?;
                    let pos = expr.pos;
                    expr = Expr::new(
                        ExprKind::Index {
                            obj: Box::new(expr),
                            index: Box::new(index),
                        },
                        pos,
                    );
                }
                TokenKind::Dot => {
                    self.bump();
                    let (name, _) = self.expect_field_name("a field name after `.`")?;
                    let pos = expr.pos;
                    expr = Expr::new(
                        ExprKind::Field {
                            obj: Box::new(expr),
                            name,
                        },
                        pos,
                    );
                }
                TokenKind::QuestionDot => {
                    self.bump();
                    if self.eat(|k| matches!(k, TokenKind::LBracket)) {
                        let index = self.expr()?;
                        self.expect_kind(|k| matches!(k, TokenKind::RBracket), "`]` after index")?;
                        let pos = expr.pos;
                        expr = Expr::new(
                            ExprKind::OptionalIndex {
                                obj: Box::new(expr),
                                index: Box::new(index),
                            },
                            pos,
                        );
                    } else if self.eat(|k| matches!(k, TokenKind::LParen)) {
                        let args = self.call_args()?;
                        let pos = expr.pos;
                        expr = Expr::new(
                            ExprKind::OptionalCall {
                                callee: Box::new(expr),
                                args,
                            },
                            pos,
                        );
                    } else {
                        let (name, _) = self.expect_field_name("a field name after `?.`")?;
                        let pos = expr.pos;
                        expr = Expr::new(
                            ExprKind::OptionalField {
                                obj: Box::new(expr),
                                name,
                            },
                            pos,
                        );
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    /// Arguments after an already-consumed `(`.
    fn call_args(&mut self) -> PResult<Vec<Expr>> {
        let mut args = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::RParen)) {
                break;
            }
            args.push(self.expr()?);
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Comma)) {
                continue;
            }
            self.expect_kind(
                |k| matches!(k, TokenKind::RParen),
                "`)` after call arguments",
            )?;
            break;
        }
        Ok(args)
    }

    fn primary(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        let kind = self.kind().clone();
        match kind {
            TokenKind::Int(n) => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::Int(n)), pos))
            }
            TokenKind::BigInt(n) => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::BigInt(n)), pos))
            }
            TokenKind::Float(n) => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::Float(n)), pos))
            }
            TokenKind::RawText(s) => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::Text(s)), pos))
            }
            TokenKind::Text(parts) => {
                self.bump();
                self.interpolated(parts, pos)
            }
            TokenKind::True => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::Bool(true)), pos))
            }
            TokenKind::False => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::Bool(false)), pos))
            }
            TokenKind::Nil => {
                self.bump();
                Ok(Expr::new(ExprKind::Lit(Lit::Nil), pos))
            }
            TokenKind::Ident(name) => {
                self.bump();
                Ok(Expr::new(ExprKind::Ident(name), pos))
            }
            TokenKind::LParen => {
                self.bump();
                self.skip_newlines();
                if self.eat(|k| matches!(k, TokenKind::RParen)) {
                    return Err(Diagnostic::error(
                        "empty parentheses are only valid in a lambda",
                        pos,
                    )
                    .with_hint("write `() -> value` for a zero-argument function"));
                }
                let inner = self.expr()?;
                self.skip_newlines();
                self.expect_kind(|k| matches!(k, TokenKind::RParen), "`)`")?;
                Ok(inner)
            }
            TokenKind::LBracket => self.list_literal(),
            TokenKind::LBrace => self.map_literal(),
            TokenKind::When => self.when_expr(),
            TokenKind::Match => self.match_expr(),
            TokenKind::Fn => self.fn_expr(),
            TokenKind::Eof => Err(self.error("expected an expression")),
            other => Err(Diagnostic::error(
                format!("expected an expression, found {}", other.describe()),
                pos,
            )),
        }
    }

    fn interpolated(&mut self, raw: Vec<RawPart>, pos: Pos) -> PResult<Expr> {
        let mut parts = Vec::new();
        for part in raw {
            match part {
                RawPart::Text(t) => {
                    if !t.is_empty() {
                        if let Some(InterpPart::Text(last)) = parts.last_mut() {
                            last.push_str(&t);
                        } else {
                            parts.push(InterpPart::Text(t));
                        }
                    }
                }
                RawPart::Expr { src, line } => {
                    let expr = parse_expression_source(&src, self.file, line)?;
                    parts.push(InterpPart::Expr(expr));
                }
            }
        }
        if parts.is_empty() {
            return Ok(Expr::new(ExprKind::Lit(Lit::Text(String::new())), pos));
        }
        if let Some(InterpPart::Text(t)) = parts.first() {
            if parts.len() == 1 {
                return Ok(Expr::new(ExprKind::Lit(Lit::Text(t.clone())), pos));
            }
        }
        Ok(Expr::new(ExprKind::Interp(parts), pos))
    }

    fn list_literal(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.bump(); // [
        let mut items = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::RBracket)) {
                break;
            }
            items.push(self.expr()?);
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Comma)) {
                continue;
            }
            self.expect_kind(|k| matches!(k, TokenKind::RBracket), "`]` after list items")?;
            break;
        }
        Ok(Expr::new(ExprKind::List(items), pos))
    }

    fn map_literal(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.bump(); // {
        let mut entries = Vec::new();
        loop {
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::RBrace)) {
                break;
            }
            let key = match self.kind().clone() {
                TokenKind::Ident(name) => {
                    self.bump();
                    name
                }
                TokenKind::RawText(s) => {
                    self.bump();
                    s
                }
                TokenKind::Text(parts) => {
                    self.bump();
                    let mut s = String::new();
                    for p in parts {
                        match p {
                            RawPart::Text(t) => s.push_str(&t),
                            RawPart::Expr { .. } => {
                                return Err(Diagnostic::error("map keys must be static text", pos))
                            }
                        }
                    }
                    s
                }
                other => {
                    return Err(Diagnostic::error(
                        format!("expected a map key, found {}", other.describe()),
                        self.pos(),
                    ))
                }
            };
            self.skip_newlines();
            let value = if self.eat(|k| matches!(k, TokenKind::Colon)) {
                self.skip_newlines();
                self.expr()?
            } else {
                Expr::new(ExprKind::Ident(key.clone()), pos)
            };
            entries.push((key, value));
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Comma)) {
                continue;
            }
            self.skip_newlines();
            self.expect_kind(|k| matches!(k, TokenKind::RBrace), "`}` after map entries")?;
            break;
        }
        // Duplicate keys are almost always a bug in a literal.
        for i in 0..entries.len() {
            for j in 0..i {
                if entries[i].0 == entries[j].0 {
                    return Err(Diagnostic::error(
                        format!("duplicate map key `{}`", entries[i].0),
                        pos,
                    ));
                }
            }
        }
        Ok(Expr::new(ExprKind::Map(entries), pos))
    }

    fn when_expr(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.bump(); // when
        self.skip_newlines();
        let mut branches = Vec::new();
        let mut otherwise = None;
        loop {
            if !branches.is_empty() {
                if !self.eat(|k| matches!(k, TokenKind::Elsewhen)) {
                    break;
                }
                self.skip_newlines();
            }
            let cond = self.expr()?;
            self.skip_newlines();
            self.expect_kind(
                |k| matches!(k, TokenKind::Then),
                "`then` after the condition",
            )?;
            self.skip_newlines();
            let body = self.block(true, false)?;
            branches.push(WhenBranch { cond, body });
            self.skip_newlines();
            if self.eat(|k| matches!(k, TokenKind::Otherwise)) {
                self.skip_newlines();
                otherwise = Some(self.block(true, false)?);
                self.skip_newlines();
                break;
            }
            if matches!(self.kind(), TokenKind::End) {
                break;
            }
        }
        self.expect_end("when")?;
        Ok(Expr::new(
            ExprKind::When {
                branches,
                otherwise,
            },
            pos,
        ))
    }

    fn match_expr(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.bump(); // match
        self.skip_newlines();
        let subject = self.expr()?;
        self.skip_newlines();
        let mut cases = Vec::new();
        while self.eat(|k| matches!(k, TokenKind::Case)) {
            self.skip_newlines();
            let pattern = self.pattern()?;
            self.skip_newlines();
            let guard = if self.eat(|k| matches!(k, TokenKind::When)) {
                Some(self.expr()?)
            } else {
                None
            };
            self.skip_newlines();
            self.expect_kind(
                |k| matches!(k, TokenKind::Then),
                "`then` after a match pattern",
            )?;
            self.skip_newlines();
            let body = self.block(false, true)?;
            cases.push(MatchCase {
                pattern,
                guard,
                body,
            });
            self.skip_newlines();
        }
        let otherwise = if self.eat(|k| matches!(k, TokenKind::Otherwise)) {
            self.skip_newlines();
            Some(self.block(false, true)?)
        } else {
            None
        };
        if cases.is_empty() {
            return Err(Diagnostic::error("`match` needs at least one `case`", pos));
        }
        self.expect_end("match")?;
        Ok(Expr::new(
            ExprKind::Match {
                subject: Box::new(subject),
                cases,
                otherwise,
            },
            pos,
        ))
    }

    fn fn_expr(&mut self) -> PResult<Expr> {
        let pos = self.pos();
        self.bump(); // fn
        if let TokenKind::Ident(name) = self.kind().clone() {
            return Err(Diagnostic::error(
                format!("named function `{name}` used where a value is expected"),
                pos,
            )
            .with_hint("assign an arrow lambda instead, e.g. `double := x -> x * 2`"));
        }
        let params = self.params()?;
        self.skip_newlines();
        let body = if self.eat(|k| matches!(k, TokenKind::Arrow)) {
            self.skip_newlines();
            let value = self.expr()?;
            vec![Stmt {
                kind: StmtKind::Expr(value.clone()),
                pos: value.pos,
            }]
        } else {
            let body = self.block(false, false)?;
            self.expect_end("fn")?;
            body
        };
        Ok(Expr::new(ExprKind::Lambda { params, body }, pos))
    }

    // ------------------------------------------------------------------
    // Patterns
    // ------------------------------------------------------------------

    fn pattern(&mut self) -> PResult<Pattern> {
        let pos = self.pos();
        match self.kind().clone() {
            TokenKind::Ident(name) if name == "_" => {
                self.bump();
                Ok(Pattern::new(PatternKind::Wildcard, pos))
            }
            TokenKind::Ident(name) => {
                self.bump();
                Ok(Pattern::new(PatternKind::Bind(name), pos))
            }
            TokenKind::Int(n) => {
                self.bump();
                Ok(Pattern::new(PatternKind::Lit(Lit::Int(n)), pos))
            }
            TokenKind::Float(n) => {
                self.bump();
                Ok(Pattern::new(PatternKind::Lit(Lit::Float(n)), pos))
            }
            TokenKind::RawText(s) => {
                self.bump();
                Ok(Pattern::new(PatternKind::Lit(Lit::Text(s)), pos))
            }
            TokenKind::Text(parts) => {
                self.bump();
                let mut s = String::new();
                for p in parts {
                    match p {
                        RawPart::Text(t) => s.push_str(&t),
                        RawPart::Expr { .. } => {
                            return Err(Diagnostic::error(
                                "patterns cannot contain interpolation",
                                pos,
                            ))
                        }
                    }
                }
                Ok(Pattern::new(PatternKind::Lit(Lit::Text(s)), pos))
            }
            TokenKind::True => {
                self.bump();
                Ok(Pattern::new(PatternKind::Lit(Lit::Bool(true)), pos))
            }
            TokenKind::False => {
                self.bump();
                Ok(Pattern::new(PatternKind::Lit(Lit::Bool(false)), pos))
            }
            TokenKind::Nil => {
                self.bump();
                Ok(Pattern::new(PatternKind::Lit(Lit::Nil), pos))
            }
            TokenKind::LBracket => {
                self.bump();
                let mut items = Vec::new();
                let mut rest = None;
                loop {
                    self.skip_newlines();
                    if self.eat(|k| matches!(k, TokenKind::RBracket)) {
                        break;
                    }
                    if self.eat(|k| matches!(k, TokenKind::Ellipsis)) {
                        if matches!(self.kind(), TokenKind::Ident(_)) {
                            let (name, rpos) = self.expect_ident("a rest pattern name")?;
                            if name == "_" {
                                rest = Some(Box::new(Pattern::new(PatternKind::Wildcard, rpos)));
                            } else {
                                rest = Some(Box::new(Pattern::new(PatternKind::Bind(name), rpos)));
                            }
                        } else {
                            rest = Some(Box::new(Pattern::new(PatternKind::Wildcard, pos)));
                        }
                        self.skip_newlines();
                        self.expect_kind(
                            |k| matches!(k, TokenKind::RBracket),
                            "`]` after rest pattern",
                        )?;
                        break;
                    }
                    items.push(self.pattern()?);
                    self.skip_newlines();
                    if self.eat(|k| matches!(k, TokenKind::Comma)) {
                        continue;
                    }
                    self.expect_kind(
                        |k| matches!(k, TokenKind::RBracket),
                        "`]` after list pattern",
                    )?;
                    break;
                }
                Ok(Pattern::new(PatternKind::List { items, rest }, pos))
            }
            TokenKind::LBrace => {
                self.bump();
                let mut entries = Vec::new();
                loop {
                    self.skip_newlines();
                    if self.eat(|k| matches!(k, TokenKind::RBrace)) {
                        break;
                    }
                    let key = match self.kind().clone() {
                        TokenKind::Ident(name) => {
                            self.bump();
                            name
                        }
                        TokenKind::RawText(s) => {
                            self.bump();
                            s
                        }
                        TokenKind::Text(parts) => {
                            self.bump();
                            let mut s = String::new();
                            for p in parts {
                                match p {
                                    RawPart::Text(t) => s.push_str(&t),
                                    RawPart::Expr { .. } => {
                                        return Err(Diagnostic::error(
                                            "pattern keys must be static text",
                                            pos,
                                        ))
                                    }
                                }
                            }
                            s
                        }
                        other => {
                            return Err(Diagnostic::error(
                                format!("expected a pattern key, found {}", other.describe()),
                                self.pos(),
                            ))
                        }
                    };
                    self.skip_newlines();
                    let pattern = if self.eat(|k| matches!(k, TokenKind::Colon)) {
                        self.skip_newlines();
                        self.pattern()?
                    } else {
                        Pattern::new(PatternKind::Bind(key.clone()), pos)
                    };
                    entries.push((key, pattern));
                    self.skip_newlines();
                    if self.eat(|k| matches!(k, TokenKind::Comma)) {
                        continue;
                    }
                    self.expect_kind(|k| matches!(k, TokenKind::RBrace), "`}` after map pattern")?;
                    break;
                }
                Ok(Pattern::new(PatternKind::Map { entries }, pos))
            }
            other => Err(Diagnostic::error(
                format!("expected a pattern, found {}", other.describe()),
                pos,
            )),
        }
    }
}

fn desugar_pipe(lhs: Expr, rhs: Expr, pos: Pos) -> Expr {
    match rhs.kind {
        ExprKind::Call { callee, mut args } => {
            args.insert(0, lhs);
            Expr::new(ExprKind::Call { callee, args }, pos)
        }
        _ => Expr::new(
            ExprKind::Call {
                callee: Box::new(rhs),
                args: vec![lhs],
            },
            pos,
        ),
    }
}

fn expr_to_pattern(expr: Expr) -> PResult<Pattern> {
    let pos = expr.pos;
    match expr.kind {
        ExprKind::Ident(name) if name == "_" => Ok(Pattern::new(PatternKind::Wildcard, pos)),
        ExprKind::Ident(name) => Ok(Pattern::new(PatternKind::Bind(name), pos)),
        ExprKind::List(items) => {
            let mut patterns: Vec<Pattern> = Vec::new();
            for item in items {
                patterns.push(expr_to_pattern(item)?);
            }
            Ok(Pattern::new(
                PatternKind::List {
                    items: patterns,
                    rest: None,
                },
                pos,
            ))
        }
        ExprKind::Map(entries) => {
            let mut pats = Vec::new();
            for (key, value) in entries {
                pats.push((key, expr_to_pattern(value)?));
            }
            Ok(Pattern::new(PatternKind::Map { entries: pats }, pos))
        }
        other => Err(Diagnostic::error(
            "only names, lists, and maps can be destructured with `:=`",
            pos,
        )
        .with_hint(format!(
            "this expression is {}",
            match other {
                ExprKind::Lit(_) => "a literal",
                ExprKind::Call { .. } => "a call",
                _ => "not a binding pattern",
            }
        ))),
    }
}

#[cfg(test)]
mod depth_tests {
    use super::*;

    #[test]
    fn rejects_deeply_nested_expressions_instead_of_crashing() {
        let source = format!("x := {}1{}", "(".repeat(300), ")".repeat(300));
        let tokens = Lexer::new(&source, 0, 1).tokenize().unwrap();
        let error = parse(tokens, 0).unwrap_err();
        assert!(
            error.message.contains("nesting is too deep"),
            "{}",
            error.message
        );
    }
}
