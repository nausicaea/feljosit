//! Statistics for the reports pages.

use crate::dates::Date;
use std::collections::{BTreeMap, HashMap};

use rusqlite::{Connection, params};
use serde::Serialize;

use super::Result;
use super::budget::{add_months, month_start};
use crate::db::{date_text, parse_date};
use crate::models::CategoryKind;
use crate::money::round_half_even;

mod compare;

pub use compare::*;

#[derive(Debug, Clone, Serialize)]
pub struct MonthFlow {
    pub month: Date,
    pub income: i64,
    pub expenses: i64,
    pub net: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryTotal {
    pub category_id: Option<i64>,
    pub name: String,
    /// The ID of the category group. `None` for "Uncategorised".
    pub group_id: Option<i64>,
    /// The name of the category group. "Uncategorised" for "Uncategorised".
    pub group: String,
    pub total: i64,
}

/// The spending of a category group and of its categories.
#[derive(Debug, Clone, Serialize)]
pub struct GroupTotal {
    pub name: String,
    pub total: i64,
    /// The categories of the group, largest first. Empty for "Uncategorised".
    pub categories: Vec<CategoryTotal>,
    pub uncategorised: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub income: i64,
    pub expenses: i64,
    pub savings_rate_percent: Option<f64>,
    pub average_monthly_expenses: i64,
}

pub fn months_between(start: Date, end: Date) -> Vec<Date> {
    let mut months = Vec::new();
    let mut current = month_start(start);
    while current <= end {
        months.push(current);
        current = add_months(current, 1);
    }
    months
}

/// The booking dates of the first and the last transaction of all accounts. Return
/// `None` if the user has no transactions.
pub fn transaction_date_range(conn: &Connection, user_id: i64) -> Result<Option<(Date, Date)>> {
    let (first, last): (Option<String>, Option<String>) = conn.query_row(
        "SELECT min(booking_date), max(booking_date) FROM transactions WHERE user_id = ?1",
        [user_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(match (first, last) {
        (Some(first), Some(last)) => Some((parse_date(&first), parse_date(&last))),
        _ => None,
    })
}

/// The conditions for the transactions of the reports: budget accounts, no transfers,
/// the period. Parameters: ?1 user, ?2 start, ?3 end.
const BUDGET_TX_FILTER: &str = "t.user_id = ?1 AND a.on_budget = 1 AND t.is_transfer = 0 \
    AND t.booking_date >= ?2 AND t.booking_date <= ?3";

/// Expense categories and uncategorised outflows: the spending of the reports.
const SPENDING_FILTER: &str = "(c.kind = 'expense' OR (t.category_id IS NULL AND t.amount_minor < 0))";

const MONTH_EXPR: &str = "date(t.booking_date, 'start of month')";

/// Income and expenses per month. Expenses are negative values.
///
/// For an uncategorised transaction, the sign decides: an inflow is income and an
/// outflow is an expense.
pub fn monthly_flows(conn: &Connection, user_id: i64, start: Date, end: Date) -> Result<Vec<MonthFlow>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {MONTH_EXPR}, c.kind, t.amount_minor > 0, sum(t.amount_minor) \
         FROM transactions t JOIN accounts a ON t.account_id = a.id \
         LEFT OUTER JOIN categories c ON t.category_id = c.id \
         WHERE {BUDGET_TX_FILTER} GROUP BY {MONTH_EXPR}, c.kind, t.amount_minor > 0"
    ))?;
    let rows = stmt.query_map(params![user_id, date_text(start), date_text(end)], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<CategoryKind>>(1)?,
            row.get::<_, bool>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;
    let mut income: HashMap<Date, i64> = HashMap::new();
    let mut expenses: HashMap<Date, i64> = HashMap::new();
    for row in rows {
        let (month, kind, inflow, total) = row?;
        let month = parse_date(&month);
        if kind == Some(CategoryKind::Income) || (kind.is_none() && inflow) {
            *income.entry(month).or_default() += total;
        } else {
            *expenses.entry(month).or_default() += total;
        }
    }
    Ok(months_between(start, end)
        .into_iter()
        .map(|m| {
            let income = income.get(&m).copied().unwrap_or(0);
            let expenses = expenses.get(&m).copied().unwrap_or(0);
            MonthFlow { month: m, income, expenses, net: income + expenses }
        })
        .collect())
}

/// Net expenses per expense category, largest first.
///
/// Uncategorised outflows are one row ("Uncategorised").
pub fn spending_by_category(
    conn: &Connection,
    user_id: i64,
    start: Date,
    end: Date,
) -> Result<Vec<CategoryTotal>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.category_id, c.name, g.id, g.name, sum(t.amount_minor) \
         FROM transactions t JOIN accounts a ON t.account_id = a.id \
         LEFT OUTER JOIN categories c ON t.category_id = c.id \
         LEFT OUTER JOIN category_groups g ON c.group_id = g.id \
         WHERE {BUDGET_TX_FILTER} AND {SPENDING_FILTER} GROUP BY t.category_id, c.name"
    ))?;
    let rows = stmt.query_map(params![user_id, date_text(start), date_text(end)], |row| {
        Ok((
            row.get::<_, Option<i64>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, Option<i64>>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, Option<i64>>(4)?,
        ))
    })?;
    let mut totals = Vec::new();
    for row in rows {
        let (category_id, name, group_id, group, total) = row?;
        if let Some(total) = total.filter(|t| *t < 0) {
            totals.push(CategoryTotal {
                category_id,
                name: name.unwrap_or_else(|| "Uncategorised".into()),
                group_id,
                group: group.unwrap_or_else(|| "Uncategorised".into()),
                total: -total,
            });
        }
    }
    // A stable sort, largest first (as Python's `sorted(..., reverse=True)`).
    totals.sort_by_key(|t| std::cmp::Reverse(t.total));
    Ok(totals)
}

/// The spending of each category group, largest first. The categories of a group are
/// largest first too.
///
/// `categories` is the result of [`spending_by_category`]. "Uncategorised" is a group
/// without categories.
pub fn spending_by_group(categories: &[CategoryTotal]) -> Vec<GroupTotal> {
    let mut groups: Vec<(Option<i64>, GroupTotal)> = Vec::new();
    for category in categories {
        let uncategorised = category.category_id.is_none();
        let index = match groups
            .iter()
            .position(|(id, g)| *id == category.group_id && g.uncategorised == uncategorised)
        {
            Some(index) => index,
            None => {
                groups.push((
                    category.group_id,
                    GroupTotal {
                        name: category.group.clone(),
                        total: 0,
                        categories: Vec::new(),
                        uncategorised,
                    },
                ));
                groups.len() - 1
            }
        };
        let group = &mut groups[index].1;
        group.total += category.total;
        if !uncategorised {
            group.categories.push(category.clone());
        }
    }
    let mut groups: Vec<GroupTotal> = groups.into_iter().map(|(_, g)| g).collect();
    for group in &mut groups {
        group.categories.sort_by_key(|c| std::cmp::Reverse(c.total));
    }
    // A stable sort: for the same total, the group with the largest category is first.
    groups.sort_by_key(|g| std::cmp::Reverse(g.total));
    groups
}

pub fn summary(flows: &[MonthFlow]) -> Summary {
    let income: i64 = flows.iter().map(|f| f.income).sum();
    let expenses: i64 = flows.iter().map(|f| f.expenses).sum();
    let rate = (income > 0).then(|| (income + expenses) as f64 / income as f64 * 100.0);
    let months_with_data = flows.iter().filter(|f| f.income != 0 || f.expenses != 0).count();
    let average =
        if months_with_data > 0 { round_half_even(-expenses as f64 / months_with_data as f64) } else { 0 };
    Summary { income, expenses, savings_rate_percent: rate, average_monthly_expenses: average }
}

/// Total balance of all accounts at the end of each month, for each currency.
pub fn net_worth(
    conn: &Connection,
    user_id: i64,
    start: Date,
    end: Date,
) -> Result<BTreeMap<String, Vec<(Date, i64)>>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT a.currency, {MONTH_EXPR}, sum(t.amount_minor) \
         FROM transactions t JOIN accounts a ON t.account_id = a.id \
         WHERE t.user_id = ?1 AND t.booking_date <= ?2 \
         GROUP BY a.currency, {MONTH_EXPR} ORDER BY {MONTH_EXPR}"
    ))?;
    let rows = stmt.query_map(params![user_id, date_text(end)], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
    })?;
    let mut changes: BTreeMap<String, HashMap<Date, i64>> = BTreeMap::new();
    for row in rows {
        let (currency, month, total) = row?;
        changes.entry(currency).or_default().insert(parse_date(&month), total);
    }
    let months = months_between(start, end);
    let mut result = BTreeMap::new();
    for (currency, per_month) in changes {
        let mut running: i64 = match months.first() {
            Some(first) => per_month.iter().filter(|(m, _)| *m < first).map(|(_, v)| v).sum(),
            None => 0,
        };
        let series = months
            .iter()
            .map(|m| {
                running += per_month.get(m).copied().unwrap_or(0);
                (*m, running)
            })
            .collect();
        result.insert(currency, series);
    }
    Ok(result)
}
