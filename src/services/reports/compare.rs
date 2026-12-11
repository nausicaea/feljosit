//! The comparisons over time: spending per category and per counterparty, and the counterparty report.

use std::collections::HashMap;

use rusqlite::{Connection, params};
use serde::Serialize;

use super::{BUDGET_TX_FILTER, MONTH_EXPR, SPENDING_FILTER, months_between};
use crate::dates::{self, Date};
use crate::db::{date_text, parse_date};
use crate::money::round_half_even;
use crate::services::Result;

// Spending by category over time.

/// The trend compares the average of the last months of the period with the months
/// before.
pub const RECENT_MONTHS: usize = 3;
pub const MIN_MONTHS_FOR_TREND: usize = 6;

/// The length of one column in months: a month, a quarter or a year.
///
/// A table with more than 12 columns is difficult to read.
pub fn bucket_months(month_count: usize) -> u32 {
    if month_count <= 12 {
        1
    } else if month_count <= 36 {
        3
    } else {
        12
    }
}

/// The first month of the bucket that contains `month`. The buckets are calendar
/// months, quarters or years.
pub fn bucket_start(month: Date, size: u32) -> Date {
    let index = dates::month_index(month).div_euclid(size as i32) * size as i32;
    dates::from_month_index(index).expect("valid month")
}

/// The spending of one row (a category or a counterparty) in a period.
///
/// Spending is positive. Refunds are negative.
#[derive(Debug, Clone, Serialize)]
pub struct SpendingSeries {
    /// The value that selects the row in the URL: a category ID, "uncategorised" or a
    /// counterparty name. `None` if the row cannot be selected.
    pub key: Option<String>,
    pub name: String,
    /// The category group of a category. The main category of a counterparty.
    pub group: String,
    /// Spending for each month of the period.
    pub monthly: Vec<i64>,
    /// Average spending per month in each bucket (column) of the table. A bucket at the
    /// start or the end of the period can have fewer months than the others.
    pub values: Vec<i64>,
    pub total: i64,
    pub average_per_month: i64,
    /// Part of the spending of all rows, in percent.
    pub share: f64,
    /// Average per month of the last [`RECENT_MONTHS`] months.
    pub recent_average: Option<i64>,
    /// Change of `recent_average` against the average of the months before, in percent.
    pub change_percent: Option<f64>,
    /// The category ID of a category row. `None` for "Uncategorised" and counterparties.
    pub category_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryGroupSeries {
    pub name: String,
    pub rows: Vec<SpendingSeries>,
    /// Average spending per month in each bucket, as in `SpendingSeries::values`.
    pub values: Vec<i64>,
    pub total: i64,
    pub uncategorised: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpendingComparison {
    pub months: Vec<Date>,
    /// The first month of each bucket (column).
    pub buckets: Vec<Date>,
    pub bucket_months: u32,
    pub rows: Vec<SpendingSeries>,
    /// Average spending per month of all rows in each bucket.
    pub totals: Vec<i64>,
    pub total: i64,
    pub has_trend: bool,
    /// The category groups (only for the category comparison).
    pub groups: Vec<CategoryGroupSeries>,
    /// The sum of the rows that are not shown (only for the counterparty comparison).
    pub other: Option<SpendingSeries>,
}

pub const UNCATEGORISED: &str = "uncategorised";

fn trend(monthly: &[i64]) -> (Option<i64>, Option<f64>) {
    if monthly.len() < MIN_MONTHS_FOR_TREND {
        return (None, None);
    }
    let (before, recent) = monthly.split_at(monthly.len() - RECENT_MONTHS);
    let recent_average = round_half_even(recent.iter().sum::<i64>() as f64 / recent.len() as f64);
    let before_average = before.iter().sum::<i64>() as f64 / before.len() as f64;
    if before_average <= 0.0 {
        return (Some(recent_average), None);
    }
    (Some(recent_average), Some((recent_average as f64 - before_average) / before_average * 100.0))
}

/// The months and the buckets (columns) of a period.
struct Grid {
    months: Vec<Date>,
    size: u32,
    buckets: Vec<Date>,
    bucket_sizes: Vec<i64>,
}

impl Grid {
    fn of(start: Date, end: Date) -> Grid {
        let months = months_between(start, end);
        let size = bucket_months(months.len());
        let mut buckets: Vec<Date> = months.iter().map(|m| bucket_start(*m, size)).collect();
        buckets.dedup();
        let mut sizes = vec![0; buckets.len()];
        for m in &months {
            let index = buckets.iter().position(|b| *b == bucket_start(*m, size)).expect("bucket");
            sizes[index] += 1;
        }
        Grid { months, size, buckets, bucket_sizes: sizes }
    }

    fn month_index(&self) -> HashMap<Date, usize> {
        self.months.iter().enumerate().map(|(i, m)| (*m, i)).collect()
    }

    /// The average per month of each bucket.
    fn bucket_values(&self, monthly: &[i64]) -> Vec<i64> {
        let mut sums = vec![0i64; self.buckets.len()];
        for (m, v) in self.months.iter().zip(monthly) {
            let index = self.buckets.iter().position(|b| *b == bucket_start(*m, self.size)).expect("bucket");
            sums[index] += v;
        }
        sums.iter().zip(&self.bucket_sizes).map(|(v, n)| round_half_even(*v as f64 / *n as f64)).collect()
    }

    fn series(
        &self,
        key: Option<String>,
        name: String,
        group: String,
        monthly: Vec<i64>,
        grand_total: i64,
        category_id: Option<i64>,
    ) -> SpendingSeries {
        let total: i64 = monthly.iter().sum();
        let (recent, change) = trend(&monthly);
        SpendingSeries {
            key,
            name,
            group,
            values: self.bucket_values(&monthly),
            total,
            average_per_month: if self.months.is_empty() {
                0
            } else {
                round_half_even(total as f64 / self.months.len() as f64)
            },
            share: if grand_total > 0 { total as f64 / grand_total as f64 * 100.0 } else { 0.0 },
            recent_average: recent,
            change_percent: change,
            category_id,
            monthly,
        }
    }

    fn comparison(
        &self,
        rows: Vec<SpendingSeries>,
        groups: Vec<CategoryGroupSeries>,
        other: Option<SpendingSeries>,
    ) -> SpendingComparison {
        let shown: Vec<&SpendingSeries> = rows.iter().chain(other.iter()).collect();
        SpendingComparison {
            months: self.months.clone(),
            buckets: self.buckets.clone(),
            bucket_months: self.size,
            totals: (0..self.buckets.len()).map(|i| shown.iter().map(|r| r.values[i]).sum()).collect(),
            total: shown.iter().map(|r| r.total).sum(),
            has_trend: self.months.len() >= MIN_MONTHS_FOR_TREND,
            rows,
            groups,
            other,
        }
    }
}

fn period_params(user_id: i64, start: Date, end: Date) -> [rusqlite::types::Value; 3] {
    [user_id.into(), date_text(start).into(), date_text(end).into()]
}

/// The order of the budget page: group order, group name, category order, category
/// name. "Uncategorised" is the last row.
type SortKey = (bool, i64, String, i64, String);

/// The spending of one category (`None`: uncategorised) in each month of a period.
struct CategoryMonths {
    category_id: Option<i64>,
    name: String,
    group: String,
    sort_key: SortKey,
    monthly: Vec<i64>,
}

/// The spending of one user in a period, for the comparisons over time.
struct Period<'a> {
    conn: &'a Connection,
    user_id: i64,
    start: Date,
    end: Date,
    grid: Grid,
}

impl<'a> Period<'a> {
    fn new(conn: &'a Connection, user_id: i64, start: Date, end: Date) -> Self {
        Period { conn, user_id, start, end, grid: Grid::of(start, end) }
    }

    fn params(&self) -> [rusqlite::types::Value; 3] {
        period_params(self.user_id, self.start, self.end)
    }

    /// Spending per expense category and month, in the order of the query.
    fn monthly_by_category(&self) -> Result<Vec<CategoryMonths>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.category_id, c.name, g.name, g.sort_order, c.sort_order, {MONTH_EXPR}, \
             sum(t.amount_minor) FROM transactions t JOIN accounts a ON t.account_id = a.id \
             LEFT OUTER JOIN categories c ON t.category_id = c.id \
             LEFT OUTER JOIN category_groups g ON c.group_id = g.id \
             WHERE {BUDGET_TX_FILTER} AND {SPENDING_FILTER} GROUP BY t.category_id, {MONTH_EXPR}"
        ))?;
        let index = self.grid.month_index();
        let mut found: Vec<CategoryMonths> = Vec::new();
        let mut positions: HashMap<Option<i64>, usize> = HashMap::new();
        let rows = stmt.query_map(rusqlite::params_from_iter(self.params()), |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
            ))
        })?;
        for row in rows {
            let (category_id, name, group, group_order, cat_order, month, total) = row?;
            let position = *positions.entry(category_id).or_insert_with(|| {
                found.push(CategoryMonths {
                    category_id,
                    sort_key: (
                        category_id.is_none(),
                        group_order.unwrap_or(0),
                        group.clone().unwrap_or_default(),
                        cat_order.unwrap_or(0),
                        name.clone().unwrap_or_default(),
                    ),
                    name: name.unwrap_or_else(|| "Uncategorised".into()),
                    group: group.unwrap_or_else(|| "Uncategorised".into()),
                    monthly: vec![0; self.grid.months.len()],
                });
                found.len() - 1
            });
            if let Some(&i) = index.get(&parse_date(&month)) {
                found[position].monthly[i] -= total;
            }
        }
        Ok(found)
    }

    /// Spending per counterparty and month. A missing counterparty is an empty name.
    fn monthly_by_counterparty(&self) -> Result<HashMap<String, Vec<i64>>> {
        let index = self.grid.month_index();
        let mut monthly_by_name: HashMap<String, Vec<i64>> = HashMap::new();
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.counterparty, {MONTH_EXPR}, sum(t.amount_minor) {SPENDING_FROM} \
             WHERE {BUDGET_TX_FILTER} AND {SPENDING_FILTER} GROUP BY t.counterparty, {MONTH_EXPR}"
        ))?;
        let rows = stmt.query_map(rusqlite::params_from_iter(self.params()), |row| {
            Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
        })?;
        for row in rows {
            let (name, month, total) = row?;
            let monthly = monthly_by_name
                .entry(name.unwrap_or_default())
                .or_insert_with(|| vec![0; self.grid.months.len()]);
            if let Some(&i) = index.get(&parse_date(&month)) {
                monthly[i] -= total;
            }
        }
        Ok(monthly_by_name)
    }

    /// The main category of each counterparty: the category with the most spending. With more categories, the
    /// text tells their number, for example "Groceries and 2 more".
    fn main_category_by_counterparty(&self) -> Result<HashMap<String, String>> {
        let mut main: HashMap<String, (i64, String, usize)> = HashMap::new();
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.counterparty, c.name, sum(t.amount_minor) {SPENDING_FROM} \
             WHERE {BUDGET_TX_FILTER} AND {SPENDING_FILTER} GROUP BY t.counterparty, t.category_id \
             ORDER BY t.counterparty, t.category_id"
        ))?;
        let rows = stmt.query_map(rusqlite::params_from_iter(self.params()), |row| {
            Ok((row.get::<_, Option<String>>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, i64>(2)?))
        })?;
        for row in rows {
            let (name, category, total) = row?;
            let spent = -total;
            let entry = main.entry(name.unwrap_or_default()).or_insert((0, String::new(), 0));
            if entry.2 == 0 || spent > entry.0 {
                entry.0 = spent;
                entry.1 = category.unwrap_or_else(|| "Uncategorised".into());
            }
            entry.2 += 1;
        }
        Ok(main
            .into_iter()
            .map(|(name, (_, label, count))| {
                let text = if count > 1 { format!("{label} and {} more", count - 1) } else { label };
                (name, text)
            })
            .collect())
    }
}

/// Put the rows in groups. The rows of one group are next to each other.
fn group_rows(ordered: &[SpendingSeries]) -> Vec<CategoryGroupSeries> {
    let mut groups: Vec<CategoryGroupSeries> = Vec::new();
    for row in ordered {
        match groups.last_mut() {
            Some(last) if last.name == row.group => {
                last.values = last.values.iter().zip(&row.values).map(|(a, b)| a + b).collect();
                last.total += row.total;
                last.rows.push(row.clone());
            }
            _ => groups.push(CategoryGroupSeries {
                name: row.group.clone(),
                rows: vec![row.clone()],
                values: row.values.clone(),
                total: row.total,
                uncategorised: row.key.as_deref() == Some(UNCATEGORISED),
            }),
        }
    }
    groups
}

/// Spending per expense category and month, for the comparison of categories over time.
///
/// The same transactions as in [`spending_by_category`](super::spending_by_category): expense categories and
/// uncategorised outflows of budget accounts, without transfers. Categories without
/// spending in the period are not included.
pub fn compare_categories(
    conn: &Connection,
    user_id: i64,
    start: Date,
    end: Date,
) -> Result<SpendingComparison> {
    let period = Period::new(conn, user_id, start, end);
    let found = period.monthly_by_category()?;
    let grand_total: i64 = found.iter().map(|c| c.monthly.iter().sum::<i64>()).sum();
    let mut series: Vec<(SortKey, SpendingSeries)> = found
        .into_iter()
        .filter(|c| c.monthly.iter().any(|v| *v != 0))
        .map(|c| {
            let key = match c.category_id {
                None => UNCATEGORISED.to_string(),
                Some(id) => id.to_string(),
            };
            let series =
                period.grid.series(Some(key), c.name, c.group, c.monthly, grand_total, c.category_id);
            (c.sort_key, series)
        })
        .collect();
    series.sort_by(|a, b| a.0.cmp(&b.0));
    let ordered: Vec<SpendingSeries> = series.into_iter().map(|(_, s)| s).collect();
    let groups = group_rows(&ordered);
    Ok(period.grid.comparison(ordered, groups, None))
}

/// The counterparty comparison shows this number of counterparties. The rest is one row.
pub const MAX_COUNTERPARTIES: usize = 30;
pub const NO_COUNTERPARTY: &str = "(No counterparty)";

const SPENDING_FROM: &str = "FROM transactions t JOIN accounts a ON t.account_id = a.id \
    LEFT OUTER JOIN categories c ON t.category_id = c.id";

/// Spending per counterparty and month, for the comparison of counterparties over time.
///
/// The same transactions as in [`compare_categories`]. The rows are the `limit`
/// counterparties with the most spending, largest first. `other` is the sum of the
/// other counterparties. Thus the total is the same as in [`compare_categories`].
pub fn compare_counterparties(
    conn: &Connection,
    user_id: i64,
    start: Date,
    end: Date,
    limit: usize,
) -> Result<SpendingComparison> {
    let period = Period::new(conn, user_id, start, end);
    let monthly_by_name = period.monthly_by_counterparty()?;
    let main_categories = period.main_category_by_counterparty()?;
    let grand_total: i64 = monthly_by_name.values().map(|m| m.iter().sum::<i64>()).sum();
    let (top, rest) = top_and_other(monthly_by_name, limit);
    let grid = &period.grid;
    let shown: Vec<SpendingSeries> = top
        .into_iter()
        .map(|(name, monthly)| {
            let group = main_categories.get(&name).cloned().unwrap_or_default();
            let (key, label) = if name.is_empty() {
                (None, NO_COUNTERPARTY.to_string())
            } else {
                (Some(name.clone()), name)
            };
            grid.series(key, label, group, monthly, grand_total, None)
        })
        .collect();
    let other = (!rest.is_empty()).then(|| {
        let monthly = (0..grid.months.len()).map(|i| rest.iter().map(|(_, m)| m[i]).sum()).collect();
        grid.series(
            None,
            format!("Other counterparties ({})", rest.len()),
            String::new(),
            monthly,
            grand_total,
            None,
        )
    });
    Ok(grid.comparison(shown, Vec::new(), other))
}

/// A name and its spending in each month.
type NamedMonths = (String, Vec<i64>);

/// The `limit` rows with the most spending, largest first, and the other rows. Rows without spending are not
/// included. Rows with the same spending are in the order of their names.
fn top_and_other(
    monthly_by_name: HashMap<String, Vec<i64>>,
    limit: usize,
) -> (Vec<NamedMonths>, Vec<NamedMonths>) {
    let mut by_total: Vec<NamedMonths> =
        monthly_by_name.into_iter().filter(|(_, m)| m.iter().any(|v| *v != 0)).collect();
    by_total.sort_by(|a, b| {
        let (ta, tb) = (a.1.iter().sum::<i64>(), b.1.iter().sum::<i64>());
        tb.cmp(&ta).then_with(|| a.0.cmp(&b.0))
    });
    let rest = by_total.split_off(by_total.len().min(limit));
    (by_total, rest)
}

#[derive(Debug, Clone, Serialize)]
pub struct CounterpartyTotal {
    pub name: String,
    pub count: i64,
    pub total: i64,
}

/// The counterparties with the most spending in one category (`None`: uncategorised).
pub fn top_counterparties(
    conn: &Connection,
    user_id: i64,
    category_id: Option<i64>,
    start: Date,
    end: Date,
    limit: usize,
) -> Result<Vec<CounterpartyTotal>> {
    let category_filter = match category_id {
        None => "(t.category_id IS NULL AND t.amount_minor < 0)".to_string(),
        Some(id) => format!("t.category_id = {id}"),
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT t.counterparty, count(*), sum(t.amount_minor) \
         FROM transactions t JOIN accounts a ON t.account_id = a.id \
         WHERE {BUDGET_TX_FILTER} AND {category_filter} GROUP BY t.counterparty \
         ORDER BY sum(t.amount_minor) LIMIT {limit}"
    ))?;
    let rows = stmt.query_map(rusqlite::params_from_iter(period_params(user_id, start, end)), |row| {
        Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (name, count, amount) = row?;
        let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| "—".into());
        out.push(CounterpartyTotal { name, count, total: -amount });
    }
    Ok(out)
}

/// The spending of one counterparty, also if it is not in the comparison table.
///
/// `share` is the part of the spending of all counterparties. Return `None` if the
/// counterparty has no spending in the period.
pub fn counterparty_series(
    conn: &Connection,
    user_id: i64,
    counterparty: &str,
    start: Date,
    end: Date,
) -> Result<Option<SpendingSeries>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {MONTH_EXPR}, t.counterparty = ?4, sum(t.amount_minor) {SPENDING_FROM} \
         WHERE {BUDGET_TX_FILTER} AND {SPENDING_FILTER} GROUP BY {MONTH_EXPR}, t.counterparty = ?4"
    ))?;
    let grid = Grid::of(start, end);
    let index = grid.month_index();
    let mut monthly = vec![0; grid.months.len()];
    let mut grand_total = 0;
    let rows = stmt.query_map(params![user_id, date_text(start), date_text(end), counterparty], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?, row.get::<_, i64>(2)?))
    })?;
    for row in rows {
        let (month, selected, total) = row?;
        grand_total -= total;
        if selected && let Some(&i) = index.get(&parse_date(&month)) {
            monthly[i] -= total;
        }
    }
    if monthly.iter().all(|v| *v == 0) {
        return Ok(None);
    }
    Ok(Some(grid.series(
        Some(counterparty.to_string()),
        counterparty.to_string(),
        String::new(),
        monthly,
        grand_total,
        None,
    )))
}

#[derive(Debug, Clone, Serialize)]
pub struct CounterpartyCategory {
    pub category_id: Option<i64>,
    pub name: String,
    pub count: i64,
    pub total: i64,
}

/// The spending of one counterparty in each category, largest first.
pub fn counterparty_categories(
    conn: &Connection,
    user_id: i64,
    counterparty: &str,
    start: Date,
    end: Date,
) -> Result<Vec<CounterpartyCategory>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.category_id, c.name, count(*), sum(t.amount_minor) {SPENDING_FROM} \
         WHERE {BUDGET_TX_FILTER} AND {SPENDING_FILTER} AND t.counterparty = ?4 \
         GROUP BY t.category_id, c.name ORDER BY sum(t.amount_minor), c.name"
    ))?;
    let rows = stmt.query_map(params![user_id, date_text(start), date_text(end), counterparty], |row| {
        Ok((
            row.get::<_, Option<i64>>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (category_id, name, count, amount) = row?;
        out.push(CounterpartyCategory {
            category_id,
            name: name.unwrap_or_else(|| "Uncategorised".into()),
            count,
            total: -amount,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32) -> Date {
        crate::dates::ymd(y, m, 1).unwrap()
    }

    #[test]
    fn buckets() {
        assert_eq!(bucket_months(12), 1);
        assert_eq!(bucket_months(13), 3);
        assert_eq!(bucket_months(37), 12);
        assert_eq!(bucket_start(d(2026, 5), 3), d(2026, 4));
        assert_eq!(bucket_start(d(2026, 5), 12), d(2026, 1));
    }

    #[test]
    fn top_and_other_sorts_by_total_then_name() {
        let monthly: HashMap<String, Vec<i64>> = [
            ("b".to_string(), vec![50, 0]),
            ("a".to_string(), vec![0, 50]),
            ("big".to_string(), vec![100, 100]),
            ("refund".to_string(), vec![-10, 0]),
            ("none".to_string(), vec![0, 0]),
        ]
        .into();
        let (top, rest) = top_and_other(monthly, 2);
        let names = |rows: &[NamedMonths]| rows.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        assert_eq!(names(&top), ["big", "a"]);
        assert_eq!(names(&rest), ["b", "refund"]);
        let (top, rest) = top_and_other(HashMap::from([("x".to_string(), vec![1])]), 30);
        assert_eq!((top.len(), rest.len()), (1, 0));
    }

    #[test]
    fn rows_of_one_group_are_added() {
        let grid = Grid::of(d(2026, 1), d(2026, 2));
        let row = |key: &str, group: &str, monthly: Vec<i64>| {
            grid.series(Some(key.into()), key.into(), group.into(), monthly, 100, None)
        };
        let rows = [
            row("1", "Home", vec![10, 20]),
            row("2", "Home", vec![30, 40]),
            row(UNCATEGORISED, "Uncategorised", vec![0, 0]),
        ];
        let groups = group_rows(&rows);
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].name.as_str(), groups[0].total, groups[0].rows.len()), ("Home", 100, 2));
        assert_eq!(groups[0].values, vec![40, 60]);
        assert!(!groups[0].uncategorised && groups[1].uncategorised);
    }

    #[test]
    fn trends() {
        assert_eq!(trend(&[100, 100, 100, 200, 200, 200]), (Some(200), Some(100.0)));
        assert_eq!(trend(&[0, 0, 0, 200, 200, 200]), (Some(200), None));
        assert_eq!(trend(&[1, 2, 3]), (None, None));
    }
}
