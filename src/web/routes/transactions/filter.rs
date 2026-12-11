//! The filters of the transaction list: the form fields, and the SQL conditions that they make.
//!
//! The transaction list and "Select all matching transactions" use the same filters. Thus both use the same
//! transactions.

use rusqlite::types::Value as SqlValue;

use super::is_digits;
use crate::dates::Date;
use crate::db::date_text;
use crate::iban::normalise_iban;
use crate::models::{TransferMethod, TransferStatus};
use crate::money::{Decimal, exponent, parse_user_decimal};
use crate::web::http::Params;
use crate::web::{Ctx, ParamsExt, Result};

/// The special values of the category filter. A number is a category ID.
pub(super) const CATEGORY_FILTERS: &[(&str, &str)] = &[
    ("uncategorised", "— Uncategorised —"),
    ("transfers", "All transfers"),
    ("matched", "Transfers found from the amount"),
    ("unmatched", "Unmatched transfers (no partner)"),
];

/// The values of the direction filter.
pub(super) const DIRECTIONS: &[(&str, &str)] = &[("outflow", "Outflows (−)"), ("inflow", "Inflows (+)")];

fn escape_like(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// One SQL condition. `?` in `sql` is the next value.
#[derive(Debug, PartialEq)]
struct Condition {
    sql: String,
    values: Vec<SqlValue>,
}

impl Condition {
    fn new(sql: impl Into<String>, values: Vec<SqlValue>) -> Self {
        Condition { sql: sql.into(), values }
    }
}

/// SQL conditions with their parameters.
#[derive(Default)]
pub(super) struct Conditions {
    sql: Vec<String>,
    pub(super) values: Vec<SqlValue>,
}

impl Conditions {
    /// Add a condition. `?` in `sql` is the next parameter.
    fn push(&mut self, sql: &str, values: Vec<SqlValue>) {
        let mut out = String::new();
        let mut values = values.into_iter();
        for ch in sql.chars() {
            if ch == '?' {
                self.values.push(values.next().expect("a value for each parameter"));
                out.push_str(&format!("?{}", self.values.len()));
            } else {
                out.push(ch);
            }
        }
        self.sql.push(out);
    }

    fn add(&mut self, condition: Option<Condition>) {
        if let Some(Condition { sql, values }) = condition {
            self.push(&sql, values);
        }
    }

    pub(super) fn where_clause(&self) -> String {
        self.sql.join(" AND ")
    }
}

fn pair_ids(user_id: i64, method: Option<TransferMethod>) -> String {
    let method = method.map(|m| format!(" AND method = '{}'", m.as_str())).unwrap_or_default();
    let conditions =
        format!("user_id = {user_id} AND status = '{}'{method}", TransferStatus::Active.as_str());
    format!(
        "(t.id IN (SELECT outflow_id FROM transfer_pairs WHERE {conditions}) \
         OR t.id IN (SELECT inflow_id FROM transfer_pairs WHERE {conditions}))"
    )
}

/// The conditions of the filters of the transaction list.
pub(super) struct ListFilter {
    pub(super) conditions: Conditions,
    /// The query parameters of the filters, without the empty values.
    pub(super) params: Vec<(String, String)>,
    pub(super) category: String,
    pub(super) direction: String,
    pub(super) amount_min: String,
    pub(super) amount_max: String,
    pub(super) date_from: String,
    pub(super) date_to: String,
    /// An error message for the amount filter or the date filter, or `None`.
    pub(super) error: Option<String>,
}

/// The currencies of the transactions of the user.
pub(super) fn currencies(ctx: &Ctx<'_>, user_id: i64) -> Result<Vec<String>> {
    let mut stmt = ctx.db.prepare("SELECT DISTINCT currency FROM transactions WHERE user_id = ?1")?;
    let rows = stmt.query_map([user_id], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// A limit of the amount filter. An empty text: no limit. The limit applies to the
/// amount without its sign.
fn amount_limit(text: &str) -> std::result::Result<Option<Decimal>, ()> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    parse_user_decimal(text).map(|d| Some(d.abs())).map_err(|_| ())
}

/// `value × 10^exp`, rounded up or down. `value` has a maximum of 3 decimal places.
fn scaled(value: &Decimal, exp: u32, up: bool) -> i128 {
    let thousandths = value.thousandths();
    let numerator = thousandths * 10i128.pow(exp);
    let floor = numerator.div_euclid(1000);
    if up && numerator.rem_euclid(1000) != 0 { floor + 1 } else { floor }
}

/// The filter fields of the transaction list, from the URL (the list) or from the form ("Select all matching
/// transactions"). The values are not checked yet: `list_filter` ignores unknown values.
pub(super) struct FilterFields {
    pub(super) account: Option<i64>,
    pub(super) category: String,
    pub(super) q: String,
    direction: String,
    amount_min: String,
    amount_max: String,
    /// The first and the last booking date. The filter includes both dates.
    date_from: Option<Date>,
    date_to: Option<Date>,
}

impl FilterFields {
    /// Read the fields from the query parameters or from the form fields.
    pub(super) fn read(params: &Params) -> Result<Self> {
        Ok(FilterFields {
            account: params.optional_id("account")?,
            category: params.text("category", 20)?,
            q: params.text("q", 100)?,
            direction: params.text("direction", 10)?,
            amount_min: params.text("min", 32)?,
            amount_max: params.text("max", 32)?,
            date_from: params.date("from")?,
            date_to: params.date("to")?,
        })
    }

    /// The category filter, or an empty text for an unknown value.
    fn category(&self) -> &str {
        let known = CATEGORY_FILTERS.iter().any(|(k, _)| *k == self.category) || is_digits(&self.category);
        if known { &self.category } else { "" }
    }

    /// The direction filter, or an empty text for an unknown value.
    fn direction(&self) -> &str {
        if DIRECTIONS.iter().any(|(k, _)| *k == self.direction) { &self.direction } else { "" }
    }

    fn amounts(&self) -> AmountFilter {
        AmountFilter::parse(&self.amount_min, &self.amount_max)
    }

    fn dates(&self) -> DateFilter {
        DateFilter::new(self.date_from, self.date_to)
    }
}

fn category_condition(category: &str, user_id: i64) -> Option<Condition> {
    Some(match category {
        "uncategorised" => {
            Condition::new("t.category_id IS NULL AND t.is_transfer = 0 AND a.on_budget = 1", vec![])
        }
        "transfers" => Condition::new("t.is_transfer = 1", vec![]),
        "matched" => Condition::new(
            format!("t.is_transfer = 1 AND {}", pair_ids(user_id, Some(TransferMethod::Match))),
            vec![],
        ),
        "unmatched" => {
            Condition::new(format!("t.is_transfer = 1 AND NOT {}", pair_ids(user_id, None)), vec![])
        }
        "" => return None,
        digits => match digits.parse::<i64>() {
            Ok(id) => Condition::new("t.category_id = ?", vec![id.into()]),
            Err(_) => Condition::new("0", vec![]),
        },
    })
}

fn direction_condition(direction: &str) -> Option<Condition> {
    match direction {
        "outflow" => Some(Condition::new("t.amount_minor < 0", vec![])),
        "inflow" => Some(Condition::new("t.amount_minor > 0", vec![])),
        _ => None,
    }
}

/// The amount filter: the limits, the texts for the form, and an error message.
#[derive(Debug, PartialEq)]
struct AmountFilter {
    min: Option<Decimal>,
    max: Option<Decimal>,
    /// The texts of the limits. Empty if a limit is not valid.
    min_text: String,
    max_text: String,
    error: Option<String>,
}

impl AmountFilter {
    fn parse(min: &str, max: &str) -> Self {
        let (Ok(minimum), Ok(maximum)) = (amount_limit(min), amount_limit(max)) else {
            return AmountFilter {
                min: None,
                max: None,
                min_text: String::new(),
                max_text: String::new(),
                error: Some(
                    "The amount filter is not valid. Type an amount, for example 300 or 1'250.50.".into(),
                ),
            };
        };
        let reversed =
            matches!((&minimum, &maximum), (Some(a), Some(b)) if a.thousandths() > b.thousandths());
        AmountFilter {
            min: minimum,
            max: maximum,
            min_text: min.trim().to_string(),
            max_text: max.trim().to_string(),
            error: reversed.then(|| "The minimum amount is more than the maximum amount.".to_string()),
        }
    }

    /// The condition for the limits, or `None` without limits. The limits are in the currency of each
    /// transaction. Thus the condition has one alternative for each currency of the user.
    fn condition(&self, currencies: &[String]) -> Option<Condition> {
        if self.min.is_none() && self.max.is_none() {
            return None;
        }
        let clamp = |v: i128| v.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        let mut alternatives = Vec::new();
        let mut values = Vec::new();
        for currency in currencies {
            let exp = exponent(currency);
            let mut parts = vec!["t.currency = ?".to_string()];
            values.push(SqlValue::from(currency.clone()));
            if let Some(min) = &self.min {
                parts.push("abs(t.amount_minor) >= ?".into());
                values.push(SqlValue::from(clamp(scaled(min, exp, true))));
            }
            if let Some(max) = &self.max {
                parts.push("abs(t.amount_minor) <= ?".into());
                values.push(SqlValue::from(clamp(scaled(max, exp, false))));
            }
            alternatives.push(format!("({})", parts.join(" AND ")));
        }
        Some(if alternatives.is_empty() {
            Condition::new("0", vec![])
        } else {
            Condition::new(format!("({})", alternatives.join(" OR ")), values)
        })
    }
}

/// The date filter. A start date after the end date gives an error and no filter.
#[derive(Debug, PartialEq)]
struct DateFilter {
    from: Option<Date>,
    to: Option<Date>,
    error: Option<String>,
}

impl DateFilter {
    fn new(from: Option<Date>, to: Option<Date>) -> Self {
        match (from, to) {
            (Some(f), Some(t)) if f > t => DateFilter {
                from: None,
                to: None,
                error: Some("The start date must be on or before the end date.".into()),
            },
            _ => DateFilter { from, to, error: None },
        }
    }

    fn conditions(&self) -> Vec<Condition> {
        let from = self.from.map(|from| Condition::new("t.booking_date >= ?", vec![date_text(from).into()]));
        let to = self.to.map(|to| Condition::new("t.booking_date <= ?", vec![date_text(to).into()]));
        from.into_iter().chain(to).collect()
    }
}

/// The text search in the counterparty, the description and the memo, and in the IBAN.
///
/// The IBANs are stored without spaces: "CH93 0076" finds "CH9300762…". Only a text with a digit and 4 or more
/// characters can be part of an IBAN. Else a search for "ch" finds all Swiss IBANs.
fn text_condition(q: &str) -> Option<Condition> {
    let text = q.trim();
    if text.is_empty() {
        return None;
    }
    let pattern = format!("%{}%", escape_like(text));
    let mut sql = "(lower(t.counterparty) LIKE lower(?) ESCAPE '\\' \
         OR lower(t.description) LIKE lower(?) ESCAPE '\\' \
         OR lower(t.memo) LIKE lower(?) ESCAPE '\\'"
        .to_string();
    let mut values: Vec<SqlValue> = vec![pattern.clone().into(), pattern.clone().into(), pattern.into()];
    let compact = normalise_iban(q);
    if compact.chars().count() >= 4 && compact.chars().any(|ch| ch.is_ascii_digit()) {
        sql.push_str(" OR lower(t.counterparty_iban) LIKE lower(?) ESCAPE '\\'");
        values.push(format!("%{}%", escape_like(&compact)).into());
    }
    sql.push(')');
    Some(Condition::new(sql, values))
}

/// Make the conditions of the filters. Unknown values: no filter.
pub(super) fn list_filter(ctx: &Ctx<'_>, user_id: i64, fields: &FilterFields) -> Result<ListFilter> {
    let (category, direction) = (fields.category(), fields.direction());
    let amounts = fields.amounts();
    let dates = fields.dates();
    let mut c = Conditions::default();
    c.push("t.user_id = ?", vec![user_id.into()]);
    if let Some(account) = fields.account {
        c.push("t.account_id = ?", vec![account.into()]);
    }
    c.add(category_condition(category, user_id));
    c.add(direction_condition(direction));
    if amounts.min.is_some() || amounts.max.is_some() {
        c.add(amounts.condition(&currencies(ctx, user_id)?));
    }
    for condition in dates.conditions() {
        c.add(Some(condition));
    }
    c.add(text_condition(&fields.q));
    let iso = |d: Option<Date>| d.map(date_text).unwrap_or_default();
    let (date_from, date_to) = (iso(dates.from), iso(dates.to));
    let mut params = Vec::new();
    if let Some(account) = fields.account {
        params.push(("account".to_string(), account.to_string()));
    }
    for (name, value) in [
        ("category", category),
        ("q", fields.q.as_str()),
        ("direction", direction),
        ("min", amounts.min_text.as_str()),
        ("max", amounts.max_text.as_str()),
        ("from", date_from.as_str()),
        ("to", date_to.as_str()),
    ] {
        if !value.is_empty() {
            params.push((name.to_string(), value.to_string()));
        }
    }
    Ok(ListFilter {
        conditions: c,
        params,
        category: category.to_string(),
        direction: direction.to_string(),
        amount_min: amounts.min_text,
        amount_max: amounts.max_text,
        date_from,
        date_to,
        // the date error replaces the amount error
        error: dates.error.or(amounts.error),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        crate::dates::parse(text, "%Y-%m-%d").expect("a valid date")
    }

    fn fields(category: &str, direction: &str) -> FilterFields {
        FilterFields {
            account: None,
            category: category.into(),
            q: String::new(),
            direction: direction.into(),
            amount_min: String::new(),
            amount_max: String::new(),
            date_from: None,
            date_to: None,
        }
    }

    #[test]
    fn unknown_filter_values_are_ignored() {
        assert_eq!(fields("uncategorised", "inflow").category(), "uncategorised");
        assert_eq!(fields("42", "inflow").direction(), "inflow");
        assert_eq!(fields("42", "").category(), "42");
        assert_eq!(fields("4x", "sideways").category(), "");
        assert_eq!(fields("4x", "sideways").direction(), "");
    }

    #[test]
    fn category_conditions() {
        assert_eq!(category_condition("", 1), None);
        assert_eq!(category_condition("7", 1), Some(Condition::new("t.category_id = ?", vec![7.into()])));
        assert_eq!(category_condition("transfers", 1), Some(Condition::new("t.is_transfer = 1", vec![])));
        // A number that is too large for an ID finds no transactions.
        assert_eq!(category_condition("99999999999999999999", 1), Some(Condition::new("0", vec![])));
        let matched = category_condition("matched", 3).expect("a condition");
        assert!(matched.sql.contains("user_id = 3 AND status = 'active' AND method = 'match'"));
    }

    #[test]
    fn direction_conditions() {
        assert_eq!(direction_condition("outflow"), Some(Condition::new("t.amount_minor < 0", vec![])));
        assert_eq!(direction_condition("inflow"), Some(Condition::new("t.amount_minor > 0", vec![])));
        assert_eq!(direction_condition(""), None);
    }

    #[test]
    fn amount_filter_texts_and_errors() {
        let both = AmountFilter::parse(" 300 ", "1'250.50");
        assert_eq!((both.min_text.as_str(), both.max_text.as_str(), both.error), ("300", "1'250.50", None));
        let reversed = AmountFilter::parse("500", "100");
        assert_eq!(reversed.error.as_deref(), Some("The minimum amount is more than the maximum amount."));
        assert!(reversed.min.is_some() && reversed.max.is_some());
        let invalid = AmountFilter::parse("abc", "100");
        assert!(invalid.error.is_some_and(|e| e.starts_with("The amount filter is not valid.")));
        assert_eq!((invalid.min, invalid.max, invalid.max_text.as_str()), (None, None, ""));
        assert_eq!(AmountFilter::parse("", "").condition(&["CHF".into()]), None);
    }

    #[test]
    fn amount_condition_has_one_alternative_for_each_currency() {
        let filter = AmountFilter::parse("-10.005", "20");
        let condition = filter.condition(&["CHF".into(), "JPY".into()]).expect("a condition");
        assert_eq!(
            condition.sql,
            "((t.currency = ? AND abs(t.amount_minor) >= ? AND abs(t.amount_minor) <= ?) \
             OR (t.currency = ? AND abs(t.amount_minor) >= ? AND abs(t.amount_minor) <= ?))"
        );
        // The minimum is rounded up and the maximum is rounded down to the minor unit.
        let values: Vec<SqlValue> = vec![
            "CHF".to_string().into(),
            1001i64.into(),
            2000i64.into(),
            "JPY".to_string().into(),
            11i64.into(),
            20i64.into(),
        ];
        assert_eq!(condition.values, values);
        assert_eq!(filter.condition(&[]), Some(Condition::new("0", vec![])));
    }

    #[test]
    fn date_filter() {
        let (first, last) = (date("2026-01-01"), date("2026-12-31"));
        let range = DateFilter::new(Some(first), Some(last));
        assert_eq!(range.error, None);
        assert_eq!(range.conditions().len(), 2);
        assert_eq!(DateFilter::new(None, Some(last)).conditions().len(), 1);
        let reversed = DateFilter::new(Some(last), Some(first));
        assert_eq!((reversed.from, reversed.to), (None, None));
        assert_eq!(reversed.error.as_deref(), Some("The start date must be on or before the end date."));
        assert!(reversed.conditions().is_empty());
    }

    #[test]
    fn text_search_includes_the_iban_only_for_iban_like_texts() {
        assert_eq!(text_condition("  "), None);
        let short = text_condition("ch").expect("a condition");
        assert_eq!(short.values.len(), 3);
        assert!(!short.sql.contains("counterparty_iban"));
        let iban = text_condition("CH93 0076").expect("a condition");
        assert_eq!(iban.values.last(), Some(&SqlValue::from("%CH930076%".to_string())));
        let escaped = text_condition("50%_off").expect("a condition");
        assert_eq!(escaped.values[0], SqlValue::from("%50\\%\\_off%".to_string()));
    }
}
