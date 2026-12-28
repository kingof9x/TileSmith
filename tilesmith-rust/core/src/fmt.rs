//! Numbers as today's app prints them.

/// toLocaleString() in English: 2073600 -> "2,073,600"
pub fn sep(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut o = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            o.push(',');
        }
        o.push(ch);
    }
    if n < 0 {
        format!("-{o}")
    } else {
        o
    }
}
