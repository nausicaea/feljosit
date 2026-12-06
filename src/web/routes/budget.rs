//! The budget page.

use minijinja::context;

use super::redirect;
use crate::money::parse_user_amount;
use crate::services::Error as ServiceError;
use crate::services::budget::{self, AutoAssign, BudgetFilter, add_months, month_param, month_start};
use crate::web::{AppError, Auth, Ctx, ParamsExt, Response, Result, parse_int};

fn today() -> crate::dates::Date {
    crate::dates::today()
}

/// The filter of a request. An unknown filter is not valid.
fn filter(value: &str) -> Result<BudgetFilter> {
    BudgetFilter::parse(value).ok_or(AppError::Invalid)
}

/// The URL of the budget page. It uses only parsed values, never raw request values.
fn budget_url(month: crate::dates::Date, filter: BudgetFilter) -> String {
    match filter {
        BudgetFilter::All => format!("/budget?month={}", month_param(month)),
        other => format!("/budget?month={}&filter={}", month_param(month), other.as_str()),
    }
}

pub fn budget_page(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.auth()?;
    let month = ctx.query.text("month", 7)?;
    let selected = budget::parse_month(Some(&month), today()).unwrap_or_else(|_| month_start(today()));
    let active = filter(&ctx.query.text("filter", 20)?)?;
    let mut data = budget::month_budget(ctx.db, auth.user.id, selected)?;
    let filters: Vec<_> = data
        .filter_counts()
        .into_iter()
        .map(|(f, count)| {
            context! {
                label => f.label(),
                count => count,
                active => f == active,
                url => budget_url(selected, f),
            }
        })
        .collect();
    data.retain(active);
    let methods: Vec<_> = data
        .auto_assign_totals()
        .into_iter()
        .map(|(m, total)| {
            context! {
                value => m.as_str(),
                label => m.label(),
                total => total,
                // The two reset methods remove money from many categories.
                confirm => matches!(m, AutoAssign::ResetAvailable | AutoAssign::ResetAssigned),
            }
        })
        .collect();
    let currency = ctx.settings().budget_currency.clone();
    ctx.render(
        Some(&auth),
        "budget.html",
        200,
        context! {
            data => crate::web::ser(&data),
            month_param => month_param(selected),
            filter => active.as_str(),
            filters => filters,
            methods => methods,
            shown => data.rows().count(),
            exponent => crate::money::exponent(&currency),
            previous => budget_url(add_months(selected, -1), active),
            next => budget_url(add_months(selected, 1), active),
        },
    )
}

fn valid_month_syntax(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes[4] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..].iter().all(u8::is_ascii_digit)
}

/// The month and the filter of a form. Return the month and the URL to go back to.
fn form_month(ctx: &mut Ctx<'_>) -> Result<(crate::dates::Date, BudgetFilter, String)> {
    let form = ctx.form()?;
    let month = form.required("month", 7)?;
    if !valid_month_syntax(&month) {
        return Err(AppError::Invalid);
    }
    let active = filter(&form.text("filter", 20)?)?;
    let selected = budget::parse_month(Some(&month), today()).unwrap_or_else(|_| month_start(today()));
    // Build the redirect only from the parsed values, never from the raw form values.
    Ok((selected, active, budget_url(selected, active)))
}

/// Go back to the budget page: to the category if the change is done, else with
/// the message of the error.
fn back(
    ctx: &Ctx<'_>,
    auth: &Auth,
    target: &str,
    result: crate::services::Result<crate::models::Category>,
) -> Result<Response> {
    match result {
        // The anchor uses the ID from the database, not the form value.
        Ok(category) => redirect(&format!("{target}#cat-{}", category.id)),
        Err(ServiceError::Service(message)) => {
            ctx.flash(auth, &message, true)?;
            redirect(target)
        }
        Err(other) => Err(other.into()),
    }
}

/// Parse an amount of the form. An empty value is `None`.
fn form_amount(ctx: &mut Ctx<'_>) -> Result<crate::services::Result<Option<i64>>> {
    let amount = ctx.form()?.required("amount", 32)?;
    let currency = ctx.settings().budget_currency.clone();
    let amount = amount.trim();
    if amount.is_empty() {
        return Ok(Ok(None));
    }
    Ok(parse_user_amount(amount, &currency).map(Some).map_err(ServiceError::from))
}

pub fn assign(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let category_id = ctx.form()?.required_int("category_id")?;
    let (selected, _, target) = form_month(ctx)?;
    let result = form_amount(ctx)?
        .and_then(|value| budget::assign(ctx.db, auth.user.id, category_id, selected, value.unwrap_or(0)));
    back(ctx, &auth, &target, result)
}

/// Set the monthly target of a category. An empty amount removes the target.
pub fn set_target(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let category_id = ctx.form()?.required_int("category_id")?;
    let (_, _, target) = form_month(ctx)?;
    let result =
        form_amount(ctx)?.and_then(|value| budget::set_target(ctx.db, auth.user.id, category_id, value));
    back(ctx, &auth, &target, result)
}

/// Apply an Auto-Assign method to the selected categories, or else to all the
/// categories of the filter.
pub fn auto_assign(ctx: &mut Ctx<'_>) -> Result<Response> {
    let auth = ctx.csrf_auth()?;
    let (selected, active, target) = form_month(ctx)?;
    let form = ctx.form()?;
    let method = AutoAssign::parse(&form.text("method", 30)?).ok_or(AppError::Invalid)?;
    let ids = form.all("category_id");
    if ids.len() > 10_000 {
        return Err(AppError::Invalid);
    }
    let ids: Vec<i64> =
        ids.into_iter().map(|id| parse_int(id).ok_or(AppError::Invalid)).collect::<Result<_>>()?;
    let (message, error) = match budget::auto_assign(ctx.db, auth.user.id, selected, method, active, &ids) {
        Ok(0) => (format!("\"{}\" changed no category.", method.label()), false),
        Ok(1) => (format!("\"{}\" changed 1 category.", method.label()), false),
        Ok(n) => (format!("\"{}\" changed {n} categories.", method.label()), false),
        Err(ServiceError::Service(message)) => (message, true),
        Err(other) => return Err(other.into()),
    };
    ctx.flash(&auth, &message, error)?;
    redirect(&target)
}
