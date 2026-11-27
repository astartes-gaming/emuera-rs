use super::{DtCell, DtError, EmDataTable};
use std::borrow::Cow;
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Or, And, Eq, Ne, Lt, Le, Gt, Ge, Add, Sub, Mul, Div, Rem,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Op(Op), Not, Is, Like, In, Null, Bool(bool), Int(i128), Float(f64),
    Str(String), Name(String), Left, Right, Comma,
}

fn expression(message: impl Into<String>) -> DtError {
    DtError::Expression(message.into())
}

fn tokenize(input: &str) -> Result<Vec<Token>, DtError> {
    let mut chars = input.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(ch) = chars.next() {
        let token = match ch {
            ch if ch.is_whitespace() => continue,
            '(' => Token::Left,
            ')' => Token::Right,
            ',' => Token::Comma,
            '=' => Token::Op(Op::Eq),
            '!' if chars.next_if_eq(&'=').is_some() => Token::Op(Op::Ne),
            '<' if chars.next_if_eq(&'=').is_some() => Token::Op(Op::Le),
            '<' if chars.next_if_eq(&'>').is_some() => Token::Op(Op::Ne),
            '<' => Token::Op(Op::Lt),
            '>' if chars.next_if_eq(&'=').is_some() => Token::Op(Op::Ge),
            '>' => Token::Op(Op::Gt),
            '+' => Token::Op(Op::Add),
            '-' => Token::Op(Op::Sub),
            '*' => Token::Op(Op::Mul),
            '/' => Token::Op(Op::Div),
            '%' => Token::Op(Op::Rem),
            '\'' => {
                let mut value = String::new();
                loop {
                    match chars.next() {
                        Some('\'') if chars.next_if_eq(&'\'').is_some() => value.push('\''),
                        Some('\'') => break,
                        Some(ch) => value.push(ch),
                        None => return Err(expression("unterminated string literal")),
                    }
                }
                Token::Str(value)
            }
            '[' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some(']') => break,
                        Some('\\') => match chars.next() {
                            Some(ch @ (']' | '\\')) => name.push(ch),
                            _ => return Err(expression("invalid bracketed identifier escape")),
                        },
                        Some(ch) => name.push(ch),
                        None => return Err(expression("unterminated bracketed identifier")),
                    }
                }
                Token::Name(name)
            }
            ch if ch.is_ascii_digit() || (ch == '.' && chars.peek().is_some_and(char::is_ascii_digit)) => {
                let mut value = String::from(ch);
                while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                    value.push(digit);
                }
                if ch != '.' && chars.next_if_eq(&'.').is_some() {
                    value.push('.');
                    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                        value.push(digit);
                    }
                }
                if let Some(exp) = chars.next_if(|ch| matches!(ch, 'e' | 'E')) {
                    value.push(exp);
                    if let Some(sign) = chars.next_if(|ch| matches!(ch, '+' | '-')) {
                        value.push(sign);
                    }
                    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                        value.push(digit);
                    }
                }
                if let Ok(value) = value.parse() {
                    Token::Int(value)
                } else {
                    let value = value.parse::<f64>().ok().filter(|value| value.is_finite())
                        .ok_or_else(|| expression("invalid numeric literal"))?;
                    Token::Float(value)
                }
            }
            ch if ch.is_alphabetic() || ch == '_' => {
                let mut name = String::from(ch);
                while let Some(ch) = chars.next_if(|ch| ch.is_alphanumeric() || *ch == '_') {
                    name.push(ch);
                }
                match name.to_ascii_uppercase().as_str() {
                    "OR" => Token::Op(Op::Or),
                    "AND" => Token::Op(Op::And),
                    "NOT" => Token::Not,
                    "IS" => Token::Is,
                    "LIKE" => Token::Like,
                    "IN" => Token::In,
                    "NULL" => Token::Null,
                    "TRUE" => Token::Bool(true),
                    "FALSE" => Token::Bool(false),
                    _ => Token::Name(name),
                }
            }
            _ => return Err(expression(format!("unexpected character {ch:?}"))),
        };
        tokens.push(token);
    }
    Ok(tokens)
}

#[derive(Debug, Clone, Copy)]
enum Value<'a> {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(&'a str),
}

impl<'a> From<&'a DtCell> for Value<'a> {
    fn from(cell: &'a DtCell) -> Value<'a> {
        match cell {
            DtCell::Null => Value::Null,
            DtCell::Int(value) => Value::Int(i128::from(*value)),
            DtCell::Str(value) => Value::Str(value),
        }
    }
}

impl Value<'_> {
    fn truth(self) -> Result<Option<bool>, DtError> {
        match self {
            Self::Bool(value) => Ok(Some(value)),
            Self::Null => Ok(None),
            _ => Err(expression("expected a boolean expression")),
        }
    }

    fn compare(self, other: Self, case_sensitive: bool) -> Result<Option<Ordering>, DtError> {
        Ok(match (self, other) {
            (Self::Null, _) | (_, Self::Null) => None,
            (Self::Bool(left), Self::Bool(right)) => Some(left.cmp(&right)),
            (Self::Str(left), Self::Str(right)) => Some(compare_strings(left, right, case_sensitive)),
            (Self::Int(left), Self::Int(right)) => Some(left.cmp(&right)),
            (Self::Float(left), Self::Float(right)) => left.partial_cmp(&right),
            (Self::Float(left), Self::Int(right)) => left.partial_cmp(&(right as f64)),
            (Self::Int(left), Self::Float(right)) => (left as f64).partial_cmp(&right),
            _ => return Err(expression("incompatible comparison operands")),
        })
    }
}

#[derive(Debug)]
enum Expr {
    Null, Bool(bool), Int(i128), Float(f64), Str(String), Column(usize),
    Not(Box<Self>), Sign(bool, Box<Self>),
    Binary(Op, Box<Self>, Box<Self>),
    IsNull(bool, Box<Self>),
    Like(bool, Box<Self>, Box<Self>),
    In(bool, Box<Self>, Vec<Self>),
}

struct Parser<'a> {
    table: &'a EmDataTable,
    tokens: std::iter::Peekable<std::vec::IntoIter<Token>>,
}

impl Parser<'_> {
    fn take(&mut self, token: Token) -> bool {
        self.tokens.next_if_eq(&token).is_some()
    }

    fn expect(&mut self, token: Token) -> Result<(), DtError> {
        if self.tokens.peek() == Some(&token) {
            self.tokens.next();
            Ok(())
        } else {
            Err(expression(format!("expected {token:?}")))
        }
    }

    fn parse_or(&mut self) -> Result<Expr, DtError> {
        self.binary(Self::parse_and, &[Op::Or])
    }

    fn parse_and(&mut self) -> Result<Expr, DtError> {
        self.binary(Self::parse_not, &[Op::And])
    }

    fn parse_not(&mut self) -> Result<Expr, DtError> {
        if self.take(Token::Not) {
            Ok(Expr::Not(Box::new(self.parse_not()?)))
        } else {
            self.parse_comparison()
        }
    }

    fn parse_comparison(&mut self) -> Result<Expr, DtError> {
        let lhs = self.parse_add()?;
        if let Some(op) = self.take_op(&[Op::Eq, Op::Ne, Op::Lt, Op::Le, Op::Gt, Op::Ge]) {
            return Ok(Expr::Binary(op, Box::new(lhs), Box::new(self.parse_add()?)));
        }
        if self.take(Token::Is) {
            let invert = self.take(Token::Not);
            self.expect(Token::Null)?;
            return Ok(Expr::IsNull(invert, Box::new(lhs)));
        }
        let invert = self.take(Token::Not);
        if self.take(Token::Like) {
            return Ok(Expr::Like(invert, Box::new(lhs), Box::new(self.parse_add()?)));
        }
        if self.take(Token::In) {
            self.expect(Token::Left)?;
            let mut list = vec![self.parse_or()?];
            while self.take(Token::Comma) {
                list.push(self.parse_or()?);
            }
            self.expect(Token::Right)?;
            return Ok(Expr::In(invert, Box::new(lhs), list));
        }
        if invert {
            return Err(expression("expected LIKE or IN after NOT"));
        }
        Ok(lhs)
    }

    fn take_op(&mut self, operators: &[Op]) -> Option<Op> {
        match self.tokens.next_if(|token| matches!(token, Token::Op(op) if operators.contains(op))) {
            Some(Token::Op(op)) => Some(op),
            _ => None,
        }
    }

    fn binary(&mut self, operand: fn(&mut Self) -> Result<Expr, DtError>, operators: &[Op]) -> Result<Expr, DtError> {
        let mut lhs = operand(self)?;
        while let Some(op) = self.take_op(operators) {
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(operand(self)?));
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, DtError> {
        self.binary(Self::parse_multiply, &[Op::Add, Op::Sub])
    }

    fn parse_multiply(&mut self) -> Result<Expr, DtError> {
        self.binary(Self::parse_unary, &[Op::Mul, Op::Div, Op::Rem])
    }

    fn parse_unary(&mut self) -> Result<Expr, DtError> {
        if let Some(op) = self.take_op(&[Op::Add, Op::Sub]) {
            return Ok(Expr::Sign(op == Op::Sub, Box::new(self.parse_unary()?)));
        }
        match self.tokens.next() {
            Some(Token::Null) => Ok(Expr::Null),
            Some(Token::Bool(value)) => Ok(Expr::Bool(value)),
            Some(Token::Int(value)) => Ok(Expr::Int(value)),
            Some(Token::Float(value)) => Ok(Expr::Float(value)),
            Some(Token::Str(value)) => Ok(Expr::Str(value)),
            Some(Token::Name(name)) => Ok(Expr::Column(self.table.column_index(&name)?)),
            Some(Token::Left) => {
                let expr = self.parse_or()?;
                self.expect(Token::Right)?;
                Ok(expr)
            }
            _ => Err(expression("expected a filter operand")),
        }
    }
}

impl Expr {
    fn eval<'a>(&'a self, row: &'a [DtCell], case_sensitive: bool) -> Result<Value<'a>, DtError> {
        let eval = |node: &'a Self| node.eval(row, case_sensitive);
        Ok(match self {
            Self::Null => Value::Null,
            Self::Bool(value) => Value::Bool(*value),
            Self::Int(value) => Value::Int(*value),
            Self::Float(value) => Value::Float(*value),
            Self::Str(value) => Value::Str(value),
            Self::Column(index) => Value::from(&row[*index]),
            Self::Not(node) => from_truth(eval(node)?.truth()?.map(|value| !value)),
            Self::IsNull(invert, node) => Value::Bool(matches!(eval(node)?, Value::Null) ^ invert),
            Self::Sign(negative, node) => match eval(node)? {
                Value::Null => Value::Null,
                Value::Int(value) if *negative => Value::Int(value.checked_neg().ok_or_else(numeric_error)?),
                Value::Float(value) if *negative => Value::Float(-value),
                value @ (Value::Int(_) | Value::Float(_)) => value,
                _ => return Err(expression("expected a numeric operand")),
            },
            Self::Binary(Op::And | Op::Or, left, right) => {
                let absorbing = matches!(self, Self::Binary(Op::Or, ..));
                let left = eval(left)?.truth()?;
                if left == Some(absorbing) {
                    return Ok(Value::Bool(absorbing));
                }
                let right = eval(right)?.truth()?;
                if right == Some(absorbing) {
                    return Ok(Value::Bool(absorbing));
                }
                from_truth(left.zip(right).map(|_| !absorbing))
            }
            Self::Binary(op, left, right) => {
                let (left, right) = (eval(left)?, eval(right)?);
                match op {
                    Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                        from_truth(left.compare(right, case_sensitive)?.map(|order| match op {
                            Op::Eq => order.is_eq(),
                            Op::Ne => order.is_ne(),
                            Op::Lt => order.is_lt(),
                            Op::Le => order.is_le(),
                            Op::Gt => order.is_gt(),
                            Op::Ge => order.is_ge(),
                            _ => unreachable!(),
                        }))
                    }
                    _ => arithmetic(*op, left, right)?,
                }
            }
            Self::Like(invert, value, pattern) => match (eval(value)?, eval(pattern)?) {
                (Value::Null, _) | (_, Value::Null) => Value::Null,
                (Value::Str(value), Value::Str(pattern)) => {
                    Value::Bool(like(value, pattern, case_sensitive) ^ invert)
                }
                _ => return Err(expression("LIKE expects string operands")),
            },
            Self::In(invert, value, list) => {
                let value = eval(value)?;
                if matches!(value, Value::Null) {
                    return Ok(Value::Null);
                }
                let mut result = Some(false);
                for item in list {
                    match value.compare(eval(item)?, case_sensitive)? {
                        Some(Ordering::Equal) => return Ok(Value::Bool(!invert)),
                        None => result = None,
                        _ => {}
                    }
                }
                from_truth(result.map(|value| value ^ invert))
            }
        })
    }
}

fn from_truth(value: Option<bool>) -> Value<'static> {
    value.map_or(Value::Null, Value::Bool)
}

fn numeric_error() -> DtError {
    expression("invalid arithmetic result")
}

fn arithmetic<'a>(op: Op, left: Value<'a>, right: Value<'a>) -> Result<Value<'a>, DtError> {
    match (left, right) {
        (Value::Null, _) | (_, Value::Null) => return Ok(Value::Null),
        (Value::Int(left), Value::Int(right)) if op != Op::Div => {
            let value = match op {
                Op::Add => left.checked_add(right),
                Op::Sub => left.checked_sub(right),
                Op::Mul => left.checked_mul(right),
                Op::Rem => left.checked_rem(right),
                _ => unreachable!(),
            };
            return value.map(Value::Int).ok_or_else(numeric_error);
        }
        _ => {}
    }
    let number = |value| match value {
        Value::Int(value) => Ok(value as f64),
        Value::Float(value) => Ok(value),
        _ => Err(expression("expected numeric operands")),
    };
    let (left, right) = (number(left)?, number(right)?);
    let value = match op {
        Op::Add => left + right,
        Op::Sub => left - right,
        Op::Mul => left * right,
        Op::Div => left / right,
        Op::Rem => left % right,
        _ => unreachable!(),
    };
    if value.is_finite() { Ok(Value::Float(value)) } else { Err(numeric_error()) }
}

fn folded(value: &str, case_sensitive: bool) -> Cow<'_, str> {
    if case_sensitive { Cow::Borrowed(value) } else { Cow::Owned(value.to_lowercase()) }
}

fn compare_strings(left: &str, right: &str, case_sensitive: bool) -> Ordering {
    folded(left, case_sensitive).cmp(&folded(right, case_sensitive))
}

pub(super) fn compare_cells(left: &DtCell, right: &DtCell, case_sensitive: bool) -> Ordering {
    match (left, right) {
        (DtCell::Null, DtCell::Null) => Ordering::Equal,
        (DtCell::Null, _) | (DtCell::Int(_), DtCell::Str(_)) => Ordering::Less,
        (_, DtCell::Null) | (DtCell::Str(_), DtCell::Int(_)) => Ordering::Greater,
        (DtCell::Int(left), DtCell::Int(right)) => left.cmp(right),
        (DtCell::Str(left), DtCell::Str(right)) => compare_strings(left, right, case_sensitive),
    }
}

fn like(value: &str, pattern: &str, case_sensitive: bool) -> bool {
    let value: Vec<_> = folded(value, case_sensitive).chars().collect();
    let pattern = folded(pattern, case_sensitive);
    let mut rest = pattern.as_ref();
    let mut parts = Vec::new();
    while let Some(ch) = rest.chars().next() {
        if let Some(tail) = rest.strip_prefix("[%]") {
            parts.push(Some('%'));
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("[*]") {
            parts.push(Some('*'));
            rest = tail;
        } else {
            parts.push(if matches!(ch, '%' | '*') { None } else { Some(ch) });
            rest = &rest[ch.len_utf8()..];
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut fallback = None;
    while i < value.len() {
        match parts.get(j) {
            Some(Some(ch)) if *ch == value[i] => {
                i += 1;
                j += 1;
            }
            Some(None) => {
                j += 1;
                fallback = Some((i, j));
            }
            _ => match fallback {
                Some((start, after_wildcard)) => {
                    i = start + 1;
                    j = after_wildcard;
                    fallback = Some((i, j));
                }
                None => return false,
            },
        }
    }
    parts[j..].iter().all(Option::is_none)
}

fn parse_sort(table: &EmDataTable, input: &str) -> Result<Vec<(usize, bool)>, DtError> {
    let mut parser = Parser { table, tokens: tokenize(input)?.into_iter().peekable() };
    let mut sort = Vec::new();
    if parser.tokens.peek().is_none() {
        return Ok(sort);
    }
    loop {
        let Some(Token::Name(name)) = parser.tokens.next() else {
            return Err(expression("expected a sort column"));
        };
        let index = table.column_index(&name)?;
        let desc = match parser.tokens.peek() {
            Some(Token::Name(direction)) if direction.eq_ignore_ascii_case("DESC") => {
                parser.tokens.next();
                true
            }
            Some(Token::Name(direction)) if direction.eq_ignore_ascii_case("ASC") => {
                parser.tokens.next();
                false
            }
            _ => false,
        };
        sort.push((index, desc));
        if parser.tokens.peek().is_none() {
            return Ok(sort);
        }
        parser.expect(Token::Comma)?;
    }
}

pub(super) fn select(table: &EmDataTable, filter: &str, sort: &str) -> Result<Vec<i64>, DtError> {
    let mut parser = Parser { table, tokens: tokenize(filter)?.into_iter().peekable() };
    let filter = if parser.tokens.peek().is_none() { Expr::Bool(true) } else { parser.parse_or()? };
    if parser.tokens.next().is_some() {
        return Err(expression("unexpected token after filter"));
    }
    let sort = parse_sort(table, sort)?;
    let mut selected = Vec::new();
    for row in &table.rows {
        if filter.eval(row, table.case_sensitive)?.truth()? == Some(true) {
            selected.push(row);
        }
    }
    selected.sort_by(|left, right| {
        sort.iter().map(|&(index, desc)| {
            let order = compare_cells(&left[index], &right[index], table.case_sensitive);
            if desc { order.reverse() } else { order }
        }).find(|order| order.is_ne()).unwrap_or(Ordering::Equal)
    });
    selected.into_iter().map(|row| match row.first() {
        Some(DtCell::Int(id)) => Ok(*id),
        _ => Err(DtError::MissingCell("id".to_owned())),
    }).collect()
}

