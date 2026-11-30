//! Counts in labels with the noun in the singular for one ("1 note", "3 notes"), as Logic writes
//! them.

/// "1 note" / "0 notes" / "3 notes".
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_is_singular() {
        assert_eq!(count(1, "note", "notes"), "1 note");
        assert_eq!(count(0, "note", "notes"), "0 notes");
        assert_eq!(count(12, "region", "regions"), "12 regions");
    }
}
