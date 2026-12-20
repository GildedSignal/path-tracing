//! The random witness: the law's one random generator against the jar's `LegacyRandomSource`.
//!
//! `data/random.tsv` is a recording: `oracles/nature/RandomOracle.java` run on the 26.2 server jar
//! draws a fixed script per seed (every draw `RandomSource` offers, the bounded draw's two paths, a
//! fork, and `consumeCount` jumps) and prints each result as raw bits. This test plays the same
//! script on `law::math::JavaRandom`, in the table's order, and every row must agree to the bit. The
//! `consumeCount` rows hold the jump-ahead: the law takes them in O(log k), the jar in k draws.
#[path = "support/walk.rs"]
mod walk;

use std::collections::HashMap;

use law::math::{JavaRandom, RandomSource};

#[test]
fn the_jar_random_draws_hold() {
    let text = include_str!("data/random.tsv");
    let mut sources: HashMap<i64, (JavaRandom, Option<JavaRandom>)> = HashMap::new();
    let mut rows = 0usize;
    for row in walk::Table::named("data/random.tsv", text) {
        let seed: i64 = row.get(0).parse().expect("seed");
        let (op, arg, want) = (row.get(2), row.get(3), row.get(4));
        let (r, child) = sources.entry(seed).or_insert_with(|| (JavaRandom::new(seed), None));
        let pair = |a: &str| {
            let (x, y) = a.split_once(',').expect("two arguments");
            (x.to_owned(), y.to_owned())
        };
        let got = match op {
            "nextInt" => r.next_int_any().to_string(),
            "nextIntBound" => r.next_int(arg.parse().expect("bound")).to_string(),
            "nextIntBetween" => {
                let (a, b) = pair(arg);
                r.next_int_between(a.parse().unwrap(), b.parse().unwrap()).to_string()
            }
            "nextIntBetweenInclusive" => {
                let (a, b) = pair(arg);
                r.next_int_between_inclusive(a.parse().unwrap(), b.parse().unwrap()).to_string()
            }
            "nextLong" => r.next_long().to_string(),
            "nextBoolean" => (r.next_boolean() as u8).to_string(),
            "nextFloat" => format!("{:08x}", r.next_float().to_bits()),
            "nextDouble" => format!("{:016x}", r.next_double().to_bits()),
            "nextGaussian" => format!("{:016x}", r.next_gaussian().to_bits()),
            "triangleDouble" => {
                let (a, b) = pair(arg);
                format!("{:016x}", r.triangle(a.parse().unwrap(), b.parse().unwrap()).to_bits())
            }
            "triangleFloat" => {
                let (a, b) = pair(arg);
                format!("{:08x}", r.triangle_f32(a.parse().unwrap(), b.parse().unwrap()).to_bits())
            }
            "consumeCountThenInt" => {
                r.consume_count(arg.parse().expect("count"));
                r.next_int_any().to_string()
            }
            "forkThenInt" => {
                if arg == "0" {
                    *child = Some(r.fork());
                }
                child.as_mut().expect("a fork before its draws").next_int_any().to_string()
            }
            other => panic!("random row {} names an unknown draw {other}", row.line()),
        };
        assert_eq!(got, want, "random row {} (seed {seed}, step {}, {op} {arg})", row.line(), row.get(1));
        rows += 1;
    }
    assert_eq!(rows, 1260, "the recording's row count");
}

/// The jump is the steps it stands for, at every length a body might idle for.
#[test]
fn a_jump_is_its_steps() {
    for &k in &[0u64, 1, 2, 63, 64, 1000, 20 * 60 * 24, (1 << 20) + 3] {
        let mut stepped = JavaRandom::new(-123456789);
        let mut jumped = stepped.clone();
        for _ in 0..k {
            stepped.next_int_any();
        }
        jumped.consume_count(k);
        assert_eq!(stepped.state(), jumped.state(), "k = {k}");
    }
}
