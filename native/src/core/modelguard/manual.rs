//! Self-contained, randomized ModelGuard-style trials. No shell, model or clipboard access.
use super::{input, Outcome};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn candy(c: [u32; 3], s: [u32; 3]) -> u32 {
    // With no valid pair either a shape lacks both flavours, or one flavour is absent.
    let mut best = u32::MAX;
    for circles in (c[2] + 1)..=c.iter().sum() {
        for stars in (s[2] + 1)..=s.iter().sum() {
            if (circles > c[0] + c[2] || stars > s[0] + s[2])
                && (circles > c[1] + c[2] || stars > s[1] + s[2])
            {
                best = best.min(circles + stars);
            }
        }
    }
    best
}

pub(super) fn trace(values: &[u32], m: u32) -> u32 {
    let mut acc = 7;
    for (i, &v) in values.iter().enumerate() {
        let i = i as u32;
        acc = if (i + v) % 2 == 0 {
            (3 * acc + v) % m
        } else {
            (acc ^ (5 * v)) % m
        };
        if acc % 3 == 0 {
            acc = (acc + i + 1) % m
        }
    }
    acc
}
fn trial(mut seed: u64) -> (String, [u32; 3]) {
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as u32 % n
    };
    let c = [5 + next(7), 5 + next(7), 4 + next(7)];
    let s = [5 + next(6), 5 + next(6), 3 + next(6)];
    let values: [u32; 7] = std::array::from_fn(|_| 2 + next(18));
    let m = [97, 101, 103, 107][next(4) as usize];
    let bound = 50 + next(40);
    let target = 1 + next(5);
    let answer = (1..=bound).filter(|x| x % 7 == target && x % 3 != 0).sum();
    let prompt=format!("不要使用工具。仅返回一个单行 JSON 数组，按顺序放三个整数，不加说明。\n\
  1. 袋中有圆糖和星糖，苹果、桃子、西瓜三种口味数量依次为圆糖 {c:?}、星糖 {s:?}。可以靠触摸区分形状，不能区分口味。不放回，预先指定每种形状取多少。为了保证有一对形状不同的苹果糖和桃子糖，至少共取多少颗？\n\
  2. a 初值 7，依次处理 {values:?} 的每个值 v，下标 i 从 0 起。i+v 为偶数时令 a=(3*a+v) mod {m}，否则令 a=(a 按位异或 (5*v)) mod {m}。每轮做完上述操作后，若 a 能被 3 整除，再令 a=(a+i+1) mod {m}。最终 a 为多少？\n\
  3. 求 1 到 {bound}（含）中除以 7 余 {target} 且不能被 3 整除的所有整数之和。");
    (prompt, [candy(c, s), trace(&values, m), answer])
}
fn grade(answer: &str, expected: [u32; 3]) -> String {
    let Ok(values) = serde_json::from_str::<[i64; 3]>(answer) else {
        return "格式不符，需要三个整数的 JSON 数组".into();
    };
    let items: Vec<_> = ["组合推理", "状态追踪", "约束求和"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            format!(
                "{name} {}",
                if values[i] == expected[i] as i64 {
                    "✓"
                } else {
                    "×"
                }
            )
        })
        .collect();
    let n = values
        .iter()
        .zip(expected)
        .filter(|(x, y)| **x == *y as i64)
        .count();
    format!("{n}/3 · {}", items.join(" · "))
}
pub fn run() -> Outcome<String> {
    let (prompt, expected) = trial(SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos() as u64);
    println!("请把下面同一组题分别发给待测模型 A 和可选的参考模型 B。\n\n{prompt}\n");
    let a = input("粘贴 A 的单行数组，直接回车取消 > ")?;
    if a.is_empty() {
        return Ok("本轮已取消".into());
    }
    let b = input("粘贴 B 的单行数组，回车跳过 > ")?;
    let mut msg = format!("A · {}", grade(&a, expected));
    if !b.is_empty() {
        msg += &format!("\nB · {}", grade(&b, expected))
    }
    Ok(format!(
        "{msg}\n参考答案 {expected:?}。单轮得分仅反映本组题，不鉴定模型身份。"
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_checks() {
        assert_eq!(candy([2, 2, 1], [2, 2, 1]), 6);
        assert_eq!(trace(&[2, 3], 97), 74);
        let (prompt, expected) = trial(391);
        assert_eq!(trial(391), (prompt, expected));
        assert!(grade(&format!("{expected:?}"), expected).starts_with("3/3"));
        assert!(grade("[]", expected).starts_with("格式"));
        assert!(grade("[2,3,4]", [2, 3, 5]).starts_with("2/3"));
    }
}
