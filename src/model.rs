//! Domain model: parties, items, invoices, money math and number helpers.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Money amounts are stored in cents to avoid floating point drift.
pub type Cents = i64;

pub const DATE_FORMAT: &str = "%Y-%m-%d";

/// A sender or a client.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub name: String,
    pub contact_name: String,
    pub address: String,
    /// Free text line, e.g. "60.110-535 Fortaleza".
    pub city: String,
    pub country: String,
    pub email: String,
    pub phone: String,
    pub tax_id: String,
}

impl Party {
    /// Lines of the "identity" block (name, contact, address, city, country).
    pub fn identity_lines(&self) -> Vec<&str> {
        [
            &self.name,
            &self.contact_name,
            &self.address,
            &self.city,
            &self.country,
        ]
        .into_iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect()
    }

    /// Lines of the "contact" block (email, phone, tax id).
    pub fn contact_lines(&self) -> Vec<&str> {
        [&self.email, &self.phone, &self.tax_id]
            .into_iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub product: String,
    pub description: String,
    pub quantity: f64,
    pub unit_price: Cents,
    /// Fixed tax amount for the whole line.
    pub tax: Cents,
}

impl Default for Item {
    fn default() -> Self {
        Item {
            product: String::new(),
            description: String::new(),
            quantity: 1.0,
            unit_price: 0,
            tax: 0,
        }
    }
}

impl Item {
    /// Quantity x unit price, without tax.
    pub fn net(&self) -> Cents {
        (self.quantity * self.unit_price as f64).round() as Cents
    }

    /// Line total, tax included.
    pub fn total(&self) -> Cents {
        self.net() + self.tax
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invoice {
    pub number: String,
    /// `YYYY-MM-DD`
    pub issue_date: String,
    /// `YYYY-MM-DD`
    pub due_date: String,
    pub sender: Party,
    pub client: Party,
    pub items: Vec<Item>,
    /// Path of the (managed copy of the) logo image, if any.
    pub logo: Option<String>,
}

impl Default for Invoice {
    fn default() -> Self {
        let today = chrono::Local::now().date_naive();
        Invoice {
            number: String::new(),
            issue_date: today.format(DATE_FORMAT).to_string(),
            due_date: (today + chrono::Duration::days(14))
                .format(DATE_FORMAT)
                .to_string(),
            sender: Party::default(),
            client: Party::default(),
            items: vec![Item::default()],
            logo: None,
        }
    }
}

impl Invoice {
    pub fn subtotal(&self) -> Cents {
        self.items.iter().map(Item::net).sum()
    }

    pub fn tax_total(&self) -> Cents {
        self.items.iter().map(|i| i.tax).sum()
    }

    pub fn total(&self) -> Cents {
        self.subtotal() + self.tax_total()
    }

    /// Items that carry no information at all are ignored when exporting.
    pub fn visible_items(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|i| !(i.product.trim().is_empty() && i.description.trim().is_empty() && i.unit_price == 0 && i.tax == 0))
    }

    /// Human-readable list of problems that should block exporting.
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.number.trim().is_empty() {
            errors.push("Invoice number is required".to_string());
        }
        if parse_date(&self.issue_date).is_none() {
            errors.push("Invoice date must be YYYY-MM-DD".to_string());
        }
        if parse_date(&self.due_date).is_none() {
            errors.push("Due date must be YYYY-MM-DD".to_string());
        }
        if self.sender.name.trim().is_empty() {
            errors.push("Sender name is required".to_string());
        }
        if self.visible_items().next().is_none() {
            errors.push("Add at least one item".to_string());
        }
        errors
    }
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), DATE_FORMAT).ok()
}

/// Parses user supplied money such as `5562`, `5,562.00`, `5.562,00`, `$ 14,5`.
pub fn parse_money(input: &str) -> Option<Cents> {
    let s: String = input
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        .collect();
    if s.is_empty() {
        return None;
    }
    let negative = s.starts_with('-');
    let s = s.trim_start_matches('-');

    let last_dot = s.rfind('.');
    let last_comma = s.rfind(',');
    // Decide which character (if any) is the decimal separator.
    let decimal_pos = match (last_dot, last_comma) {
        (Some(d), Some(c)) => Some(d.max(c)),
        (Some(p), None) | (None, Some(p)) => {
            let sep = s.as_bytes()[p];
            let count = s.bytes().filter(|b| *b == sep).count();
            let digits_after = s.len() - p - 1;
            // A single separator followed by 1-2 digits is decimal; anything
            // else (e.g. "5,562" or "1.234.567") is a thousands separator.
            if count == 1 && digits_after > 0 && digits_after <= 2 {
                Some(p)
            } else {
                None
            }
        }
        (None, None) => None,
    };

    let (int_part, frac_part) = match decimal_pos {
        Some(p) => (&s[..p], &s[p + 1..]),
        None => (s, ""),
    };
    let int_digits: String = int_part.chars().filter(|c| c.is_ascii_digit()).collect();
    let frac_digits: String = frac_part.chars().filter(|c| c.is_ascii_digit()).collect();
    if int_digits.is_empty() && frac_digits.is_empty() {
        return None;
    }
    let int_value: i64 = if int_digits.is_empty() { 0 } else { int_digits.parse().ok()? };
    let mut frac = frac_digits;
    // Round extra precision down to cents (truncate).
    frac.truncate(2);
    while frac.len() < 2 {
        frac.push('0');
    }
    let frac_value: i64 = frac.parse().ok()?;
    let value = int_value.checked_mul(100)?.checked_add(frac_value)?;
    Some(if negative { -value } else { value })
}

/// Parses a quantity such as `1`, `2.5` or `2,5`.
pub fn parse_quantity(input: &str) -> Option<f64> {
    let s = input.trim().replace(',', ".");
    if s.is_empty() {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `$ 5,562.00`
pub fn format_money(cents: Cents) -> String {
    format!("$ {}", format_amount(cents))
}

/// `5,562.00` (no currency symbol).
pub fn format_amount(cents: Cents) -> String {
    let negative = cents < 0;
    let abs = cents.unsigned_abs();
    let whole = (abs / 100).to_string();
    let frac = abs % 100;
    let mut grouped = String::new();
    for (i, ch) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{}{}.{:02}", if negative { "-" } else { "" }, grouped, frac)
}

/// `1` or `2.5`: quantity without useless trailing zeros.
pub fn format_quantity(q: f64) -> String {
    let s = format!("{:.3}", q);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".to_string() } else { s.to_string() }
}

/// Editable text for a money field (`5562.00`).
pub fn money_input_text(cents: Cents) -> String {
    let negative = cents < 0;
    let abs = cents.unsigned_abs();
    format!("{}{}.{:02}", if negative { "-" } else { "" }, abs / 100, abs % 100)
}

/// `0051` -> `0052`, `INV-9` -> `INV-10`, `abc` -> `abc-1`.
pub fn next_invoice_number(last: &str) -> String {
    let last = last.trim();
    let digits_start = last
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit())
        .last()
        .map(|(i, _)| i);
    match digits_start {
        Some(start) => {
            let (prefix, digits) = last.split_at(start);
            match digits.parse::<u128>() {
                Ok(n) => format!("{}{:0width$}", prefix, n + 1, width = digits.len()),
                Err(_) => format!("{last}-1"),
            }
        }
        None if last.is_empty() => "0001".to_string(),
        None => format!("{last}-1"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_match_reference_invoice() {
        let inv = Invoice {
            items: vec![
                Item { product: "Software Development Services".into(), quantity: 1.0, unit_price: 556_200, ..Item::default() },
                Item { product: "Solvd Benefit Coworking".into(), quantity: 1.0, unit_price: 1_400, ..Item::default() },
            ],
            ..Invoice::default()
        };
        assert_eq!(inv.subtotal(), 557_600);
        assert_eq!(inv.tax_total(), 0);
        assert_eq!(inv.total(), 557_600);
        assert_eq!(format_money(inv.total()), "$ 5,576.00");
    }

    #[test]
    fn item_total_includes_tax() {
        let item = Item { quantity: 2.5, unit_price: 1_000, tax: 250, ..Item::default() };
        assert_eq!(item.net(), 2_500);
        assert_eq!(item.total(), 2_750);
    }

    #[test]
    fn parses_money() {
        assert_eq!(parse_money("5562"), Some(556_200));
        assert_eq!(parse_money("$ 5,562.00"), Some(556_200));
        assert_eq!(parse_money("5.562,00"), Some(556_200));
        assert_eq!(parse_money("14,5"), Some(1_450));
        assert_eq!(parse_money("14.5"), Some(1_450));
        assert_eq!(parse_money("5,562"), Some(556_200));
        assert_eq!(parse_money("1.234.567"), Some(123_456_700));
        assert_eq!(parse_money("0.99"), Some(99));
        assert_eq!(parse_money(""), None);
        assert_eq!(parse_money("abc"), None);
    }

    #[test]
    fn formats_money() {
        assert_eq!(format_money(0), "$ 0.00");
        assert_eq!(format_money(5), "$ 0.05");
        assert_eq!(format_money(123_456_789), "$ 1,234,567.89");
        assert_eq!(format_money(-150), "$ -1.50");
    }

    #[test]
    fn formats_quantity() {
        assert_eq!(format_quantity(1.0), "1");
        assert_eq!(format_quantity(2.5), "2.5");
        assert_eq!(parse_quantity("2,5"), Some(2.5));
    }

    #[test]
    fn increments_invoice_numbers() {
        assert_eq!(next_invoice_number("0051"), "0052");
        assert_eq!(next_invoice_number("0099"), "0100");
        assert_eq!(next_invoice_number("INV-9"), "INV-10");
        assert_eq!(next_invoice_number(""), "0001");
        assert_eq!(next_invoice_number("abc"), "abc-1");
    }

    #[test]
    fn validates_dates() {
        assert!(parse_date("2026-10-28").is_some());
        assert!(parse_date("28/10/2026").is_none());
    }
}
