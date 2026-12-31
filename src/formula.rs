use crate::sheet::{Cells, Pos};

pub fn col(mut n: u32) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return s;
        }
        n = n / 26 - 1;
    }
}
pub fn address(s: &str) -> Option<Pos> {
    let mut n = 0u32;
    let i = s.find(|c: char| !c.is_ascii_uppercase())?;
    if i == 0 || i > 3 {
        return None;
    }
    for b in s[..i].bytes() {
        n = n * 26 + u32::from(b - b'A' + 1)
    }
    let r = s[i..].parse::<u32>().ok()?;
    if n > 16384 || !(1..=1048576).contains(&r) {
        return None;
    }
    Some((n - 1, r - 1))
}

type Calc<T> = Result<T, &'static str>;
struct Evaluator<'a> {
    cells: &'a Cells,
    stack: Vec<Pos>,
    fuel: usize,
}
struct Parser<'a, 'b, 's> {
    src: &'s str,
    eval: &'b mut Evaluator<'a>,
}
pub fn display(cells: &Cells, pos: Pos) -> String {
    let Some(c) = cells.get(&pos) else {
        return String::new();
    };
    if !c.raw.starts_with('=') {
        return c.raw.strip_prefix('\'').unwrap_or(&c.raw).into();
    }
    let mut e = Evaluator {
        cells,
        stack: vec![],
        fuel: 100000,
    };
    match e.read(pos) {
        Ok(v) => v.to_string(),
        Err("#NAME?" | "#ERROR!") if !c.cache.is_empty() => c.cache.clone(),
        Err(err) => err.into(),
    }
}
impl Evaluator<'_> {
    fn read(&mut self, p: Pos) -> Calc<f64> {
        self.fuel = self.fuel.checked_sub(1).ok_or("#LIMIT!")?;
        if self.stack.contains(&p) {
            return Err("#CYCLE!");
        }
        if self.stack.len() > 32 {
            return Err("#LIMIT!");
        }
        let Some(c) = self.cells.get(&p) else {
            return Ok(0.);
        };
        let Some(expr) = c.raw.strip_prefix('=') else {
            return if c.raw.is_empty() {
                Ok(0.)
            } else {
                c.raw.parse().map_err(|_| "#VALUE!")
            };
        };
        self.stack.push(p);
        let s = expr.to_ascii_uppercase().replace([' ', '$'], "");
        let mut parser = Parser {
            src: &s,
            eval: self,
        };
        let v = parser.expr(0, 0)?;
        if !parser.src.is_empty() {
            return Err("#ERROR!");
        }
        self.stack.pop();
        if v.is_finite() { Ok(v) } else { Err("#VALUE!") }
    }
}
impl Parser<'_, '_, '_> {
    fn eat(&mut self, c: char) -> bool {
        if let Some(rest) = self.src.strip_prefix(c) {
            self.src = rest;
            true
        } else {
            false
        }
    }
    fn word(&mut self) -> &str {
        let i = self
            .src
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'.')
            .count();
        let (s, rest) = self.src.split_at(i);
        self.src = rest;
        s
    }
    fn expr(&mut self, min: u8, depth: u8) -> Calc<f64> {
        if depth > 40 {
            return Err("#LIMIT!");
        }
        let mut v = if self.eat('(') {
            let n = self.expr(0, depth + 1)?;
            if !self.eat(')') {
                return Err("#ERROR!");
            }
            n
        } else if self.eat('-') {
            -self.expr(3, depth + 1)?
        } else if self.eat('+') {
            self.expr(3, depth + 1)?
        } else {
            let t = self.word().to_owned();
            if self.eat('(') {
                self.aggregate(&t, depth + 1)?
            } else if let Some(p) = address(&t) {
                self.eval.read(p)?
            } else {
                t.parse().map_err(|_| "#ERROR!")?
            }
        };
        while let Some(op) = self.src.as_bytes().first().copied() {
            let prec = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if prec < min {
                break;
            }
            self.src = &self.src[1..];
            let n = self.expr(prec + 1, depth + 1)?;
            v = match op {
                b'+' => v + n,
                b'-' => v - n,
                b'*' => v * n,
                _ if n == 0. => return Err("#DIV/0!"),
                _ => v / n,
            };
        }
        Ok(v)
    }
    fn aggregate(&mut self, name: &str, depth: u8) -> Calc<f64> {
        let mut vals = vec![];
        loop {
            let original = self.src;
            let start = address(self.word());
            if let Some((x, y)) = start
                && self.eat(':')
            {
                let (u, v) = address(self.word()).ok_or("#REF!")?;
                if (x.abs_diff(u) as u64 + 1) * (y.abs_diff(v) as u64 + 1) > self.eval.fuel as u64 {
                    return Err("#LIMIT!");
                }
                for j in y.min(v)..=y.max(v) {
                    for i in x.min(u)..=x.max(u) {
                        let p = (i, j);
                        if self
                            .eval
                            .cells
                            .get(&p)
                            .is_some_and(|c| c.raw.starts_with('=') || c.raw.parse::<f64>().is_ok())
                        {
                            vals.push(self.eval.read(p)?)
                        } else {
                            self.eval.fuel = self.eval.fuel.checked_sub(1).ok_or("#LIMIT!")?;
                        }
                    }
                }
            } else {
                self.src = original;
                vals.push(self.expr(0, depth)?)
            }
            if self.eat(')') {
                break;
            }
            if !self.eat(',') {
                return Err("#ERROR!");
            }
        }
        let sum: f64 = vals.iter().sum();
        match name {
            "SUM" => Ok(sum),
            "AVERAGE" if vals.is_empty() => Err("#DIV/0!"),
            "AVERAGE" => Ok(sum / vals.len() as f64),
            "COUNT" => Ok(vals.len() as f64),
            "MIN" => Ok(vals.into_iter().reduce(f64::min).unwrap_or_default()),
            "MAX" => Ok(vals.into_iter().reduce(f64::max).unwrap_or_default()),
            _ => Err("#NAME?"),
        }
    }
}
