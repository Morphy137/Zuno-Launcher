//! The currencies the widgets offer, and amounts as text and back.

pub const CURRENCIES: [&str; 9] = ["USD", "EUR", "CLP", "ARS", "MXN", "BRL", "GBP", "CAD", "JPY"];

/// No longer offered; an entry that has one keeps it, so it still needs its rate.
pub const RETIRED: [&str; 5] = ["AUD", "INR", "CHF", "SEK", "PLN"];

/// The currencies to choose from, with `current` among them even if it is no longer offered.
pub fn choices(current: &str) -> Vec<String> {
    let mut codes: Vec<String> = CURRENCIES.map(String::from).to_vec();
    if !current.is_empty() && !CURRENCIES.contains(&current) {
        codes.push(current.to_string());
    }
    codes
}

/// "CLP (CL$)", as the lists name a currency.
pub fn label(code: &str) -> String {
    let symbol = symbol(code);
    if symbol.trim() == code { code.to_string() } else { format!("{code} ({symbol})") }
}

/// The symbol written before an amount of `code`; the code itself when it has no short symbol.
pub fn symbol(code: &str) -> String {
    match code {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "¥",
        "CAD" => "CA$",
        "AUD" => "A$",
        "CLP" => "CL$",
        "ARS" => "AR$",
        "MXN" => "MX$",
        "BRL" => "R$",
        "INR" => "₹",
        other => return format!("{other}\u{a0}"),
    }
    .to_string()
}

pub fn decimals(code: &str) -> usize {
    if matches!(code, "JPY" | "CLP") { 0 } else { 2 }
}

/// An amount as it is typed, with either separator: "15.49", "15,49", "12.990", "1.299,50". A
/// last group of three digits is thousands, unless nothing but a zero comes before it.
pub fn parse(text: &str) -> Option<f64> {
    let text = text.trim();
    if !text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',')) {
        return None;
    }
    let digits = |s: &str| s.replace(['.', ','], "");
    let number = match text.rfind(['.', ',']) {
        Some(at) if text.len() - at - 1 == 3 && !digits(&text[..at]).trim_start_matches('0').is_empty() => digits(text),
        Some(at) => format!("{}.{}", digits(&text[..at]), &text[at + 1..]),
        None => text.to_string(),
    };
    number.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn grouped(whole: u64) -> String {
    let digits = whole.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// With `places` digits after the point.
pub fn with_places(amount: f64, code: &str, places: usize) -> String {
    let amount = if amount.is_finite() { amount.max(0.0) } else { 0.0 };
    let scale = 10f64.powi(places as i32);
    let scaled = (amount * scale).round() as u64;
    let (whole, cents) = (scaled / scale as u64, scaled % scale as u64);
    let tail = if places == 0 { String::new() } else { format!(".{cents:0places$}") };
    format!("{}{}{tail}", symbol(code), grouped(whole))
}

/// "$15.49", "¥1,500", "CHF 9.90". Thousands without cents go without them: "AR$8,490".
pub fn format(amount: f64, code: &str) -> String {
    let whole = amount >= 1000.0 && (amount * 100.0).round() % 100.0 == 0.0;
    with_places(amount, code, if whole { 0 } else { decimals(code) })
}

/// Without cents: "$1,062".
pub fn format_whole(amount: f64, code: &str) -> String {
    with_places(amount, code, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_grouped_and_rounded() {
        assert_eq!(format(15.49, "USD"), "$15.49");
        assert_eq!(format(4.0, "USD"), "$4.00");
        assert_eq!(format(1234567.891, "EUR"), "€1,234,567.89");
        assert_eq!(format(1500.0, "JPY"), "¥1,500");
        assert_eq!(format(9.9, "CHF"), "CHF\u{a0}9.90");
        assert_eq!(format(12_990.0, "CLP"), "CL$12,990");
        assert_eq!(format(8_999.5, "ARS"), "AR$8,999.50");
        assert_eq!(format(8_490.0, "ARS"), "AR$8,490");
        assert_eq!(format(999.999, "USD"), "$1,000.00");
        assert_eq!(format_whole(1061.52, "USD"), "$1,062");
        assert_eq!(format(-3.0, "USD"), "$0.00");
        assert_eq!(format(f64::NAN, "USD"), "$0.00");
        assert_eq!(format(0.999, "USD"), "$1.00");
    }

    #[test]
    fn typed_amounts_take_either_separator() {
        for (text, value) in [
            ("15.49", 15.49),
            ("15,49", 15.49),
            ("12990", 12_990.0),
            ("12.990", 12_990.0),
            ("1,299", 1_299.0),
            ("1.299,50", 1_299.5),
            ("1,234,567.8", 1_234_567.8),
            ("1.234.567", 1_234_567.0),
            ("0.999", 0.999),
            ("7.", 7.0),
        ] {
            assert_eq!(parse(text), Some(value), "{text}");
        }
        for text in ["", ".", "-3", "1e5", "abc", "inf"] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_currency_no_longer_offered_stays_choosable_where_it_is_used() {
        assert_eq!(choices("CLP").len(), CURRENCIES.len());
        assert_eq!(choices("CHF").last().map(String::as_str), Some("CHF"));
        assert_eq!((label("MXN").as_str(), label("CHF").as_str()), ("MXN (MX$)", "CHF"));
    }
}
