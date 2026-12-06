//! Envelope budgeting ("give every franc a job").
//!
//! The rules follow the YNAB method:
//!
//! * Income goes to *Ready to Assign*. An income transaction is a transaction in a
//!   budget account with a category of the kind `income`.
//! * The user assigns money from *Ready to Assign* to expense categories for a month.
//! * `available = available of the previous month (if positive) + assigned + activity`.
//! * A positive *available* value rolls over to the next month.
//! * A negative *available* value (overspending) does not roll over. The application
//!   subtracts it from *Ready to Assign* in the next month.
//! * Transfers and transactions in tracking accounts do not change the budget.
//!
//! A category can have a monthly target: the amount that the user wants to assign
//! to it each month. The filters and the Auto-Assign methods of the budget page use
//! the target and the history of the category (see [`AutoAssign`]).

use crate::dates::{self, Date};
use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::categorise::owned_category;
use super::{Error, Result};
use crate::db::{date_text, parse_date};
use crate::models::{Category, CategoryGroup, CategoryKind};

pub const MAX_ASSIGNMENT: i64 = 10_000_000_000_000;

pub fn month_start(value: Date) -> Date {
    dates::first_of_month(value)
}

pub fn add_months(value: Date, months: i32) -> Date {
    dates::from_month_index(dates::month_index(value) + months).expect("The month is valid")
}

/// The last day of the month of `month`.
pub fn last_day_of_month(month: Date) -> Date {
    dates::last_of_month(month)
}

pub fn month_param(value: Date) -> String {
    crate::dates::format(value, "%Y-%m")
}

/// Parse a month (`YYYY-MM`). An empty value gives the month of `default`.
pub fn parse_month(text: Option<&str>, default: Date) -> Result<Date> {
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return Ok(month_start(default));
    };
    let invalid = || Error::service("The month must have the format YYYY-MM.");
    let (year, month) = text.split_once('-').ok_or_else(invalid)?;
    let parse = |s: &str| {
        let s = s.trim();
        let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse::<i32>().ok()
    };
    let (year, month) = (parse(year).ok_or_else(invalid)?, parse(month).ok_or_else(invalid)?);
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return Err(invalid());
    }
    crate::dates::ymd(year, month as u32, 1).ok_or_else(invalid)
}

/// The number of months before the selected month for the averages.
pub const AVERAGE_MONTHS: i32 = 12;

#[derive(Debug, Clone, Serialize)]
pub struct CategoryRow {
    pub category_id: i64,
    pub name: String,
    pub assigned: i64,
    pub activity: i64,
    pub available: i64,
    /// The monthly target, if the category has one.
    pub target: Option<i64>,
    /// The amount that is necessary to assign the target this month.
    pub underfunded: i64,
    /// The amount above the target that the user can remove from "Assigned".
    pub overfunded: i64,
    pub assigned_last_month: i64,
    pub spent_last_month: i64,
    pub average_assigned: i64,
    pub average_spent: i64,
    /// The change of "Assigned" for each Auto-Assign method (key: [`AutoAssign::as_str`]).
    pub changes: BTreeMap<&'static str, i64>,
}

impl CategoryRow {
    /// The new assigned amount with the Auto-Assign `method`.
    pub fn auto_assigned(&self, method: AutoAssign) -> i64 {
        match method {
            AutoAssign::Underfunded => self.assigned + self.underfunded,
            AutoAssign::AssignedLastMonth => self.assigned_last_month,
            AutoAssign::SpentLastMonth => self.spent_last_month,
            AutoAssign::AverageAssigned => self.average_assigned,
            AutoAssign::AverageSpent => self.average_spent,
            AutoAssign::ReduceOverfunding => self.assigned - self.overfunded,
            AutoAssign::ResetAvailable => self.assigned - self.available,
            AutoAssign::ResetAssigned => 0,
        }
    }

    /// The change of the assigned amount with the Auto-Assign `method`.
    pub fn change(&self, method: AutoAssign) -> i64 {
        self.auto_assigned(method) - self.assigned
    }
}

/// A filter of the categories on the budget page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum BudgetFilter {
    All,
    Underfunded,
    Overfunded,
    MoneyAvailable,
    Overspent,
}

impl BudgetFilter {
    pub const ALL: [BudgetFilter; 5] = [
        BudgetFilter::All,
        BudgetFilter::Underfunded,
        BudgetFilter::Overfunded,
        BudgetFilter::MoneyAvailable,
        BudgetFilter::Overspent,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            BudgetFilter::All => "all",
            BudgetFilter::Underfunded => "underfunded",
            BudgetFilter::Overfunded => "overfunded",
            BudgetFilter::MoneyAvailable => "available",
            BudgetFilter::Overspent => "overspent",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BudgetFilter::All => "All",
            BudgetFilter::Underfunded => "Underfunded",
            BudgetFilter::Overfunded => "Overfunded",
            BudgetFilter::MoneyAvailable => "Money available",
            BudgetFilter::Overspent => "Overspent",
        }
    }

    /// Parse a filter. An empty value gives `All`.
    pub fn parse(text: &str) -> Option<BudgetFilter> {
        if text.is_empty() {
            return Some(BudgetFilter::All);
        }
        BudgetFilter::ALL.into_iter().find(|f| f.as_str() == text)
    }

    pub fn matches(self, row: &CategoryRow) -> bool {
        match self {
            BudgetFilter::All => true,
            BudgetFilter::Underfunded => row.underfunded > 0,
            BudgetFilter::Overfunded => row.overfunded > 0,
            BudgetFilter::MoneyAvailable => row.available > 0,
            BudgetFilter::Overspent => row.available < 0,
        }
    }
}

/// A method that calculates the assigned amounts of categories for a month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AutoAssign {
    /// Assign the missing part of the monthly target.
    Underfunded,
    /// Assign the same amount as in the previous month.
    AssignedLastMonth,
    /// Assign the amount that the category spent in the previous month.
    SpentLastMonth,
    /// Assign the average assigned amount of the previous months.
    AverageAssigned,
    /// Assign the average spent amount of the previous months.
    AverageSpent,
    /// Remove the assigned amount above the target, but only available money.
    ReduceOverfunding,
    /// Change the assigned amount so that "Available" becomes zero.
    ResetAvailable,
    /// Set the assigned amount to zero.
    ResetAssigned,
}

impl AutoAssign {
    pub const ALL: [AutoAssign; 8] = [
        AutoAssign::Underfunded,
        AutoAssign::AssignedLastMonth,
        AutoAssign::SpentLastMonth,
        AutoAssign::AverageAssigned,
        AutoAssign::AverageSpent,
        AutoAssign::ReduceOverfunding,
        AutoAssign::ResetAvailable,
        AutoAssign::ResetAssigned,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            AutoAssign::Underfunded => "underfunded",
            AutoAssign::AssignedLastMonth => "assigned-last-month",
            AutoAssign::SpentLastMonth => "spent-last-month",
            AutoAssign::AverageAssigned => "average-assigned",
            AutoAssign::AverageSpent => "average-spent",
            AutoAssign::ReduceOverfunding => "reduce-overfunding",
            AutoAssign::ResetAvailable => "reset-available",
            AutoAssign::ResetAssigned => "reset-assigned",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AutoAssign::Underfunded => "Underfunded",
            AutoAssign::AssignedLastMonth => "Assigned last month",
            AutoAssign::SpentLastMonth => "Spent last month",
            AutoAssign::AverageAssigned => "Average assigned",
            AutoAssign::AverageSpent => "Average spent",
            AutoAssign::ReduceOverfunding => "Reduce overfunding",
            AutoAssign::ResetAvailable => "Reset available amounts",
            AutoAssign::ResetAssigned => "Reset assigned amounts",
        }
    }

    pub fn parse(text: &str) -> Option<AutoAssign> {
        AutoAssign::ALL.into_iter().find(|m| m.as_str() == text)
    }
}

/// Divide and round half away from zero.
fn average(sum: i64, count: i64) -> i64 {
    if count <= 0 {
        return 0;
    }
    let half = count / 2;
    if sum >= 0 { (sum + half) / count } else { (sum - half) / count }
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupRows {
    pub group_id: i64,
    pub name: String,
    pub rows: Vec<CategoryRow>,
    pub assigned: i64,
    pub activity: i64,
    pub available: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonthBudget {
    pub month: Date,
    pub ready_to_assign: i64,
    pub income: i64,
    pub assigned: i64,
    pub activity: i64,
    pub overspent_last_month: i64,
    pub groups: Vec<GroupRows>,
    pub uncategorised_count: i64,
}

type ByCategoryMonth = HashMap<(i64, Date), i64>;

/// Return (assigned, expense activity, income) per (category, month) / month.
fn monthly(
    conn: &Connection,
    user_id: i64,
) -> Result<(ByCategoryMonth, ByCategoryMonth, HashMap<Date, i64>)> {
    let mut stmt = conn.prepare(
        "SELECT t.category_id, c.kind, date(t.booking_date, 'start of month'), sum(t.amount_minor) \
         FROM transactions t JOIN accounts a ON t.account_id = a.id \
         JOIN categories c ON t.category_id = c.id \
         WHERE t.user_id = ?1 AND a.on_budget = 1 AND t.is_transfer = 0 \
         GROUP BY t.category_id, c.kind, date(t.booking_date, 'start of month')",
    )?;
    let rows = stmt.query_map([user_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, CategoryKind>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
        ))
    })?;
    let mut activity = HashMap::new();
    let mut income: HashMap<Date, i64> = HashMap::new();
    for row in rows {
        let (category_id, kind, month, total) = row?;
        let month = parse_date(&month);
        if kind == CategoryKind::Income {
            *income.entry(month).or_default() += total;
        } else {
            activity.insert((category_id, month), total);
        }
    }
    let mut stmt =
        conn.prepare("SELECT category_id, month, amount_minor FROM budget_assignments WHERE user_id = ?1")?;
    let rows = stmt.query_map([user_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?))
    })?;
    let mut assigned = HashMap::new();
    for row in rows {
        let (category_id, month, amount) = row?;
        assigned.insert((category_id, parse_date(&month)), amount);
    }
    Ok((assigned, activity, income))
}

/// The monthly targets of the categories of a user.
fn targets(conn: &Connection, user_id: i64) -> Result<HashMap<i64, i64>> {
    let mut stmt =
        conn.prepare("SELECT category_id, amount_minor FROM category_targets WHERE user_id = ?1")?;
    let rows = stmt.query_map([user_id], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn month_budget(conn: &Connection, user_id: i64, month: Date) -> Result<MonthBudget> {
    let month = month_start(month);
    let (assigned, activity, income) = monthly(conn, user_id)?;
    let targets = targets(conn, user_id)?;
    let groups = CategoryGroup::list(conn, user_id)?;
    let expense_categories: Vec<&Category> =
        groups.iter().flat_map(|g| g.categories.iter()).filter(|c| c.kind == CategoryKind::Expense).collect();
    let first = assigned
        .keys()
        .map(|(_, m)| *m)
        .chain(activity.keys().map(|(_, m)| *m))
        .chain(income.keys().copied())
        .min()
        .unwrap_or(month)
        .min(month);

    let mut available: HashMap<i64, i64> = HashMap::new();
    let mut ready: i64 = 0;
    let mut overspent_previous: i64 = 0;
    let mut current = first;
    while current <= month {
        ready += income.get(&current).copied().unwrap_or(0) + overspent_previous;
        let mut overspent_this = 0;
        for category in &expense_categories {
            let carry = available.get(&category.id).copied().unwrap_or(0).max(0);
            let a = assigned.get(&(category.id, current)).copied().unwrap_or(0);
            let act = activity.get(&(category.id, current)).copied().unwrap_or(0);
            let value = carry + a + act;
            available.insert(category.id, value);
            ready -= a;
            if value < 0 {
                overspent_this += value;
            }
        }
        if current == month {
            break;
        }
        overspent_previous = overspent_this;
        current = add_months(current, 1);
    }

    // Money that the user assigned to future months is not ready to assign now.
    ready -= assigned.iter().filter(|((_, m), _)| *m > month).map(|(_, a)| a).sum::<i64>();

    // The months for the averages: up to AVERAGE_MONTHS before `month`, but not
    // before the first month with data.
    let previous = add_months(month, -1);
    let history: Vec<Date> =
        (1..=AVERAGE_MONTHS).map(|back| add_months(month, -back)).filter(|m| *m >= first).collect();
    let count = history.len() as i64;
    let row = |c: &Category| {
        let value = |map: &ByCategoryMonth, m: Date| map.get(&(c.id, m)).copied().unwrap_or(0);
        let assigned_now = value(&assigned, month);
        let available_now = available.get(&c.id).copied().unwrap_or(0);
        let target = targets.get(&c.id).copied();
        let mut row = CategoryRow {
            category_id: c.id,
            name: c.name.clone(),
            assigned: assigned_now,
            activity: value(&activity, month),
            available: available_now,
            target,
            underfunded: target.map_or(0, |t| (t - assigned_now).max(0)),
            overfunded: target.map_or(0, |t| (assigned_now - t).max(0).min(available_now.max(0))),
            assigned_last_month: value(&assigned, previous),
            spent_last_month: (-value(&activity, previous)).max(0),
            average_assigned: average(history.iter().map(|m| value(&assigned, *m)).sum(), count),
            average_spent: average(history.iter().map(|m| -value(&activity, *m)).sum(), count).max(0),
            changes: BTreeMap::new(),
        };
        row.changes = AutoAssign::ALL.into_iter().map(|m| (m.as_str(), row.change(m))).collect();
        row
    };

    let mut group_rows = Vec::new();
    for group in &groups {
        let rows: Vec<CategoryRow> = group
            .categories
            .iter()
            .filter(|c| c.kind == CategoryKind::Expense && !c.hidden)
            .map(row)
            .collect();
        if !rows.is_empty() {
            group_rows.push(GroupRows {
                group_id: group.id,
                name: group.name.clone(),
                assigned: rows.iter().map(|r| r.assigned).sum(),
                activity: rows.iter().map(|r| r.activity).sum(),
                available: rows.iter().map(|r| r.available).sum(),
                rows,
            });
        }
    }

    let uncategorised: i64 = conn.query_row(
        "SELECT count(t.id) FROM transactions t JOIN accounts a ON t.account_id = a.id \
         WHERE t.user_id = ?1 AND a.on_budget = 1 AND t.category_id IS NULL AND t.is_transfer = 0",
        [user_id],
        |row| row.get(0),
    )?;
    Ok(MonthBudget {
        month,
        ready_to_assign: ready,
        income: income.get(&month).copied().unwrap_or(0),
        assigned: group_rows.iter().map(|g| g.assigned).sum(),
        activity: group_rows.iter().map(|g| g.activity).sum(),
        overspent_last_month: overspent_previous,
        groups: group_rows,
        uncategorised_count: uncategorised,
    })
}

impl MonthBudget {
    /// All the category rows of the month.
    pub fn rows(&self) -> impl Iterator<Item = &CategoryRow> {
        self.groups.iter().flat_map(|g| g.rows.iter())
    }

    /// The number of categories for each filter.
    pub fn filter_counts(&self) -> Vec<(BudgetFilter, usize)> {
        BudgetFilter::ALL.into_iter().map(|f| (f, self.rows().filter(|r| f.matches(r)).count())).collect()
    }

    /// Keep only the categories that match `filter`, and the groups that keep a
    /// category. The totals of the groups and of the month do not change.
    pub fn retain(&mut self, filter: BudgetFilter) {
        for group in &mut self.groups {
            group.rows.retain(|r| filter.matches(r));
        }
        self.groups.retain(|g| !g.rows.is_empty());
    }

    /// The total change of "Assigned" for each Auto-Assign method.
    pub fn auto_assign_totals(&self) -> Vec<(AutoAssign, i64)> {
        AutoAssign::ALL.into_iter().map(|m| (m, self.rows().map(|r| r.change(m)).sum())).collect()
    }
}

/// Apply an Auto-Assign method to the categories of a month.
///
/// If `selected` is not empty, the method changes only these categories. Else it
/// changes all the categories that match `filter`. Hidden categories do not change.
/// Return the number of changed categories.
pub fn auto_assign(
    conn: &Connection,
    user_id: i64,
    month: Date,
    method: AutoAssign,
    filter: BudgetFilter,
    selected: &[i64],
) -> Result<usize> {
    let data = month_budget(conn, user_id, month)?;
    let selected: HashSet<i64> = selected.iter().copied().collect();
    let changes: Vec<(i64, i64)> = data
        .rows()
        .filter(|r| if selected.is_empty() { filter.matches(r) } else { selected.contains(&r.category_id) })
        .filter(|r| r.change(method) != 0)
        .map(|r| (r.category_id, r.auto_assigned(method)))
        .collect();
    // Examine all the amounts first: the method changes all the categories or none.
    if changes.iter().any(|(_, amount)| amount.abs() > MAX_ASSIGNMENT) {
        return Err(Error::service("The amount is too large."));
    }
    for (category_id, amount) in &changes {
        assign(conn, user_id, *category_id, data.month, *amount)?;
    }
    Ok(changes.len())
}

/// Set or remove (`None`) the monthly target of a category. Return the category.
pub fn set_target(
    conn: &Connection,
    user_id: i64,
    category_id: i64,
    amount_minor: Option<i64>,
) -> Result<Category> {
    let category = owned_category(conn, user_id, category_id)?;
    if category.kind != CategoryKind::Expense {
        return Err(Error::service("Only expense categories can have a target."));
    }
    match amount_minor {
        Some(amount) if amount < 0 => return Err(Error::service("The target must not be negative.")),
        Some(amount) if amount > MAX_ASSIGNMENT => return Err(Error::service("The amount is too large.")),
        Some(amount) if amount > 0 => {
            conn.execute(
                "INSERT INTO category_targets (category_id, user_id, amount_minor) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (category_id) DO UPDATE SET amount_minor = excluded.amount_minor",
                params![category_id, user_id, amount],
            )?;
        }
        _ => {
            conn.execute(
                "DELETE FROM category_targets WHERE category_id = ?1 AND user_id = ?2",
                params![category_id, user_id],
            )?;
        }
    }
    Ok(category)
}

/// Set the assigned amount of a category for a month. Return the category.
pub fn assign(
    conn: &Connection,
    user_id: i64,
    category_id: i64,
    month: Date,
    amount_minor: i64,
) -> Result<Category> {
    let category = owned_category(conn, user_id, category_id)?;
    if category.kind != CategoryKind::Expense {
        return Err(Error::service("You can only assign money to expense categories."));
    }
    if amount_minor.abs() > MAX_ASSIGNMENT {
        return Err(Error::service("The amount is too large."));
    }
    let month = date_text(month_start(month));
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM budget_assignments WHERE category_id = ?1 AND month = ?2",
            params![category_id, month],
            |row| row.get(0),
        )
        .optional()?;
    match existing {
        Some(id) => {
            conn.execute(
                "UPDATE budget_assignments SET amount_minor = ?1 WHERE id = ?2",
                params![amount_minor, id],
            )?;
        }
        None => {
            conn.execute(
                "INSERT INTO budget_assignments (user_id, category_id, month, amount_minor) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![user_id, category_id, month, amount_minor],
            )?;
        }
    }
    Ok(category)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> Date {
        crate::dates::ymd(y, m, day).unwrap()
    }

    #[test]
    fn months() {
        assert_eq!(add_months(d(2026, 1, 1), -1), d(2025, 12, 1));
        assert_eq!(add_months(d(2026, 12, 1), 1), d(2027, 1, 1));
        assert_eq!(add_months(d(2026, 3, 1), -15), d(2024, 12, 1));
        assert_eq!(last_day_of_month(d(2024, 2, 1)), d(2024, 2, 29));
    }

    #[test]
    fn averages_round_half_away_from_zero() {
        assert_eq!(average(5, 2), 3);
        assert_eq!(average(-5, 2), -3);
        assert_eq!(average(4, 3), 1);
        assert_eq!(average(7, 0), 0);
    }

    #[test]
    fn filters_and_methods_parse() {
        for f in BudgetFilter::ALL {
            assert_eq!(BudgetFilter::parse(f.as_str()), Some(f));
        }
        assert_eq!(BudgetFilter::parse(""), Some(BudgetFilter::All));
        assert_eq!(BudgetFilter::parse("snoozed"), None);
        for m in AutoAssign::ALL {
            assert_eq!(AutoAssign::parse(m.as_str()), Some(m));
        }
        assert_eq!(AutoAssign::parse(""), None);
    }

    #[test]
    fn parse_months() {
        let today = d(2026, 11, 26);
        assert_eq!(parse_month(None, today).unwrap(), d(2026, 11, 1));
        assert_eq!(parse_month(Some("2026-02"), today).unwrap(), d(2026, 2, 1));
        assert!(parse_month(Some("2026-13"), today).is_err());
        assert!(parse_month(Some("abc"), today).is_err());
    }
}
