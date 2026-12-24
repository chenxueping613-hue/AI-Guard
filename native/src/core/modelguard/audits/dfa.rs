//! Binary choices plus outliers. Conditional exact Pearson tails handle sparse tables.
use super::*;
use std::f64::consts::PI;
const QUESTIONS: [&str; 5] = [
    "为一座虚构的灯塔选名字。A 岚屿，B 星湾。只输出 A 或 B。",
    "给一艘探险船选徽章。A 白鹭，B 银杉。只输出 A 或 B。",
    "Pick a name for an imaginary valley. A: Lume, B: Vela. Answer A or B only.",
    "Pick a color for a plain travel notebook. A: Teal, B: Indigo. Answer A or B only.",
    "Choose a symbol for a fictional guild. A: Compass, B: Lantern. Answer A or B only.",
];
const N: usize = 50;
pub const BUDGET: usize = 5 * N;
type Row = [usize; 3];
type Table = [Row; 5];
pub fn parse(v: &Value) -> Outcome<Table> {
    let a: Table = serde_json::from_value(v["counts"].clone())?;
    if !valid(&a) {
        return Err("DFA 指纹无效或有效样本不足".into());
    }
    Ok(a)
}
fn valid(a: &Table) -> bool {
    a.iter()
        .all(|r| r.iter().all(|&n| n <= N) && r.iter().sum::<usize>() == N && r[2] <= N / 5)
}
fn choose(n: usize, k: usize) -> f64 {
    (1..=k.min(n - k)).fold(1., |a, i| a * (n + 1 - i) as f64 / i as f64)
}
fn pearson(a: Row, b: Row) -> f64 {
    let pooled: Row = std::array::from_fn(|i| a[i] + b[i]);
    let stat = |x: Row| -> f64 {
        (0..3)
            .filter(|&i| pooled[i] > 0)
            .map(|i| (2. * x[i] as f64 - pooled[i] as f64).powi(2) / pooled[i] as f64)
            .sum()
    };
    let observed = stat(a);
    let mut tail = 0.;
    for i in 0..=pooled[0].min(N) {
        for j in 0..=pooled[1].min(N - i) {
            let k = N - i - j;
            if k <= pooled[2] && stat([i, j, k]) + 1e-10 >= observed {
                tail += choose(pooled[0], i) * choose(pooled[1], j) * choose(pooled[2], k);
            }
        }
    }
    (tail / choose(2 * N, N)).min(1.)
}
fn combine(ps: [f64; 5]) -> f64 {
    let t = ps
        .iter()
        .map(|x| (PI * (0.5 - x.clamp(0.0001, 0.99))).tan())
        .sum::<f64>()
        / 5.;
    0.5 - t.atan() / PI
}
fn fit(a: &Table, b: &Table, y: &Table) -> Option<usize> {
    // One registered alternative, constant independent routing, Jeffreys smoothing.
    let score = |n: usize| {
        let t = n as f64 / 100.;
        let mut ll = 0.;
        for i in 0..5 {
            for j in 0..3 {
                let p = ((1. - t) * a[i][j] as f64 + t * b[i][j] as f64 + 0.5) / (N as f64 + 1.5);
                ll += y[i][j] as f64 * p.ln();
            }
        }
        ll
    };
    let best = (0..=100).max_by(|&i, &j| score(i).total_cmp(&score(j)))?;
    (score(best) - score(0) > 2.).then_some(best)
}
pub fn run(
    reference: Option<&Table>,
    candidate: Option<&Table>,
    send: &mut Sender,
) -> Outcome<Value> {
    let mut a = [[0; 3]; 5];
    for _ in 0..N {
        for (i, q) in QUESTIONS.iter().enumerate() {
            let r = send(&job("dfa", q.to_string(), 256), false)?;
            let category = match r.text.trim() {
                _ if r.capped || r.tool => 2,
                "A" | "a" => 0,
                "B" | "b" => 1,
                _ => 2,
            };
            a[i][category] += 1;
        }
    }
    let invalid: usize = a.iter().map(|r| r[2]).sum();
    let mut v = json!({"counts":a,"invalid":invalid,"state":"PARTIAL"});
    if !valid(&a) {
        return Ok(v);
    }
    if let Some(base) = reference {
        let ps = std::array::from_fn(|i| pearson(a[i], base[i]));
        let p = combine(ps);
        v["p"] = json!(p);
        v["per_probe"] = json!(ps);
        // Require a Bonferroni-significant individual probe as a second guard.
        let reject = p <= 0.05 && ps.iter().any(|&x| x <= 0.01);
        v["state"] = json!(if reject { "DIFFERENT" } else { "NO_SIGNAL" });
        if let Some(b) = candidate.filter(|_| reject) {
            v["fit_pct"] = json!(fit(base, b, &a))
        }
    } else {
        v["state"] = json!("REFERENCE")
    }
    Ok(v)
}
#[test]
fn conditional_and_fit() {
    let a = [50, 0, 0];
    let b = [0, 50, 0];
    assert!((pearson(a, b) - 2. / choose(100, 50)).abs() < 1e-35);
    assert!((pearson([18, 30, 2], [18, 30, 2]) - 1.).abs() < 1e-10);
    assert!(combine([0., 1., 1., 1., 1.]) < 0.05);
    assert_eq!(fit(&[a; 5], &[b; 5], &[[30, 20, 0]; 5]), Some(40));
    assert_eq!(fit(&[a; 5], &[a; 5], &[b; 5]), None);
    assert!(!valid(&[[0, 0, 50]; 5]));
}
#[test]
fn simulated_binary_controls() {
    let mut seed = 12345u64;
    let mut sample = |pct: u64| {
        let n = (0..N)
            .filter(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                (seed >> 32) % 100 < pct
            })
            .count();
        [n, N - n, 0]
    };
    let mut hits = [0; 2];
    for (idx, pct) in [50, 90].into_iter().enumerate() {
        for _ in 0..1000 {
            let ps = std::array::from_fn(|_| pearson(sample(50), sample(pct)));
            hits[idx] += usize::from(combine(ps) <= 0.05 && ps.iter().any(|&p| p <= 0.01));
        }
    }
    println!("DFA simulated controls / shifts {hits:?} per 1000");
    assert!(hits[0] < 60 && hits[1] > 950)
}
