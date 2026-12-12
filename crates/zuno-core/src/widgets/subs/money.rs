//! Prices as text. There is no exchange-rate source, so an amount is only ever shown in its own
//! currency and totals add up the entries that share the totals currency.

/// Currencies the editor and the totals offer.
pub const CURRENCIES: [&str; 12] = ["USD", "EUR", "GBP", "JPY", "CAD", "AUD", "MXN", "BRL", "INR", "CHF", "SEK", "PLN"];

/// The symbol written before an amount of `code`; the code itself when it has no short symbol.
pub fn symbol(code: &str) -> String {
    match code {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "JPY" => "¥",
        "CAD" => "CA$",
        "AUD" => "A$",
        "MXN" => "MX$",
        "BRL" => "R$",
        "INR" => "₹",
        other => return format!("{other}\u{a0}"),
    }
    .to_string()
}

fn decimals(code: &str) -> usize {
    if code == "JPY" { 0 } else { 2 }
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

fn text(amount: f64, code: &str, places: usize) -> String {
    let amount = if amount.is_finite() { amount.max(0.0) } else { 0.0 };
    let scale = 10f64.powi(places as i32);
    let scaled = (amount * scale).round() as u64;
    let (whole, cents) = (scaled / scale as u64, scaled % scale as u64);
    let tail = if places == 0 { String::new() } else { format!(".{cents:0places$}") };
    format!("{}{}{tail}", symbol(code), grouped(whole))
}

/// "$15.49", "¥1,500", "CHF 9.90".
pub fn format(amount: f64, code: &str) -> String {
    text(amount, code, decimals(code))
}

/// Without cents: "$1,062".
pub fn format_whole(amount: f64, code: &str) -> String {
    text(amount, code, 0)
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
        assert_eq!(format_whole(1061.52, "USD"), "$1,062");
        assert_eq!(format(-3.0, "USD"), "$0.00");
        assert_eq!(format(f64::NAN, "USD"), "$0.00");
        assert_eq!(format(0.999, "USD"), "$1.00");
    }
}
