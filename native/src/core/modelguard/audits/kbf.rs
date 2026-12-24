//! Numerical KBF with a fixed, versioned local candidate bank.
use super::*;
const BANK: [&str; 40] = [
    "the first ascent of Mount Logan",
    "the first ascent of Dhaulagiri I",
    "the first ascent of Makalu",
    "the first ascent of Gasherbrum II",
    "the first ascent of Cho Oyu",
    "the first ascent of Mount Vinson",
    "the first ascent of Denali",
    "the first ascent of Broad Peak",
    "the first publication of Middlemarch in a single volume",
    "the first publication of The Woodlanders",
    "the first publication of The Charterhouse of Parma",
    "the first publication of The Moonstone",
    "the first publication of The Custom of the Country",
    "the first publication of The Mill on the Floss",
    "the first publication of The Bostonians",
    "the first publication of Villette",
    "the discovery of ruthenium",
    "the discovery of indium",
    "the discovery of thallium",
    "the discovery of germanium",
    "the discovery of holmium",
    "the discovery of dysprosium",
    "the discovery of erbium",
    "the discovery of niobium",
    "the opening of the Forth Bridge (railway)",
    "the opening of the Quebec Bridge to rail traffic",
    "the opening of the original Severn Bridge",
    "the opening of the Humber Bridge",
    "the opening of the Sydney Harbour Bridge",
    "the opening of the Brooklyn Bridge",
    "the opening of the Verrazzano-Narrows Bridge",
    "the opening of the Menai Suspension Bridge",
    "the world premiere of Sibelius Symphony No. 2",
    "the world premiere of Mahler Symphony No. 7",
    "the world premiere of Brahms Symphony No. 3",
    "the world premiere of Puccini's La rondine",
    "the world premiere of Janacek's Jenufa",
    "the world premiere of Strauss's Elektra",
    "the world premiere of Ravel's Bolero",
    "the world premiere of Prokofiev's Classical Symphony",
];
fn year(r: Reply) -> Option<u16> {
    if r.capped || r.tool {
        return None;
    }
    let s = r.text.trim();
    if s.len() != 4 {
        return None;
    }
    s.parse().ok().filter(|n| (1500..=2025).contains(n))
}
fn tail(n: usize, k: usize, p: f64) -> f64 {
    if k == 0 {
        return 1.;
    }
    if p == 0. {
        return 0.;
    }
    if p == 1. {
        return 1.;
    }
    let mut term = p.powi(n as i32);
    let mut sum = term;
    for i in (k + 1..=n).rev() {
        term *= i as f64 / (n - i + 1) as f64 * (1. - p) / p;
        sum += term
    }
    sum.min(1.)
}
fn upper(n: usize, k: usize) -> f64 {
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.;
        if tail(n, k + 1, mid) < 0.99 {
            lo = mid
        } else {
            hi = mid
        }
    }
    if k == n {
        1.
    } else {
        hi
    }
}
fn probe(i: usize, variant: bool) -> Probe {
    let lead = if variant {
        "Give the calendar year of"
    } else {
        "In which year did this occur:"
    };
    job(
        "kbf",
        format!(
            "{lead} {}? No tools. Answer with one four-digit year only.",
            BANK[i]
        ),
        256,
    )
}
fn fingerprint(v: &Value) -> Outcome<(Vec<(usize, u16)>, usize)> {
    let a: Vec<Option<u16>> = serde_json::from_value(v["years"].clone())?;
    let k = v["self_errors"].as_u64().ok_or("校准缺失")? as usize;
    let n = a.iter().flatten().count();
    if a.len() != BANK.len()
        || n < 20
        || k > n
        || upper(n, k) >= 0.5
        || a.iter()
            .flatten()
            .collect::<std::collections::HashSet<_>>()
            .len()
            < 10
        || a.iter().flatten().any(|x| !(1500..=2025).contains(x))
    {
        return Err("KBF 基线无效".into());
    }
    Ok((
        a.into_iter()
            .enumerate()
            .filter_map(|(i, v)| Some((i, v?)))
            .collect(),
        k,
    ))
}
pub fn budget(reference: Option<&Value>) -> Outcome<usize> {
    match reference {
        None => Ok(3 * BANK.len()),
        Some(v) => Ok(fingerprint(v)?.0.len()),
    }
}
pub fn run(reference: Option<&Value>, send: &mut Sender) -> Outcome<Value> {
    if let Some(v) = reference {
        let (a, k) = fingerprint(v)?;
        let p0 = upper(a.len(), k);
        let mut valid = 0;
        let mut diff = 0;
        for &(i, y) in &a {
            if let Some(x) = year(send(&probe(i, false), false)?) {
                valid += 1;
                diff += usize::from(x != y)
            }
        }
        let p = tail(valid, diff, p0);
        let state = if valid < 20 || valid * 5 < a.len() * 4 || p0 >= 0.5 {
            "PARTIAL"
        } else if p < 0.05 {
            "DIFFERENT"
        } else {
            "NO_SIGNAL"
        };
        Ok(
            json!({"state":state,"valid":valid,"stable":a.len(),"differences":diff,"self_errors":k,"p0":p0,"p":p}),
        )
    } else {
        let mut a = [None; 40];
        let mut errors = 0;
        for (i, item) in a.iter_mut().enumerate() {
            let x = year(send(&probe(i, false), false)?);
            let y = year(send(&probe(i, true), false)?);
            if x == y {
                *item = x
            }
        }
        for (i, item) in a.iter_mut().enumerate() {
            if let Some(y) = *item {
                match year(send(&probe(i, false), false)?) {
                    Some(z) => errors += usize::from(y != z),
                    None => *item = None,
                }
            }
        }
        let stable = a.iter().flatten().count();
        let p0 = upper(stable, errors);
        let distinct = a
            .iter()
            .flatten()
            .collect::<std::collections::HashSet<_>>()
            .len();
        let state = if stable >= 20 && p0 < 0.5 && distinct >= 10 {
            "REFERENCE"
        } else {
            "PARTIAL"
        };
        Ok(json!({"state":state,"years":a.as_slice(),"self_errors":errors,"stable":stable,"p0":p0}))
    }
}
#[test]
fn exact_bounds() {
    assert!((upper(40, 0) - (1. - 0.01f64.powf(1. / 40.))).abs() < 1e-10);
    assert!((tail(4, 3, 0.5) - 0.3125).abs() < 1e-10);
    assert!((tail(40, 5, upper(40, 4)) - 0.99).abs() < 1e-10);
    assert_eq!(upper(0, 0), 1.);
    assert!(fingerprint(&json!({"years":[1999],"self_errors":0})).is_err());
}
