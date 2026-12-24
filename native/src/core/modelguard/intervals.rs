//! A tiny expression language for the interval programming task.
//! Inputs are parsed into a closed AST. No files, network, recursion or executable code.
use serde_json::Value;

pub const PROMPT: &str = r#"实现带权区间合并算法。输入为 [起点,终点,权重] 列表。按起点再按终点升序，重叠或首尾相接就合并，取并集并累加权重（可负），到最后才过滤非正权重。
仅输出一个 JSON 程序，键为 sort、join、end、weight、keep。sort 是 "asc" 或 "desc"。其余四项分别为是否合并、合并后的终点、合并后权重、最终保留条件。每项为前缀表达式 ["操作符",左操作数,右操作数]，支持 max,min,+,-,>,>=,<,<=，可嵌套。操作数仅可为整数或变量名字符串。当前区间用 "s","e","w"，下一区间用 "a","b","v"。keep 在最终结果上仅用当前变量。"#;
type Row = [i32; 3];
enum Expr {
    Num(i32),
    Var(usize),
    Op(String, Box<Expr>, Box<Expr>),
}
impl Expr {
    fn parse(v: &Value, depth: u8, vars: usize) -> Option<Self> {
        if depth > 5 {
            return None;
        }
        if let Some(n) = v.as_i64() {
            return i32::try_from(n).ok().map(Self::Num);
        }
        if let Some(s) = v.as_str() {
            return ["s", "e", "w", "a", "b", "v"][..vars]
                .iter()
                .position(|x| *x == s)
                .map(Self::Var);
        }
        let [op, l, r] = v.as_array()?.as_slice() else {
            return None;
        };
        let op = op.as_str()?;
        if !matches!(op, "+" | "-" | "max" | "min" | ">" | ">=" | "<" | "<=") {
            return None;
        }
        Some(Self::Op(
            op.into(),
            Box::new(Self::parse(l, depth + 1, vars)?),
            Box::new(Self::parse(r, depth + 1, vars)?),
        ))
    }
    fn eval(&self, x: Row, y: Row) -> i32 {
        match self {
            Self::Num(n) => *n,
            Self::Var(i) => [x[0], x[1], x[2], y[0], y[1], y[2]][*i],
            Self::Op(op, l, r) => {
                let a = l.eval(x, y);
                let b = r.eval(x, y);
                match op.as_str() {
                    "+" => a.saturating_add(b),
                    "-" => a.saturating_sub(b),
                    "max" => a.max(b),
                    "min" => a.min(b),
                    ">" => i32::from(a > b),
                    ">=" => i32::from(a >= b),
                    "<" => i32::from(a < b),
                    _ => i32::from(a <= b),
                }
            }
        }
    }
}
pub fn cases(code: &str) -> Option<usize> {
    let p: Value = serde_json::from_str(code).ok()?;
    if p.as_object()?.len() != 5 || !matches!(p["sort"].as_str()?, "asc" | "desc") {
        return None;
    }
    let join = Expr::parse(&p["join"], 0, 6)?;
    let end = Expr::parse(&p["end"], 0, 6)?;
    let weight = Expr::parse(&p["weight"], 0, 6)?;
    let keep = Expr::parse(&p["keep"], 0, 3)?;
    let tests: &[(&[Row], &[Row])] = &[
        (&[], &[]),
        (&[[1, 5, 3]], &[[1, 5, 3]]),
        (&[[1, 5, 0]], &[]),
        (&[[1, 3, 2], [3, 6, 4]], &[[1, 6, 6]]),
        (&[[5, 8, 2], [1, 4, 3], [3, 6, 5]], &[[1, 8, 10]]),
        (&[[1, 10, 5], [2, 4, -5], [12, 15, 2]], &[[12, 15, 2]]),
        (&[[1, 5, -3], [4, 9, 5], [2, 3, 1]], &[[1, 9, 3]]),
        (
            &[
                [10, 12, 1],
                [1, 2, -2],
                [2, 3, 1],
                [20, 25, 4],
                [22, 23, -1],
            ],
            &[[10, 12, 1], [20, 25, 3]],
        ),
    ];
    Some(
        tests
            .iter()
            .filter(|(input, expected)| {
                let mut sorted = input.to_vec();
                sorted.sort();
                if p["sort"] == "desc" {
                    sorted.reverse()
                }
                let mut out: Vec<Row> = vec![];
                for next in sorted {
                    if let Some(last) = out.last_mut() {
                        if join.eval(*last, next) != 0 {
                            *last = [last[0], end.eval(*last, next), weight.eval(*last, next)];
                            continue;
                        }
                    }
                    out.push(next)
                }
                out.retain(|x| keep.eval(*x, [0; 3]) != 0);
                out == *expected
            })
            .count(),
    )
}
#[test]
fn restricted_program() {
    let good = r#"{"sort":"asc","join":["<=","a","e"],"end":["max","e","b"],"weight":["+","w","v"],"keep":[">","w",0]}"#;
    assert_eq!(cases(good), Some(8));
    assert_eq!(cases(&good.replace("<=", "<")), Some(6));
    assert!(cases(&good.replace("max", "exec")).is_none());
    assert!(cases("shell()").is_none());
}
