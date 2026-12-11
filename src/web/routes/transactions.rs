//! Transactions: list, categorise, manual entry.

use std::collections::{BTreeMap, HashSet};

use super::redirect;
use super::reports::{calendar_years, year_range};
use crate::db::date_text;
use crate::models::{Account, CategoryGroup, Transaction, TransactionSource};
use crate::money::{exponent, parse_user_amount};
use crate::services::accounts::{self, ManualTransaction};
use crate::services::categorise::{self, owned_transaction};
use crate::services::{Error as ServiceError, transfers};
use crate::web::render::urlencode_pairs;
use crate::web::{AppError, Auth, Ctx, Params, ParamsExt, Response, Result, parse_iso_date};
use minijinja::context;
use minijinja::value::Value;

mod filter;

use filter::{CATEGORY_FILTERS, DIRECTIONS, FilterFields, ListFilter, currencies, list_filter};

pub const PAGE_SIZE: i64 = 100;

/// The sort orders of the transaction list. The empty value is the default.
const SORT_ORDERS: &[(&str, &str)] = &[
    ("", "Date, newest first"),
    ("amount_asc", "Amount, lowest first (largest outflows)"),
    ("amount_desc", "Amount, highest first (largest inflows)"),
    ("size_desc", "Amount without sign, largest first"),
];

/// Query parameters that the transaction list accepts. A redirect keeps only these.
const LIST_PARAMS: &[&str] = &[
    "account",
    "category",
    "uncategorised",
    "q",
    "direction",
    "min",
    "max",
    "from",
    "to",
    "page",
    "matched",
    "iban",
    "sort",
];

fn ordered_map(items: &[(&str, &str)]) -> Value {
    Value::from_pairs(items.iter().map(|(k, v)| (*k, *v)))
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

const FROM: &str = "FROM transactions t JOIN accounts a ON t.account_id = a.id";

fn count(ctx: &Ctx<'_>, filter: &ListFilter, extra: &str) -> Result<i64> {
    let sql = format!("SELECT count(*) {FROM} WHERE {}{extra}", filter.conditions.where_clause());
    Ok(ctx
        .db
        .query_row(&sql, rusqlite::params_from_iter(filter.conditions.values.iter()), |row| row.get(0))?)
}

/// The sort order of the transaction list. An unknown value: newest first.
///
/// The amounts are in minor units, and the currencies can have a different number of
/// decimal places. Thus the sort key changes each amount to the same scale (3 decimal
/// places). Transactions with the same amount are newest first.
fn order_by(ctx: &Ctx<'_>, auth: &Auth, sort: &str) -> Result<String> {
    let newest = "t.booking_date DESC, t.id DESC";
    if sort.is_empty() || !SORT_ORDERS.iter().any(|(k, _)| *k == sort) {
        return Ok(newest.into());
    }
    let factors: Vec<(String, i64)> = currencies(ctx, auth.user.id)?
        .into_iter()
        .filter(|c| exponent(c) != 2)
        .map(|c| {
            let factor = 10i64.pow(3 - exponent(&c));
            (c, factor)
        })
        .collect();
    let scale = if factors.is_empty() {
        "10".to_string()
    } else {
        let cases: String =
            factors.iter().map(|(c, f)| format!(" WHEN '{}' THEN {f}", c.replace('\'', "''"))).collect();
        format!("(CASE t.currency{cases} ELSE 10 END)")
    };
    let key = format!("(t.amount_minor * {scale})");
    Ok(match sort {
        "amount_asc" => format!("{key} ASC, {newest}"),
        "amount_desc" => format!("{key} DESC, {newest}"),
        _ => format!("abs({key}) DESC, {newest}"),
    })
}

/// The values of a transaction for the templates.
fn tx_view(tx: &Transaction, account: Option<&Account>) -> Value {
    let tx_value = crate::web::ser(tx);
    let account = account.map(|a| context! { id => a.id, name => a.name.clone(), on_budget => a.on_budget });
    context! { ..context! { account => account }, ..tx_value }
}

pub fn transactions_page(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.auth()?;
    let query = ctx.query.clone();
    let mut fields = FilterFields::read(&query)?;
    let mut sort = query.text("sort", 20)?;
    let page = query.int("page")?.unwrap_or(1);
    if !(1..=100_000).contains(&page) {
        return Err(AppError::Invalid);
    }
    let show_iban = query.boolean("iban", false)?;
    // The parameters of older links. They are the same as `category=uncategorised` and
    // `category=matched`.
    if query.boolean("uncategorised", false)? {
        fields.category = "uncategorised".into();
    } else if query.boolean("matched", false)? {
        fields.category = "matched".into();
    }
    let found = list_filter(ctx, auth.user.id, &fields)?;
    let total = count(ctx, &found, "")?;
    // The transactions that "Select all matching transactions" changes.
    let selectable = count(ctx, &found, " AND a.on_budget = 1")?;
    let sql = format!(
        "SELECT {} {FROM} WHERE {} ORDER BY {} LIMIT {PAGE_SIZE} OFFSET {}",
        Transaction::COLUMNS.replace("transactions.", "t."),
        found.conditions.where_clause(),
        order_by(ctx, &auth, &sort)?,
        (page - 1) * PAGE_SIZE
    );
    let mut stmt = ctx.db.prepare(&sql)?;
    let items: Vec<Transaction> = stmt
        .query_map(rusqlite::params_from_iter(found.conditions.values.iter()), Transaction::from_row)?
        .collect::<rusqlite::Result<_>>()?;
    let account_list = accounts::list_accounts(ctx.db, auth.user.id, true)?;
    let by_id: BTreeMap<i64, &Account> = account_list.iter().map(|a| (a.id, a)).collect();
    let mut partners = BTreeMap::new();
    let ids: Vec<i64> = items.iter().map(|t| t.id).collect();
    for (tx_id, partner) in transfers::partners(ctx.db, &ids)? {
        let account = match by_id.get(&partner.tx.account_id) {
            Some(a) => Some((*a).clone()),
            None => Account::get(ctx.db, partner.tx.account_id)?,
        };
        partners.insert(
            tx_id,
            context! { tx => tx_view(&partner.tx, account.as_ref()), method => partner.method.as_str() },
        );
    }
    let groups = CategoryGroup::list(ctx.db, auth.user.id)?;
    if !SORT_ORDERS.iter().any(|(k, _)| *k == sort) {
        sort.clear();
    }
    // Display options, not filters: "Remove the filters" keeps them.
    let mut display: Vec<(String, String)> = Vec::new();
    if !sort.is_empty() {
        display.push(("sort".into(), sort.clone()));
    }
    if show_iban {
        display.push(("iban".into(), "true".into()));
    }
    let all_params: Vec<(String, String)> = found.params.iter().chain(display.iter()).cloned().collect();
    let mut return_params = all_params.clone();
    return_params.push(("page".into(), page.to_string()));
    let views: Vec<Value> = items.iter().map(|t| tx_view(t, by_id.get(&t.account_id).copied())).collect();
    let account_views: Vec<Value> = account_list
        .iter()
        .map(|a| context! { id => a.id, name => a.name.clone(), closed => a.closed })
        .collect();
    // A link for each calendar year. The link keeps the other filters.
    let other_params: Vec<(String, String)> =
        all_params.iter().filter(|(k, _)| k != "from" && k != "to").cloned().collect();
    let data_range = crate::services::reports::transaction_date_range(ctx.db, auth.user.id)?;
    let years: Vec<Value> = calendar_years(data_range, crate::dates::today())
        .into_iter()
        .map(|year| {
            let (start, end) = year_range(year);
            let mut pairs = vec![("from".to_string(), date_text(start)), ("to".to_string(), date_text(end))];
            pairs.extend(other_params.iter().cloned());
            context! {
                year => year,
                href => format!("/transactions?{}", urlencode_pairs(&pairs)),
                current => found.date_from == date_text(start) && found.date_to == date_text(end),
            }
        })
        .collect();
    let filter_params = Value::from_pairs(found.params.iter().map(|(k, v)| (k.clone(), v.clone())));
    ctx.render(
        Some(&auth),
        "transactions.html",
        200,
        context! {
            transactions => views,
            partners => Value::from_pairs(partners),
            total => total,
            page => page,
            pages => ((total + PAGE_SIZE - 1) / PAGE_SIZE).max(1),
            query_string => urlencode_pairs(&all_params),
            filters_active => !found.params.is_empty(),
            display_query => urlencode_pairs(&display),
            show_iban => show_iban,
            sort => sort,
            sort_orders => ordered_map(SORT_ORDERS),
            return_to => format!("/transactions?{}", urlencode_pairs(&return_params)),
            accounts => account_views,
            groups => crate::web::ser(&groups),
            filter_account => fields.account,
            filter_category => found.category,
            category_filters => ordered_map(CATEGORY_FILTERS),
            q => fields.q,
            filter_direction => found.direction,
            directions => ordered_map(DIRECTIONS),
            amount_min => found.amount_min,
            amount_max => found.amount_max,
            date_from => found.date_from,
            date_to => found.date_to,
            filter_error => found.error,
            filter_params => filter_params,
            years => years,
            selectable => selectable,
            today => crate::dates::format(crate::dates::today(), "%Y-%m-%d"),
        },
    )
}

/// Go back to the transaction list with the same filters.
///
/// The redirect target is always the local path `/transactions`. Only known query
/// parameters are copied from `return_to`. This prevents an open redirect.
fn back(return_to: &str) -> Result<Response> {
    let without_fragment = return_to.split('#').next().unwrap_or("");
    let query = without_fragment.split_once('?').map_or("", |(_, q)| q);
    let params: Vec<(String, String)> = Params::from_query(query)
        .pairs
        .into_iter()
        .filter(|(k, v)| !v.is_empty() && LIST_PARAMS.contains(&k.as_str()))
        .collect();
    let query = urlencode_pairs(&params);
    redirect(&if query.is_empty() { "/transactions".to_string() } else { format!("/transactions?{query}") })
}

fn return_to(form: &Params) -> Result<String> {
    Ok(form.get("return_to").map(str::to_string).unwrap_or_else(|| "/transactions".into()))
        .and_then(|v| if v.chars().count() > 500 { Err(AppError::Invalid) } else { Ok(v) })
}

pub fn set_category(ctx: &mut Ctx<'_>, tx_id: Result<i64>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let form = ctx.form()?;
    let category_id = form.text("category_id", 20)?;
    let target = return_to(form)?;
    let tx = owned_transaction(ctx.db, auth.user.id, tx_id?)?;
    if category_id == "transfer" {
        categorise::mark_transfer(ctx.db, tx.id)?;
        return back(&target);
    }
    let parsed = if category_id.is_empty() {
        Ok(None)
    } else {
        crate::web::parse_int(&category_id).map(Some).ok_or(())
    };
    let result = match parsed {
        Err(()) => Err(ServiceError::service("The category is not valid.")),
        Ok(id) => categorise::set_category(ctx.db, &tx, id),
    };
    match result {
        Ok(Some(partner)) => {
            let account = Account::get(ctx.db, partner.account_id)?.map(|a| a.name).unwrap_or_default();
            ctx.flash(
                &auth,
                &format!(
                    "This transaction and the transaction of {} on '{account}' are not a transfer any \
                     more. Give a category to the other transaction too.",
                    crate::dates::format(partner.booking_date, "%d.%m.%Y")
                ),
                false,
            )?;
        }
        Ok(None) => {}
        Err(ServiceError::Service(message)) => ctx.flash(&auth, &message, true)?,
        Err(other) => return Err(other.into()),
    }
    back(&target)
}

/// The new category of "Change the category" for the selected transactions.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Transfer,
    Uncategorised,
    /// A category of the user.
    Category(i64),
    /// The form value is not a category.
    NotValid,
}

/// Read the new category from the form value: a category ID, `none` (uncategorised) or `transfer`. A category
/// ID of an other user: [`AppError::NotFound`].
fn target_category(ctx: &Ctx<'_>, user_id: i64, category_id: &str) -> Result<Target> {
    Ok(match category_id {
        "transfer" => Target::Transfer,
        "none" => Target::Uncategorised,
        id if is_digits(id) => {
            let id = id.parse().map_err(|_| AppError::NotFound)?;
            Target::Category(categorise::owned_category(ctx.db, user_id, id)?.id)
        }
        _ => Target::NotValid,
    })
}

/// The transactions to change, or the message that tells why the function changes nothing.
enum Selection {
    Rows(Vec<Transaction>),
    Refused(String),
}

/// The transactions of budget accounts that agree with the filters. `expected` is the number of these
/// transactions that the page showed. If the number is different now, the selection is refused.
fn selected_by_filter(
    ctx: &Ctx<'_>,
    user_id: i64,
    fields: &FilterFields,
    expected: Option<i64>,
) -> Result<Selection> {
    let found = list_filter(ctx, user_id, fields)?;
    if let Some(error) = found.error {
        return Ok(Selection::Refused(error));
    }
    let sql = format!(
        "SELECT {} {FROM} WHERE {} AND a.on_budget = 1 ORDER BY t.id",
        Transaction::COLUMNS.replace("transactions.", "t."),
        found.conditions.where_clause()
    );
    let mut stmt = ctx.db.prepare(&sql)?;
    let rows: Vec<Transaction> = stmt
        .query_map(rusqlite::params_from_iter(found.conditions.values.iter()), Transaction::from_row)?
        .collect::<rusqlite::Result<_>>()?;
    if Some(rows.len() as i64) != expected {
        return Ok(Selection::Refused(
            "The matching transactions changed after the page was shown. Nothing is changed. \
             Examine the list and do the change again."
                .into(),
        ));
    }
    Ok(Selection::Rows(rows))
}

/// The transactions with the IDs `tx_ids`, in the order of their IDs. A transaction of an other user:
/// [`AppError::NotFound`].
fn selected_by_ids(ctx: &Ctx<'_>, user_id: i64, tx_ids: &[i64]) -> Result<Selection> {
    let mut ids: Vec<i64> = Vec::new();
    for id in tx_ids {
        if !ids.contains(id) {
            ids.push(*id);
        }
    }
    if ids.len() > PAGE_SIZE as usize {
        return Ok(Selection::Refused(format!("Select a maximum of {PAGE_SIZE} transactions.")));
    }
    let mut rows = Vec::new();
    for id in &ids {
        match Transaction::get(ctx.db, *id)? {
            Some(tx) if tx.user_id == user_id => rows.push(tx),
            _ => return Err(AppError::NotFound),
        }
    }
    rows.sort_by_key(|t| t.id);
    Ok(Selection::Rows(rows))
}

/// Give the category `target` (or "Transfer") to each transaction. Return a message.
fn assign_category(ctx: &Ctx<'_>, selected: &[Transaction], target: Target) -> Result<String> {
    let category = match target {
        Target::NotValid => return Err(AppError::Invalid),
        Target::Category(id) => Some(id),
        Target::Transfer | Target::Uncategorised => None,
    };
    let selected_ids: HashSet<i64> = selected.iter().map(|t| t.id).collect();
    let mut changed = 0;
    let mut tracking = 0;
    let mut partners = HashSet::new();
    for tx in selected {
        let on_budget = Account::get(ctx.db, tx.account_id)?.is_some_and(|a| a.on_budget);
        if !on_budget {
            tracking += 1;
            continue;
        }
        if target == Target::Transfer {
            categorise::mark_transfer(ctx.db, tx.id)?;
        } else {
            // Read the transaction again: an earlier change can change it.
            let current = Transaction::get(ctx.db, tx.id)?.ok_or(AppError::NotFound)?;
            if let Some(partner) = categorise::set_category(ctx.db, &current, category)?
                && !selected_ids.contains(&partner.id)
            {
                partners.insert(partner.id);
            }
        }
        changed += 1;
    }
    let mut messages = vec![format!("The category of {changed} transactions is changed.")];
    if tracking > 0 {
        messages.push(format!("{tracking} transactions are in tracking accounts. They have no category."));
    }
    if !partners.is_empty() {
        messages.push(format!(
            "{} other transactions are not transfers any more. Give a category to them too. \
             Select 'Uncategorised' in the category filter.",
            partners.len()
        ));
    }
    Ok(messages.join(" "))
}

/// Give one category to the selected transactions.
///
/// `category_id` is a category ID, `none` (uncategorised) or `transfer`. The changes
/// are the same as the changes of [`set_category`] for each transaction. Transactions
/// in tracking accounts have no category. The function does not change them.
///
/// With `scope=all`, the function ignores `tx_id`. It changes all the transactions of
/// budget accounts that agree with the filters (`account` to `max`, the same as the
/// transaction list). `expected` is the number of these transactions that the page
/// showed. If the number is different now, the function changes nothing.
pub fn set_category_bulk(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let form = ctx.form()?.clone();
    let tx_ids: Vec<i64> = form
        .all("tx_id")
        .iter()
        .map(|v| crate::web::parse_int(v).ok_or(AppError::Invalid))
        .collect::<Result<_>>()?;
    let category_id = form.text("category_id", 20)?;
    let target_url = return_to(&form)?;
    let scope = form.text("scope", 10)?;
    let expected = form.optional_id("expected")?;
    let fields = FilterFields::read(&form)?;

    let target = target_category(ctx, auth.user.id, &category_id)?;
    if target == Target::NotValid {
        ctx.flash(&auth, "Select a category.", true)?;
        return back(&target_url);
    }
    let selection = if scope == "all" {
        selected_by_filter(ctx, auth.user.id, &fields, expected)?
    } else {
        selected_by_ids(ctx, auth.user.id, &tx_ids)?
    };
    let message = match selection {
        Selection::Refused(message) => message,
        Selection::Rows(rows) if rows.is_empty() => "Select one or more transactions.".into(),
        Selection::Rows(rows) => {
            let message = assign_category(ctx, &rows, target)?;
            ctx.flash(&auth, &message, false)?;
            return back(&target_url);
        }
    };
    ctx.flash(&auth, &message, true)?;
    back(&target_url)
}

pub fn set_memo(ctx: &mut Ctx<'_>, tx_id: Result<i64>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let form = ctx.form()?;
    let memo = form.text("memo", 500)?;
    let target = return_to(form)?;
    let tx = owned_transaction(ctx.db, auth.user.id, tx_id?)?;
    ctx.db
        .execute("UPDATE transactions SET memo = ?1 WHERE id = ?2", rusqlite::params![memo.trim(), tx.id])?;
    back(&target)
}

pub fn delete_transaction(ctx: &mut Ctx<'_>, tx_id: Result<i64>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let target = return_to(ctx.form()?)?;
    let tx = owned_transaction(ctx.db, auth.user.id, tx_id?)?;
    if tx.source != TransactionSource::Manual {
        ctx.flash(&auth, "You can only delete transactions that you added manually.", true)?;
    } else {
        transfers::before_delete(ctx.db, tx.id)?;
        ctx.db.execute("DELETE FROM transactions WHERE id = ?1", [tx.id])?;
        ctx.flash(&auth, "The transaction is deleted.", false)?;
    }
    back(&target)
}

pub fn add_transaction(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let form = ctx.form()?;
    let account_id = form.required_int("account_id")?;
    let booking_date = parse_iso_date(&form.required("booking_date", 10)?).ok_or(AppError::Invalid)?;
    let amount = form.required("amount", 32)?;
    let direction = form.required("direction", 10)?;
    if direction != "outflow" && direction != "inflow" {
        return Err(AppError::Invalid);
    }
    let counterparty = form.text("counterparty", 140)?;
    let memo = form.text("memo", 500)?;
    let category_id = form.text("category_id", 20)?;
    let account = accounts::get_account(ctx.db, auth.user.id, account_id)?;
    let result =
        parse_user_amount(&amount, &account.currency).map_err(ServiceError::from).and_then(|value| {
            let value = if direction == "outflow" { -value.abs() } else { value.abs() };
            let manual = ManualTransaction {
                booking_date,
                amount_minor: value,
                counterparty: &counterparty,
                memo: &memo,
                category_id: if is_digits(&category_id) { category_id.parse().ok() } else { None },
            };
            accounts::add_manual_transaction(ctx.db, &account, &manual)
        });
    match result {
        Ok(_) => {
            ctx.flash(&auth, "The transaction is added.", false)?;
            redirect(&format!("/transactions?account={}", account.id))
        }
        Err(ServiceError::Service(message)) => {
            ctx.flash(&auth, &message, true)?;
            redirect("/transactions")
        }
        Err(other) => Err(other.into()),
    }
}
