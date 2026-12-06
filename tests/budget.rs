//! Tests of the envelope budget.

mod common;

use common::*;
use feljosit::models::{Account, AccountType};
use feljosit::services::accounts::{self, NewAccount};
use feljosit::services::budget::{self, AutoAssign, BudgetFilter, CategoryRow, MonthBudget};

fn setup() -> (rusqlite::Connection, feljosit::models::User, Account) {
    let (conn, user) = database_with_user();
    let account = plain_account(&conn, &user, "Private", AccountType::Checking, "CHF");
    (conn, user, account)
}

fn jan() -> feljosit::dates::Date {
    date(2026, 1, 1)
}

fn row(data: &MonthBudget, category_id: i64) -> CategoryRow {
    data.groups.iter().flat_map(|g| g.rows.iter()).find(|r| r.category_id == category_id).cloned().unwrap()
}

#[test]
fn income_goes_to_ready_to_assign() {
    let (conn, user, account) = setup();
    manual_tx(&conn, &account, date(2026, 1, 25), 500000, Some(category_id(&conn, &user, "Salary")));
    let data = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(data.ready_to_assign, 500000);
    assert_eq!(data.income, 500000);
}

#[test]
fn assign_and_rollover() {
    let (conn, user, account) = setup();
    let (salary, food) = (category_id(&conn, &user, "Salary"), category_id(&conn, &user, "Groceries"));
    manual_tx(&conn, &account, date(2026, 1, 5), 100000, Some(salary));
    budget::assign(&conn, user.id, food, jan(), 60000).unwrap();
    manual_tx(&conn, &account, date(2026, 1, 10), -45000, Some(food));
    let january = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(january.ready_to_assign, 40000);
    assert_eq!(row(&january, food).available, 15000);
    assert_eq!(row(&january, food).activity, -45000);
    // The positive available amount rolls over.
    let february = budget::month_budget(&conn, user.id, date(2026, 2, 1)).unwrap();
    assert_eq!(row(&february, food).available, 15000);
    assert_eq!(row(&february, food).assigned, 0);
    assert_eq!(february.ready_to_assign, 40000);
}

#[test]
fn overspending_reduces_next_month() {
    let (conn, user, account) = setup();
    let (salary, food) = (category_id(&conn, &user, "Salary"), category_id(&conn, &user, "Groceries"));
    manual_tx(&conn, &account, date(2026, 1, 5), 100000, Some(salary));
    budget::assign(&conn, user.id, food, jan(), 10000).unwrap();
    manual_tx(&conn, &account, date(2026, 1, 10), -25000, Some(food));
    let january = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(row(&january, food).available, -15000);
    assert_eq!(january.ready_to_assign, 90000);
    let february = budget::month_budget(&conn, user.id, date(2026, 2, 1)).unwrap();
    // The negative amount does not roll over in the category ...
    assert_eq!(row(&february, food).available, 0);
    // ... but it reduces Ready to Assign.
    assert_eq!(february.ready_to_assign, 75000);
    assert_eq!(february.overspent_last_month, -15000);
    assert_eq!(budget::month_budget(&conn, user.id, date(2026, 3, 1)).unwrap().ready_to_assign, 75000);
}

#[test]
fn future_assignments_reduce_ready_to_assign() {
    let (conn, user, account) = setup();
    let (salary, food) = (category_id(&conn, &user, "Salary"), category_id(&conn, &user, "Groceries"));
    manual_tx(&conn, &account, date(2026, 1, 5), 100000, Some(salary));
    budget::assign(&conn, user.id, food, date(2026, 3, 1), 30000).unwrap();
    assert_eq!(budget::month_budget(&conn, user.id, jan()).unwrap().ready_to_assign, 70000);
}

#[test]
fn reassign_overwrites() {
    let (conn, user, _) = setup();
    let food = category_id(&conn, &user, "Groceries");
    budget::assign(&conn, user.id, food, jan(), 100).unwrap();
    budget::assign(&conn, user.id, food, jan(), 200).unwrap();
    assert_eq!(row(&budget::month_budget(&conn, user.id, jan()).unwrap(), food).assigned, 200);
}

#[test]
fn cannot_assign_to_income() {
    let (conn, user, _) = setup();
    assert!(budget::assign(&conn, user.id, category_id(&conn, &user, "Salary"), jan(), 100).is_err());
}

#[test]
fn tracking_accounts_and_transfers_do_not_change_budget() {
    let (conn, user) = database_with_user();
    let mut new = NewAccount::new("3a", AccountType::Pillar3a, "CHF");
    new.starting_balance_minor = 5000000;
    new.starting_date = Some(jan());
    let tracking = accounts::create_account(&conn, user.id, &new).unwrap();
    assert!(!tracking.on_budget);
    let data = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(data.ready_to_assign, 0);
    assert_eq!(data.uncategorised_count, 0);
}

#[test]
fn uncategorised_count() {
    let (conn, user, account) = setup();
    manual_tx(&conn, &account, date(2026, 1, 5), -100, None);
    assert_eq!(budget::month_budget(&conn, user.id, jan()).unwrap().uncategorised_count, 1);
}

#[test]
fn month_helpers() {
    assert_eq!(budget::add_months(date(2026, 12, 1), 1), date(2027, 1, 1));
    assert_eq!(budget::add_months(date(2026, 1, 1), -1), date(2025, 12, 1));
    assert_eq!(budget::parse_month(Some("2026-07"), jan()).unwrap(), date(2026, 7, 1));
    assert!(budget::parse_month(Some("July"), jan()).is_err());
}

#[test]
fn targets_give_underfunded_and_overfunded() {
    let (conn, user, account) = setup();
    let (salary, food, rent) = (
        category_id(&conn, &user, "Salary"),
        category_id(&conn, &user, "Groceries"),
        category_id(&conn, &user, "Rent and service charges"),
    );
    manual_tx(&conn, &account, date(2026, 1, 5), 500000, Some(salary));
    budget::set_target(&conn, user.id, food, Some(60000)).unwrap();
    budget::set_target(&conn, user.id, rent, Some(150000)).unwrap();
    budget::assign(&conn, user.id, food, jan(), 20000).unwrap();
    budget::assign(&conn, user.id, rent, jan(), 180000).unwrap();
    manual_tx(&conn, &account, date(2026, 1, 10), -170000, Some(rent));
    let data = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(row(&data, food).target, Some(60000));
    assert_eq!(row(&data, food).underfunded, 40000);
    assert_eq!(row(&data, food).overfunded, 0);
    // 30000 above the target, but only 10000 is still available.
    assert_eq!(row(&data, rent).overfunded, 10000);
    assert!(BudgetFilter::Underfunded.matches(&row(&data, food)));
    assert!(BudgetFilter::Overfunded.matches(&row(&data, rent)));
    assert!(!BudgetFilter::Overspent.matches(&row(&data, rent)));

    assert_eq!(
        budget::auto_assign(&conn, user.id, jan(), AutoAssign::Underfunded, BudgetFilter::All, &[]).unwrap(),
        1
    );
    assert_eq!(
        budget::auto_assign(&conn, user.id, jan(), AutoAssign::ReduceOverfunding, BudgetFilter::All, &[])
            .unwrap(),
        1
    );
    let data = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(row(&data, food).assigned, 60000);
    assert_eq!(row(&data, rent).assigned, 170000);
    assert_eq!(row(&data, rent).available, 0);

    // An empty or zero target removes the target.
    budget::set_target(&conn, user.id, food, None).unwrap();
    budget::set_target(&conn, user.id, rent, Some(0)).unwrap();
    let data = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!(row(&data, food).target, None);
    assert_eq!(row(&data, rent).target, None);
}

#[test]
fn target_errors() {
    let (conn, user, _) = setup();
    let food = category_id(&conn, &user, "Groceries");
    assert!(budget::set_target(&conn, user.id, food, Some(-1)).is_err());
    assert!(budget::set_target(&conn, user.id, food, Some(budget::MAX_ASSIGNMENT + 1)).is_err());
    assert!(budget::set_target(&conn, user.id, category_id(&conn, &user, "Salary"), Some(100)).is_err());
}

#[test]
fn history_methods() {
    let (conn, user, account) = setup();
    let food = category_id(&conn, &user, "Groceries");
    budget::assign(&conn, user.id, food, date(2025, 12, 1), 30000).unwrap();
    budget::assign(&conn, user.id, food, jan(), 50000).unwrap();
    manual_tx(&conn, &account, date(2025, 12, 10), -20000, Some(food));
    manual_tx(&conn, &account, date(2026, 1, 10), -45001, Some(food));
    let february = date(2026, 2, 1);
    let data = budget::month_budget(&conn, user.id, february).unwrap();
    let r = row(&data, food);
    assert_eq!(r.assigned_last_month, 50000);
    assert_eq!(r.spent_last_month, 45001);
    // Two months of data: the averages do not count the months before them.
    assert_eq!(r.average_assigned, 40000);
    assert_eq!(r.average_spent, 32501);
    // Available: 10000 from December + 50000 - 45001.
    assert_eq!(r.available, 14999);
    assert_eq!(r.changes["reset-available"], -14999);

    let apply =
        |method| budget::auto_assign(&conn, user.id, february, method, BudgetFilter::All, &[]).unwrap();
    let assigned = || row(&budget::month_budget(&conn, user.id, february).unwrap(), food).assigned;
    apply(AutoAssign::AverageSpent);
    assert_eq!(assigned(), 32501);
    apply(AutoAssign::SpentLastMonth);
    assert_eq!(assigned(), 45001);
    apply(AutoAssign::AssignedLastMonth);
    assert_eq!(assigned(), 50000);
    apply(AutoAssign::AverageAssigned);
    assert_eq!(assigned(), 40000);
    apply(AutoAssign::ResetAvailable);
    assert_eq!(row(&budget::month_budget(&conn, user.id, february).unwrap(), food).available, 0);
    apply(AutoAssign::ResetAssigned);
    assert_eq!(assigned(), 0);
    // No change: no category changes.
    assert_eq!(apply(AutoAssign::ResetAssigned), 0);
}

#[test]
fn auto_assign_uses_the_selection_or_the_filter() {
    let (conn, user, _) = setup();
    let (food, rent) =
        (category_id(&conn, &user, "Groceries"), category_id(&conn, &user, "Rent and service charges"));
    budget::set_target(&conn, user.id, food, Some(100)).unwrap();
    budget::set_target(&conn, user.id, rent, Some(200)).unwrap();
    // The selection: only the rent changes.
    let changed =
        budget::auto_assign(&conn, user.id, jan(), AutoAssign::Underfunded, BudgetFilter::All, &[rent])
            .unwrap();
    assert_eq!(changed, 1);
    let data = budget::month_budget(&conn, user.id, jan()).unwrap();
    assert_eq!((row(&data, food).assigned, row(&data, rent).assigned), (0, 200));
    // The filter: only the categories with available money change.
    let changed = budget::auto_assign(
        &conn,
        user.id,
        jan(),
        AutoAssign::ResetAssigned,
        BudgetFilter::MoneyAvailable,
        &[],
    )
    .unwrap();
    assert_eq!(changed, 1);
    assert_eq!(row(&budget::month_budget(&conn, user.id, jan()).unwrap(), rent).assigned, 0);
}

#[test]
fn auto_assign_ignores_categories_of_other_users() {
    let (conn, user, _) = setup();
    let other = feljosit::services::users::create_user(&conn, "bert", common::PASSWORD).unwrap();
    let their_food = category_id(&conn, &other, "Groceries");
    budget::assign(&conn, other.id, their_food, jan(), 5000).unwrap();
    let changed = budget::auto_assign(
        &conn,
        user.id,
        jan(),
        AutoAssign::ResetAssigned,
        BudgetFilter::All,
        &[their_food],
    )
    .unwrap();
    assert_eq!(changed, 0);
    assert_eq!(row(&budget::month_budget(&conn, other.id, jan()).unwrap(), their_food).assigned, 5000);
    assert!(budget::set_target(&conn, user.id, their_food, Some(100)).is_err());
}

#[test]
fn retain_keeps_the_totals_of_the_groups() {
    let (conn, user, _) = setup();
    let food = category_id(&conn, &user, "Groceries");
    budget::assign(&conn, user.id, food, jan(), 100).unwrap();
    let mut data = budget::month_budget(&conn, user.id, jan()).unwrap();
    let counts = data.filter_counts();
    assert_eq!(counts.iter().find(|(f, _)| *f == BudgetFilter::MoneyAvailable).unwrap().1, 1);
    let assigned = data.assigned;
    data.retain(BudgetFilter::MoneyAvailable);
    assert_eq!(data.rows().count(), 1);
    assert_eq!(data.groups.len(), 1);
    assert_eq!(data.groups[0].assigned, 100);
    assert_eq!(data.assigned, assigned);
}
