//! The colour theme.

use crate::common::TestApp;

#[test]
fn theme_switch() {
    let test = TestApp::new();
    let (mut http, _) = test.anna();
    // The default is automatic: no attribute, "Automatic" is selected.
    let page = http.get("/reports?period=6m").text();
    assert!(page.contains(r#"<html lang="en">"#));
    assert!(page.contains(r#"<option value="auto" selected>Automatic</option>"#));
    assert!(page.contains(r#"name="return_to" value="/reports?period=6m""#));

    let response = http.post_no_follow("/theme", &[("theme", "dark"), ("return_to", "/reports?period=6m")]);
    assert_eq!(response.status, 303);
    assert_eq!(response.location(), "/reports?period=6m");
    let cookie = response.header("set-cookie").unwrap();
    assert!(cookie.starts_with("feljosit_theme=dark;") && cookie.contains("HttpOnly"), "{cookie}");
    let page = http.get("/reports?period=6m").text();
    assert!(page.contains(r#"<html lang="en" data-theme="dark">"#));
    assert!(page.contains(r#"<option value="dark" selected>Dark</option>"#));

    // "Automatic" deletes the cookie.
    http.post_no_follow("/theme", &[("theme", "auto"), ("return_to", "/budget")]);
    assert!(http.get("/budget").text().contains(r#"<html lang="en">"#));

    // Unknown values and addresses of other sites.
    assert_eq!(http.post_no_follow("/theme", &[("theme", "pink"), ("return_to", "/budget")]).status, 422);
    let response =
        http.post_no_follow("/theme", &[("theme", "light"), ("return_to", "https://example.com/")]);
    assert_eq!(response.location(), "/budget");
    assert_eq!(http.get_no_follow("/theme").status, 405);
}

#[test]
fn theme_switch_without_login() {
    let test = TestApp::new();
    test.create_user("anna");
    let mut http = test.client();
    assert!(http.get("/login").text().contains(r#"action="/theme""#));
    let response = http.post_no_follow("/theme", &[("theme", "light"), ("return_to", "/login")]);
    assert_eq!(response.location(), "/login");
    assert!(http.get("/login").text().contains(r#"data-theme="light""#));
}

#[test]
fn theme_switch_refuses_other_sites() {
    let test = TestApp::new();
    let mut http = test.client();
    let response = http.post_with_headers(
        "/theme",
        &[("theme", "dark"), ("return_to", "/login")],
        &[("origin", "https://evil.example")],
    );
    assert_eq!(response.status, 403);
    assert!(response.header("set-cookie").is_none());
}

/// The dark colours are in two blocks of the style sheet: for "Automatic" with a dark
/// operating system, and for "Dark". The two blocks must be the same.
#[test]
fn dark_theme_blocks_agree() {
    let css = std::fs::read_to_string("static/app.css").unwrap();
    let block = |start: &str| -> Vec<String> {
        let rest = &css[css.find(start).expect(start) + start.len()..];
        rest[..rest.find('}').unwrap()]
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    };
    let automatic = block(":root:not([data-theme=\"light\"]) {");
    let dark = block(":root[data-theme=\"dark\"] {");
    assert!(automatic.len() > 10);
    assert_eq!(automatic, dark);
}
