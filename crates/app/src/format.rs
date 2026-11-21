//! Text formatting shared by several pages.

use rl_engine::riot_api::Platform;

/// `12345` as `"12,345"`. Takes any integer type that fits in `i128`.
pub fn format_count(n: impl Into<i128>) -> String {
    let n = n.into();
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A 0..=1 ratio as `"52.3%"`.
pub fn format_percent(ratio: f64) -> String {
    format!("{:.1}%", ratio * 100.0)
}

/// Readable name of a platform.
pub fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Na1 => "North America",
        Platform::Euw1 => "Europe West",
        Platform::Eun1 => "Europe Nordic & East",
        Platform::Kr => "Korea",
        Platform::Jp1 => "Japan",
        Platform::Br1 => "Brazil",
        Platform::La1 => "Latin America North",
        Platform::La2 => "Latin America South",
        Platform::Oc1 => "Oceania",
        Platform::Tr1 => "Turkey",
        Platform::Ru => "Russia",
        Platform::Ph2 => "Philippines (now SG2)",
        Platform::Sg2 => "Southeast Asia",
        Platform::Th2 => "Thailand (now SG2)",
        Platform::Tw2 => "Taiwan, Hong Kong, Macao",
        Platform::Vn2 => "Vietnam",
        Platform::Me1 => "Middle East",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_group_thousands() {
        assert_eq!(format_count(0u64), "0");
        assert_eq!(format_count(999i64), "999");
        assert_eq!(format_count(1000u32), "1,000");
        assert_eq!(format_count(1_234_567u64), "1,234,567");
        assert_eq!(format_count(-1000i64), "-1,000");
    }

    #[test]
    fn percents_round_to_one_decimal() {
        assert_eq!(format_percent(0.5234), "52.3%");
        assert_eq!(format_percent(0.0), "0.0%");
    }
}
