//! The security controls: cookies, headers, hosts, CSRF, body sizes, redirects, escaping and the access to
//! the data of other users.

use crate::common::{FilePart, PASSWORD, TestApp, csrf_from, fixture};

#[test]
fn pages_need_login() {
    let test = TestApp::new();
    test.create_user("anna");
    let mut client = test.client();
    for path in ["/budget", "/accounts", "/transactions", "/import", "/categories", "/reports"] {
        let response = client.get_no_follow(path);
        assert_eq!(response.status, 303, "{path}");
        assert_eq!(response.location(), "/login");
    }
}

#[test]
fn login_needs_csrf_cookie() {
    let test = TestApp::new();
    test.create_user("anna");
    let mut client = test.client();
    let response =
        client.post("/login", &[("username", "anna"), ("password", PASSWORD), ("csrf_token", "forged")]);
    assert_eq!(response.status, 400);
}

#[test]
fn session_cookie_flags() {
    let test = TestApp::new();
    test.create_user("anna");
    let mut client = test.client();
    let page = client.get("/login");
    let response = client.post_no_follow(
        "/login",
        &[("username", "anna"), ("password", PASSWORD), ("csrf_token", &csrf_from(&page.text()))],
    );
    let cookie = response.header("set-cookie").unwrap().to_lowercase();
    assert!(cookie.starts_with("feljosit_session="));
    assert!(cookie.contains("httponly"));
    assert!(cookie.contains("samesite=strict"));
    assert!(!cookie.contains("secure"));
}

#[test]
fn secure_cookies_and_hsts_behind_a_proxy() {
    let test = TestApp::with_settings(|s| s.secure_cookies = true);
    test.create_user("anna");
    let mut client = test.client();
    let page = client.get("/login");
    assert_eq!(page.header("strict-transport-security"), Some("max-age=31536000"));
    let response = client.post_no_follow(
        "/login",
        &[("username", "anna"), ("password", PASSWORD), ("csrf_token", &csrf_from(&page.text()))],
    );
    assert!(response.header("set-cookie").unwrap().contains("; Secure"));
}

#[test]
fn security_headers() {
    let test = TestApp::new();
    let (mut http, _) = test.anna();
    let response = http.get("/budget");
    let csp = response.header("content-security-policy").unwrap();
    assert!(csp.contains("default-src 'none'"));
    assert!(csp.contains("script-src 'self'"));
    assert!(csp.contains("frame-ancestors 'none'"));
    assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    // "no-referrer" makes browsers send "Origin: null". This breaks the Origin check.
    assert_eq!(response.header("referrer-policy"), Some("same-origin"));
}

#[test]
fn static_files() {
    let test = TestApp::new();
    let mut client = test.client();
    let response = client.get("/static/app.css");
    assert_eq!(response.status, 200);
    assert!(response.header("content-type").unwrap().starts_with("text/css"));
    assert_eq!(response.header("cache-control"), None);
    assert_eq!(client.get("/static/app.js").status, 200);
    assert_eq!(client.get("/static/icon.svg").status, 200);
    assert_eq!(client.get("/static/../Cargo.toml").status, 404);
    assert_eq!(client.get("/healthz").text(), "ok");
}

#[test]
fn no_api_docs() {
    let test = TestApp::new();
    let mut client = test.client();
    for path in ["/docs", "/redoc", "/openapi.json"] {
        assert_eq!(client.get(path).status, 404);
    }
}

#[test]
fn unknown_host_refused() {
    // DNS rebinding protection.
    let test = TestApp::new();
    let mut client = test.client();
    client.host = "attacker.example".into();
    assert_eq!(client.get("/login").status, 400);
    client.host = "127.0.0.1:8765".into();
    assert_eq!(client.get_no_follow("/login").status, 303); // No user: the setup page.
    client.host = "[::1]:8765".into();
    assert_eq!(client.get_no_follow("/login").status, 303);
}

#[test]
fn post_without_csrf_token_refused() {
    let test = TestApp::new();
    let (mut http, _) = test.anna();
    let response = http.post("/accounts", &[("name", "X"), ("account_type", "cash")]);
    assert_eq!(response.status, 403);
    let response =
        http.post("/accounts", &[("name", "X"), ("account_type", "cash"), ("csrf_token", "wrong")]);
    assert_eq!(response.status, 403);
}

#[test]
fn cross_origin_post_refused() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let form = [("name", "X"), ("account_type", "cash"), ("csrf_token", token.as_str())];
    let response = http.post_with_headers("/accounts", &form, &[("Origin", "http://evil.example")]);
    assert_eq!(response.status, 403);
    let response = http.post_with_headers("/accounts", &form, &[("Origin", "null")]);
    assert_eq!(response.status, 403);
    let response = http.post_with_headers("/accounts", &form, &[("Origin", "http://127.0.0.1")]);
    assert_eq!(response.status, 303);
}

#[test]
fn body_size_limit() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let big = vec![b'x'; 11 * 1024 * 1024];
    let response = http.post_files(
        "/import",
        &[("csrf_token", &token)],
        &[FilePart { field: "statement", filename: "big.xml", content_type: "application/xml", data: &big }],
    );
    assert_eq!(response.status, 413);
}

#[test]
fn html_is_escaped() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.add_account(&token, &[("name", "<script>alert(1)</script>")]);
    let page = http.get("/accounts").text();
    assert!(!page.contains("<script>alert(1)</script>"));
    assert!(page.contains("&lt;script&gt;"));
}

#[test]
fn users_cannot_see_or_change_data_of_other_users() {
    let test = TestApp::new();
    test.create_user("anna");
    test.create_user("bob");
    let (mut anna, anna_token) = test.login("anna");
    let (mut bob, bob_token) = test.login("bob");
    anna.add_account(&anna_token, &[("name", "Anna secret account"), ("iban", "CH8900235000012345678")]);
    anna.import_fixture(&anna_token, "camt053_v04_private.xml", "");
    let anna_id: i64 = test.scalar("SELECT id FROM users WHERE username = 'anna'");
    let account: i64 = test.scalar(&format!("SELECT id FROM accounts WHERE user_id = {anna_id}"));
    let tx: i64 = test.scalar(&format!("SELECT id FROM transactions WHERE user_id = {anna_id}"));
    let category: i64 = test.scalar(&format!("SELECT id FROM categories WHERE user_id = {anna_id}"));

    assert!(!bob.get("/accounts").text().contains("Anna secret account"));
    assert!(!bob.get(&format!("/transactions?account={account}")).text().contains("Muster AG"));
    let category_text = category.to_string();
    let cases: Vec<(String, Vec<(&str, &str)>)> = vec![
        (format!("/accounts/{account}/close"), vec![]),
        (format!("/accounts/{account}/edit"), vec![]),
        (format!("/transactions/{tx}/category"), vec![("category_id", "")]),
        (format!("/transactions/{tx}/memo"), vec![("memo", "hacked")]),
        (format!("/categories/{category}/rename"), vec![("name", "hacked")]),
        (
            "/budget/assign".into(),
            vec![("category_id", &category_text), ("month", "2026-10"), ("amount", "1")],
        ),
    ];
    for (path, data) in cases {
        let mut form = vec![("csrf_token", bob_token.as_str())];
        form.extend(data);
        let response = if path.ends_with("/edit") { bob.get(&path) } else { bob.post(&path, &form) };
        assert_eq!(response.status, 404, "{path}");
    }
    // Bob cannot import into the account of Anna.
    let response = bob.import(&bob_token, "s.xml", &fixture("camt053_v08_savings.xml"), &account.to_string());
    assert_eq!(response.status, 404);
}

#[test]
fn open_redirect_prevented() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.add_account(&token, &[("name", "Cash"), ("account_type", "cash")]);
    let response = http.post(
        "/transactions",
        &[
            ("csrf_token", &token),
            ("account_id", "1"),
            ("booking_date", "2026-01-01"),
            ("amount", "5"),
            ("direction", "outflow"),
        ],
    );
    assert_eq!(response.status, 200);
    let response = http.post_no_follow(
        "/transactions/1/memo",
        &[("csrf_token", &token), ("memo", "x"), ("return_to", "//evil.example/")],
    );
    assert_eq!(response.location(), "/transactions");
    for (target, expected) in [
        ("https://evil.example/transactions?q=a", "/transactions?q=a"),
        ("/transactions?account=1&next=//evil&page=2", "/transactions?account=1&page=2"),
        ("/\\evil.example", "/transactions"),
    ] {
        let response = http.post_no_follow(
            "/transactions/1/memo",
            &[("csrf_token", &token), ("memo", "x"), ("return_to", target)],
        );
        assert_eq!(response.location(), expected, "{target}");
    }
}

#[test]
fn validation_error_does_not_echo_input() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let response =
        http.post("/accounts", &[("csrf_token", &token), ("name", "x"), ("account_type", "<b>evil</b>")]);
    assert_eq!(response.status, 422);
    assert!(!response.text().contains("evil"));
}

#[test]
fn every_form_has_a_csrf_token() {
    // Each POST form must contain a non-empty CSRF token (regression test).
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.add_account(&token, &[("iban", "CH8900235000012345678")]);
    http.import_fixture(&token, "camt053_v04_private.xml", "");
    for path in ["/budget", "/accounts", "/transactions", "/import", "/categories", "/settings"] {
        let html = http.get(path).text();
        let forms: Vec<&str> = html
            .split(r#"<form method="post""#)
            .skip(1)
            .map(|f| f.split("</form>").next().unwrap())
            // The theme form also works without a login. It uses only the Origin check
            // (see `theme_switch_refuses_other_sites`).
            .filter(|f| !f.starts_with(r#" action="/theme""#))
            .collect();
        assert!(!forms.is_empty(), "{path}");
        for form in forms {
            assert!(
                form.contains(&format!(r#"name="csrf_token" value="{token}""#)),
                "{path}: {}",
                &form[..form.len().min(200)]
            );
        }
    }
}

#[test]
fn head_and_wrong_methods() {
    let test = TestApp::new();
    let mut client = test.client();
    let response = client.send("HEAD", "/healthz", &[], Vec::new());
    assert_eq!(response.status, 200);
    assert!(response.body.is_empty());
    assert_eq!(client.send("DELETE", "/budget", &[], Vec::new()).status, 405);
}

#[test]
fn only_the_import_accepts_large_bodies() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let large = "x".repeat(100 * 1024);
    // Without a login.
    let mut anonymous = test.client();
    let response = anonymous.post_no_follow("/login", &[("username", "anna"), ("password", &large)]);
    assert_eq!(response.status, 413);
    // With a login, for a form that is not the import.
    let response = http.post_no_follow("/transactions/1/memo", &[("csrf_token", &token), ("memo", &large)]);
    assert_eq!(response.status, 413);
    // The import accepts a file that is larger than the limit for other forms.
    let response = http.import(&token, "large.xml", large.as_bytes(), "");
    assert_eq!(response.status, 400);
    assert!(!response.text().contains("too large"), "{}", response.text());
}

#[test]
fn two_host_headers_are_refused() {
    let test = TestApp::new();
    let mut client = test.client();
    let response = client.send("GET", "/login", &[("host", "127.0.0.1")], Vec::new());
    assert_eq!(response.status, 400);
    let response = client.send("GET", "/login", &[("host", "attacker.example")], Vec::new());
    assert_eq!(response.status, 400);
    assert_eq!(client.get_no_follow("/login").status, 303); // One Host header: to the setup.
}
