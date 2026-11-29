//! The colour theme: automatic (the setting of the operating system), light or dark.
//!
//! The choice is in a cookie. Thus it is the same for all users of one browser, and
//! the login page uses it too. The server writes the theme into each page. Thus the
//! page has the correct colours before the style sheet loads.

use super::redirect;
use crate::web::{AppError, Cookie, Ctx, ParamsExt, Response, Result, THEME_COOKIE};

/// The themes that the cookie can have. No cookie: automatic.
pub const THEMES: &[&str] = &["light", "dark"];

/// The cookie stays for one year.
const THEME_MAX_AGE: i64 = 365 * 24 * 60 * 60;

/// The theme of the request, or `None` for automatic.
pub fn current(ctx: &Ctx<'_>) -> Option<String> {
    ctx.req.cookie(THEME_COOKIE).filter(|v| THEMES.contains(&v.as_str()))
}

/// A local path to go back to. Other values (for example an address of a different
/// site) give the budget page. This prevents an open redirect.
fn local_path(value: &str) -> &str {
    let safe = value.starts_with('/')
        && !value.starts_with("//")
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
        && value.chars().count() <= 2000;
    if safe { value } else { "/budget" }
}

/// Save the theme and go back to the page.
///
/// The change needs no login: the login page has the theme too. A request from a
/// different site is refused, as for the other forms.
pub fn set_theme(ctx: &mut Ctx<'_>) -> Result<Response> {
    if !ctx.origin_ok() {
        return Err(AppError::Csrf);
    }
    let form = ctx.form()?;
    let theme = form.text("theme", 10)?;
    let target = local_path(form.get("return_to").unwrap_or("")).to_string();
    let secure = ctx.settings().secure_cookies;
    let mut response = redirect(&target)?;
    match theme.as_str() {
        "auto" => response.delete_cookie(THEME_COOKIE, "/", secure),
        value if THEMES.contains(&value) => response.set_cookie(&Cookie {
            name: THEME_COOKIE,
            value,
            max_age: THEME_MAX_AGE,
            path: "/",
            secure,
        }),
        _ => return Err(AppError::Invalid),
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::local_path;

    #[test]
    fn only_local_paths() {
        assert_eq!(local_path("/reports?period=year"), "/reports?period=year");
        assert_eq!(local_path("/login"), "/login");
        for value in ["", "https://example.com/", "//example.com/", "/\\example.com", "budget", "/a\nb"] {
            assert_eq!(local_path(value), "/budget", "{value:?}");
        }
    }
}
