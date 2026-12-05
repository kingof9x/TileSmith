//! Prints autoChains() for each case read from stdin (JSON lines: [cols, rows, mode, corner, dir, fill, pw, t]), to
//! compare with today's app (tools/chains.js).
use std::io::BufRead;
use tilesmith_core::wiring::{auto_chains, Pat};

fn main() {
    for l in std::io::stdin().lock().lines() {
        let v: serde_json::Value = serde_json::from_str(&l.unwrap()).unwrap();
        let s = |i: usize| v[i].as_str().unwrap().to_string();
        let (mode, corner, dir, fill) = (s(2), s(3), s(4), s(5));
        let p = Pat {
            cols: v[0].as_i64().unwrap(),
            rows: v[1].as_i64().unwrap(),
            mode: &mode,
            corner: &corner,
            dir: &dir,
            fill: &fill,
            pw: v[6].as_bool().unwrap(),
        };
        let c: Vec<Vec<[i64; 2]>> = auto_chains(p, v[7].as_i64().unwrap())
            .into_iter()
            .map(|c| c.into_iter().map(|(a, b)| [a, b]).collect())
            .collect();
        println!("{}", serde_json::to_string(&c).unwrap());
    }
}
