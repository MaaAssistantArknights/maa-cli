/// Hides most of an account or a report ID, for output that users may share.
pub fn mask(secret: &str) -> String {
    let last = secret.chars().count().saturating_sub(1);
    let mask = |(i, c)| {
        if last > 1 && (i == 0 || i == last) {
            c
        } else {
            '*'
        }
    };
    secret.chars().enumerate().map(mask).collect()
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn masked_text_keeps_at_most_two_characters() {
        for (secret, masked) in [
            ("", ""),
            ("张", "*"),
            ("张三", "**"),
            ("张三丰", "张*丰"),
            ("1234", "1**4"),
        ] {
            assert_eq!(mask(secret), masked);
        }
    }
}
