pub fn eval(s: &str) -> Option<f64> {
    let t: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    if t.len() > 200 || !t.iter().any(|c| "+-*/%^".contains(*c)) { return None; }
    let mut i = 0;
    let v = expr(&t, &mut i, 0)?;
    (i == t.len() && v.is_finite()).then_some(v)
}

fn expr(t: &[char], i: &mut usize, min: u8) -> Option<f64> {
    let mut left = match *t.get(*i)? {
        '-' => { *i += 1; -expr(t, i, 3)? }
        '(' => {
            *i += 1;
            let v = expr(t, i, 0)?;
            if t.get(*i) != Some(&')') { return None; }
            *i += 1;
            v
        }
        _ => {
            let start = *i;
            while t.get(*i).is_some_and(|c| c.is_ascii_digit() || *c == '.') { *i += 1; }
            t[start..*i].iter().collect::<String>().parse().ok()?
        }
    };
    while let Some(&op) = t.get(*i) {
        let p = match op { '+' | '-' => 1, '*' | '/' | '%' => 2, '^' => 4, _ => break };
        if p < min { break; }
        *i += 1;
        let right = expr(t, i, if op == '^' { p } else { p + 1 })?;
        left = match op {
            '+' => left + right, '-' => left - right, '*' => left * right,
            '/' => left / right, '%' => left % right, _ => left.powf(right),
        };
    }
    Some(left)
}
