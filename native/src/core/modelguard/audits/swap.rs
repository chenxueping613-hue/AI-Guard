//! SWAP uniform mixture over [0,1]. Ties multiply every wealth by one.
use super::*;
pub const PAIRS: usize = 24;
fn evidence(w: usize, l: usize) -> f64 {
    // Integrate (1+f)^w (1-f)^l by expanding the first factor only.
    let mut term = 1. / (l + 1) as f64;
    let mut e = term;
    for i in 1..=w {
        term *= (w - i + 1) as f64 / (l + i + 1) as f64;
        e += term
    }
    e
}
fn task(seed: u64, i: usize) -> Probe {
    let mut s = seed.wrapping_add((i as u64).wrapping_mul(0x9e3779b97f4a7c15));
    let mut next = |n: u32| {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        (s >> 32) as u32 % n
    };
    let (prompt, answer) = if i % 2 == 0 {
        let v: Vec<_> = (0..(6 + i % 10)).map(|_| next(30) + 1).collect();
        let m = 97 + next(53);
        (format!("a=7。依次处理 {v:?}，下标 i 从 0 开始，值为 v。若 i+v 为偶数，令 a=(3*a+v) mod {m}，否则 a=(a XOR (5*v)) mod {m}，XOR 为按位异或。每轮更新后若 a 能被 3 整除，额外令 a=(a+i+1) mod {m}。最后的 a 是多少？"),super::super::manual::trace(&v,m))
    } else {
        let c = [next(20) + 3, next(20) + 3, next(20) + 3];
        let s = [next(20) + 3, next(20) + 3, next(20) + 3];
        (format!("袋中按苹果、桃、西瓜的顺序有圆糖 {c:?} 和星糖 {s:?}。只能靠触摸分辨形状。预先指定两种形状各取多少，不放回，最少共取多少才能保证获得一颗苹果糖和一颗桃糖且这两颗形状不同？"),super::super::manual::candy(c,s))
    };
    let mut q = job(
        "reasoning",
        format!("{prompt} 不使用工具，只输出一个非负整数。"),
        4096,
    );
    q.expected = answer.to_string();
    q
}
pub fn run(seed: u64, order: u32, send: &mut Sender) -> Outcome<Value> {
    let (mut wins, mut losses, mut ties, mut invalid) = (0, 0, 0, 0);
    let mut e = 1.;
    for i in 0..PAIRS {
        let q = task(seed, i);
        let high = order & (1 << i) != 0;
        let mut scores = [None; 2];
        for paid in [high, !high] {
            let r = send(&q, paid)?;
            if !r.tool && !r.capped {
                scores[paid as usize] = r
                    .text
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .map(|x| x.to_string() == q.expected);
            }
        }
        match scores {
            [Some(false), Some(true)] => wins += 1,
            [Some(true), Some(false)] => losses += 1,
            [Some(_), Some(_)] => ties += 1,
            _ => invalid += 1,
        }
        e = evidence(wins, losses);
        if e >= 20. || invalid >= 4 {
            break;
        }
    }
    let state = if invalid >= 4 {
        "PARTIAL"
    } else if e >= 20. {
        "ADVANTAGE"
    } else {
        "INCONCLUSIVE"
    };
    Ok(json!({"state":state,"wins":wins,"losses":losses,"ties":ties,"invalid":invalid,"e":e}))
}
#[test]
fn uniform_mixture() {
    assert_eq!(evidence(0, 0), 1.);
    assert!((evidence(1, 1) - 2. / 3.).abs() < 1e-10);
    assert!(evidence(6, 0) < 20. && evidence(7, 0) >= 20.);
    for i in 0..=PAIRS {
        for j in 0..=PAIRS - i {
            let avg = (evidence(i + 1, j) + evidence(i, j + 1)) / 2.;
            assert!((avg / evidence(i, j) - 1.).abs() < 1e-12)
        }
    }
}
#[test]
fn fair_coin_false_stop_bound() {
    // Exact probability of any boundary crossing among 24 non-tied fair pairs.
    let mut mass = [0.; PAIRS + 1];
    mass[0] = 1.;
    let mut stopped = 0.;
    for n in 1..=PAIRS {
        for w in (0..=n).rev() {
            mass[w] = 0.5 * (mass[w] + if w > 0 { mass[w - 1] } else { 0. });
            if evidence(w, n - w) >= 20. {
                stopped += mass[w];
                mass[w] = 0.
            }
        }
    }
    println!("SWAP fair 24 pairs false stop probability {stopped:.6}");
    assert!(stopped > 0. && stopped <= 0.05);
}
