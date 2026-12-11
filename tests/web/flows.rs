//! The main flows of the application: import, categorise, budget, filters and reports.

use crate::common::{Client, TestApp, fixture, zip_files};

#[test]
fn full_flow_import_categorise_budget_reports() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.add_account(&token, &[("iban", "CH89 0023 5000 0123 4567 8")]);
    let text = http.import_fixture(&token, "camt053_v04_private.xml", "");
    assert!(text.contains("7 new transactions"), "{text}");
    assert!(text.contains("agrees with the account"));
    // Second import of the same file.
    assert!(http.import_fixture(&token, "camt053_v04_private.xml", "").contains("imported before"));

    let tx: i64 = test.scalar("SELECT id FROM transactions WHERE counterparty = 'Muster AG'");
    let salary: i64 = test.scalar("SELECT id FROM categories WHERE name = 'Salary'");
    let groceries: i64 = test.scalar("SELECT id FROM categories WHERE name = 'Groceries'");
    let response = http.post(
        &format!("/transactions/{tx}/category"),
        &[("csrf_token", &token), ("category_id", &salary.to_string()), ("return_to", "/transactions")],
    );
    assert_eq!(response.status, 200);
    let response = http.post(
        "/budget/assign",
        &[
            ("csrf_token", &token),
            ("category_id", &groceries.to_string()),
            ("month", "2026-10"),
            ("amount", "1'000.00"),
        ],
    );
    assert_eq!(response.status, 200);
    let page = http.get("/budget?month=2026-10").text();
    // 1000.00 starting balance + 6500.00 salary - 1000.00 assigned.
    assert!(page.contains("CHF 6&#39;500.00"), "{page}");
    assert_eq!(http.get("/reports?period=24m").status, 200);
    let response = http.get("/reports?from=2026-10-01&to=2026-10-31");
    assert_eq!(response.status, 200);
    assert!(response.text().contains("01.10.2026 to 31.10.2026"));
    assert!(response.text().contains("Remove the custom period"));
    let response = http.get("/reports?from=2026-11-01&to=2026-10-01");
    assert_eq!(response.status, 400);
    assert!(response.text().contains("on or before the end date"));
    assert_eq!(http.get("/reports?from=&to=").status, 200);
    let response = http.get("/reports?period=all");
    assert_eq!(response.status, 200);
    assert!(response.text().contains(r#"href="/reports?period=all" aria-current="page""#));
    assert_eq!(http.get("/reports?from=abc").status, 422);
    assert!(http.get("/transactions?q=muster").text().contains("Muster AG"));
    for path in [
        "/reports/categories?period=all",
        "/reports/counterparties?period=all",
        "/reports/categories?period=all&sort=total",
        "/reports/categories?period=all&sort=change",
        "/reports/counterparties?period=all&counterparty=Muster+AG",
        "/accounts",
        "/categories",
        "/settings",
        "/import",
        "/transactions?sort=size_desc&iban=true",
    ] {
        assert_eq!(http.get(path).status, 200, "{path}");
    }
}

#[test]
fn import_with_two_accounts_is_all_or_nothing() {
    // If one statement of a file has an error, no statement of the file is imported.
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.add_account(&token, &[("iban", "CH89 0023 5000 0123 4567 8")]);
    http.add_account(
        &token,
        &[("name", "Savings"), ("account_type", "savings"), ("iban", "CH03 0070 0110 0001 2345 6")],
    );
    let data = zip_files(&[
        ("private.xml", fixture("camt053_v04_private.xml")),
        ("savings.xml", fixture("camt053_v08_savings.xml")),
    ]);
    let private: i64 = test.scalar("SELECT id FROM accounts WHERE name = 'Private'");
    // The private statement is valid for the selected account. The savings statement is not.
    let text = http.import(&token, "both.zip", &data, &private.to_string()).text();
    assert!(text.contains("belongs to a different account"));
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM transactions"), 0);
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM import_batches"), 0);
    // Without a selected account, the same file goes to the two accounts.
    let text = http.import(&token, "both.zip", &data, "").text();
    assert!(text.contains("7 new transactions"));
    assert!(text.contains("2 new transactions"));
    assert!(!text.contains("belongs to a different account"));
}

#[test]
fn transaction_filter_form_with_empty_account() {
    // The filter form sends `account=` for "All accounts"; this must not give 422.
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.import_fixture(&token, "camt053_v04_private.xml", "");
    assert_eq!(http.get("/transactions?account=&q=&uncategorised=true").status, 200);
    assert_eq!(http.get("/transactions?account=&category=").status, 200);
    assert_eq!(http.get("/transactions?account=abc").status, 422);
}

#[test]
fn import_errors_are_shown() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let response = http.import(&token, "x.xml", b"<not-camt/>", "");
    assert_eq!(response.status, 400);
    assert!(response.text().contains("no ISO 20022 namespace"));
    let response = http.import(&token, "x.xml", br#"<D xmlns="urn:x"/>"#, "");
    assert_eq!(response.status, 400);
    assert!(response.text().contains("not a camt.053"));
    let response = http.import(&token, "x.xml", b"", "");
    assert!(response.text().contains("The file is empty."));
}

#[test]
fn assign_redirect_uses_only_the_parsed_month() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let groceries = test.scalar::<i64>("SELECT id FROM categories WHERE name = 'Groceries'").to_string();
    let data = |month: &'static str| {
        vec![
            ("csrf_token", token.clone()),
            ("category_id", groceries.clone()),
            ("amount", "x".into()),
            ("month", month.into()),
        ]
    };
    let post = |http: &mut Client, month: &'static str| {
        let form = data(month);
        let refs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        http.post_no_follow("/budget/assign", &refs)
    };
    assert_eq!(post(&mut http, "/evil").status, 422);
    let response = post(&mut http, "2026-13");
    assert_eq!(response.status, 303);
    assert!(response.location().starts_with("/budget?month="));
    assert!(!response.location().contains("2026-13"));
    assert_eq!(post(&mut http, "2026-10").location(), "/budget?month=2026-10");
}

#[test]
fn malformed_statement_values_give_an_error_page_not_500() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.add_account(&token, &[("iban", "CH89 0023 5000 0123 4567 8")]);
    let original = String::from_utf8(fixture("camt053_v04_private.xml")).unwrap();
    for (old, new) in
        [("<BookgDt><Dt>2026-10-", "<BookgDt><Dt>2026-13-"), (r#"Ccy="CHF">"#, r#"Ccy="CHF">1E999999"#)]
    {
        assert!(original.contains(old));
        let response = http.import(&token, "s.xml", original.replacen(old, new, 1).as_bytes(), "");
        assert_eq!(response.status, 400, "{old}");
        assert!(!response.text().contains("1E999999"));
    }
}

#[test]
fn budget_filters_targets_and_auto_assign() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    let groceries = test.scalar::<i64>("SELECT id FROM categories WHERE name = 'Groceries'").to_string();
    let page = http.get("/budget?month=2026-10").text();
    assert!(page.contains("Auto-Assign"));
    assert!(page.contains(r#"href="/budget?month=2026-10&amp;filter=underfunded""#), "{page}");
    assert_eq!(http.get("/budget?month=2026-10&filter=snoozed").status, 422);

    // A target makes the category underfunded.
    let response = http.post_no_follow(
        "/budget/target",
        &[
            ("csrf_token", &token),
            ("category_id", &groceries),
            ("month", "2026-10"),
            ("filter", "underfunded"),
            ("amount", "400"),
        ],
    );
    assert_eq!(response.location(), format!("/budget?month=2026-10&filter=underfunded#cat-{groceries}"));
    let page = http.get("/budget?month=2026-10&filter=underfunded").text();
    assert!(page.contains("400.00 needed this month"), "{page}");
    assert!(!page.contains("Eating out"));

    // Auto-Assign "Underfunded" assigns the target.
    let response = http.post(
        "/budget/auto-assign",
        &[("csrf_token", &token), ("month", "2026-10"), ("filter", "all"), ("method", "underfunded")],
    );
    assert!(response.text().contains("&#34;Underfunded&#34; changed 1 category."), "{}", response.text());
    let assigned: i64 = test.scalar("SELECT amount_minor FROM budget_assignments WHERE month = '2026-10-01'");
    assert_eq!(assigned, 40000);
    assert!(http.get("/budget?month=2026-10&filter=underfunded").text().contains("No category matches"));

    // Not valid: an unknown method, an unknown filter, a category ID that is not a number.
    for form in [
        [("method", "everything"), ("filter", "all"), ("category_id", "1")],
        [("method", "reset-assigned"), ("filter", "x"), ("category_id", "1")],
        [("method", "reset-assigned"), ("filter", "all"), ("category_id", "abc")],
    ] {
        let mut data = vec![("csrf_token", token.as_str()), ("month", "2026-10")];
        data.extend(form);
        assert_eq!(http.post_no_follow("/budget/auto-assign", &data).status, 422);
    }
    // No CSRF token: no change.
    let response = http.post_no_follow(
        "/budget/auto-assign",
        &[("month", "2026-10"), ("filter", "all"), ("method", "reset-assigned")],
    );
    assert_eq!(response.status, 403);
    assert_eq!(test.scalar::<i64>("SELECT amount_minor FROM budget_assignments"), 40000);
}
