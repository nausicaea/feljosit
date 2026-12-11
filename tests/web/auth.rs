//! Login, lockout, temporary passwords, sessions and the setup of the first user.

use feljosit::services::users;

use crate::common::{Client, PASSWORD, TestApp, csrf_from};

#[test]
fn login_wrong_password_and_lockout() {
    let test = TestApp::new();
    test.create_user("anna");
    let mut client = test.client();
    for _ in 0..5 {
        let page = client.get("/login");
        let response = client.post(
            "/login",
            &[("username", "anna"), ("password", "wrong"), ("csrf_token", &csrf_from(&page.text()))],
        );
        assert_eq!(response.status, 401);
    }
    let page = client.get("/login");
    let response = client.post(
        "/login",
        &[("username", "anna"), ("password", PASSWORD), ("csrf_token", &csrf_from(&page.text()))],
    );
    assert_eq!(response.status, 401); // Locked.
}

/// Log in from the client. Return the status of the login request.
fn try_login(client: &mut Client, password: &str) -> u16 {
    let page = client.get("/login");
    let response = client.post_no_follow(
        "/login",
        &[("username", "anna"), ("password", password), ("csrf_token", &csrf_from(&page.text()))],
    );
    response.status
}

/// A client behind the reverse proxy 172.30.87.1, on the device `device`.
fn via_proxy(test: &TestApp, device: &str) -> Client {
    let mut client = test.client();
    client.host = "budget.home.arpa".into();
    client.loopback = false;
    client.peer = Some("172.30.87.1".parse().unwrap());
    client.forwarded_for = Some(device.into());
    client
}

fn family_server() -> TestApp {
    TestApp::with_settings(|settings| {
        settings.allowed_hosts = vec!["budget.home.arpa".into()];
        settings.trusted_proxies = feljosit::net::parse_networks("172.30.87.1").unwrap();
    })
}

#[test]
fn lockout_behind_a_proxy_is_for_one_device() {
    let test = family_server();
    test.create_user("anna");
    let mut attacker = via_proxy(&test, "192.168.1.66");
    for _ in 0..5 {
        assert_eq!(try_login(&mut attacker, "wrong password"), 401);
    }
    assert_eq!(try_login(&mut attacker, PASSWORD), 401);
    // The real user on a different device is not locked.
    assert_eq!(try_login(&mut via_proxy(&test, "192.168.1.20"), PASSWORD), 303);
}

#[test]
fn a_false_forwarded_for_header_does_not_change_the_client() {
    let test = family_server();
    test.create_user("anna");
    // A device that connects directly (not through the proxy) sends a new false
    // address for each attempt.
    let mut attacker = test.client();
    attacker.host = "budget.home.arpa".into();
    attacker.loopback = false;
    attacker.peer = Some("192.168.1.66".parse().unwrap());
    for n in 0..5 {
        attacker.forwarded_for = Some(format!("10.0.0.{n}"));
        assert_eq!(try_login(&mut attacker, "wrong password"), 401);
    }
    attacker.forwarded_for = Some("10.0.0.99".into());
    assert_eq!(try_login(&mut attacker, PASSWORD), 401);
    // All failures are recorded for the real address, not for the false values.
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM login_failures"), 1);
    assert_eq!(test.scalar::<String>("SELECT client FROM login_failures"), "192.168.1.66");
    // Behind the proxy, the device puts a false address to the left. The proxy adds
    // the real address. Thus the device is still locked.
    let mut proxied = via_proxy(&test, "10.0.0.98, 192.168.1.66");
    assert_eq!(try_login(&mut proxied, PASSWORD), 401);
    assert_eq!(try_login(&mut via_proxy(&test, "10.0.0.98, 192.168.1.20"), PASSWORD), 303);
}

#[test]
fn temporary_password_must_be_changed() {
    let test = TestApp::new();
    let user = test.create_user("anna");
    test.app.with_db(|conn| users::set_temporary_password(conn, user.id, true).unwrap());
    let mut client = test.client();
    let page = client.get("/login");
    let response = client.post_no_follow(
        "/login",
        &[("username", "anna"), ("password", PASSWORD), ("csrf_token", &csrf_from(&page.text()))],
    );
    assert_eq!(response.location(), "/settings");
    // The other pages are not available.
    for path in ["/budget", "/accounts", "/transactions", "/import", "/reports"] {
        assert_eq!(client.get_no_follow(path).location(), "/settings", "{path}");
    }
    let settings = client.get("/settings");
    assert!(settings.text().contains("Your password is temporary"));
    let token = csrf_from(&settings.text());
    // The same password again is not a change.
    client.post(
        "/settings/password",
        &[
            ("csrf_token", &token),
            ("current_password", PASSWORD),
            ("new_password", PASSWORD),
            ("new_password_repeat", PASSWORD),
        ],
    );
    assert_eq!(client.get_no_follow("/budget").location(), "/settings");
    let page = client.post(
        "/settings/password",
        &[
            ("csrf_token", &token),
            ("current_password", PASSWORD),
            ("new_password", "my own new password"),
            ("new_password_repeat", "my own new password"),
        ],
    );
    assert!(page.text().contains("The password is changed"), "{}", page.text());
    assert!(!page.text().contains("Your password is temporary"));
    assert_eq!(client.get_no_follow("/budget").status, 200);
}

#[test]
fn user_with_a_temporary_password_can_log_out() {
    let test = TestApp::new();
    let user = test.create_user("anna");
    let (mut client, _) = {
        // Log in first. Then the password becomes temporary (the operator resets it).
        test.login("anna")
    };
    test.app.with_db(|conn| users::set_temporary_password(conn, user.id, true).unwrap());
    let token = csrf_from(&client.get("/settings").text());
    let response = client.post_no_follow("/logout", &[("csrf_token", &token)]);
    assert_eq!(response.location(), "/login");
    assert_eq!(client.get_no_follow("/settings").location(), "/login");
}

#[test]
fn logout_ends_session() {
    let test = TestApp::new();
    let (mut http, token) = test.anna();
    http.post("/logout", &[("csrf_token", &token)]);
    assert_eq!(http.get_no_follow("/budget").status, 303);
}

#[test]
fn change_password_closes_other_sessions() {
    let test = TestApp::new();
    test.create_user("anna");
    let (mut first, first_token) = test.login("anna");
    let (mut second, _) = test.login("anna");
    let response = first.post(
        "/settings/password",
        &[
            ("csrf_token", &first_token),
            ("current_password", PASSWORD),
            ("new_password", "a new long password"),
            ("new_password_repeat", "a new long password"),
        ],
    );
    assert_eq!(response.status, 200);
    assert!(response.text().contains("password is changed"));
    assert_eq!(second.get_no_follow("/budget").status, 303);
    assert_eq!(first.get_no_follow("/budget").status, 200);
}

#[test]
fn first_user_in_the_browser() {
    let test = TestApp::new();
    let mut client = test.client();
    let response = client.get_no_follow("/login");
    assert_eq!(response.location(), "/setup");
    let page = client.get("/setup");
    assert_eq!(page.status, 200);
    let token = csrf_from(&page.text());
    // The two passwords must be the same.
    let response = client.post(
        "/setup",
        &[
            ("csrf_token", &token),
            ("username", "anna"),
            ("password", PASSWORD),
            ("password_repeat", "different password"),
        ],
    );
    assert_eq!(response.status, 400);
    assert!(response.text().contains("not the same"));
    let token = csrf_from(&response.text());
    let response = client.post(
        "/setup",
        &[
            ("csrf_token", &token),
            ("username", "anna"),
            ("password", PASSWORD),
            ("password_repeat", PASSWORD),
        ],
    );
    assert_eq!(response.status, 200);
    assert!(response.text().contains("The user &#39;anna&#39; is added."), "{}", response.text());
    // Now the setup page is closed.
    assert_eq!(client.get_no_follow("/setup").location(), "/login");
    let mut other = test.client();
    assert_eq!(other.get_no_follow("/login").status, 200);
}

#[test]
fn setup_needs_the_cookie_and_the_local_computer() {
    let test = TestApp::new();
    let mut client = test.client();
    let response = client.post(
        "/setup",
        &[
            ("csrf_token", "forged"),
            ("username", "anna"),
            ("password", PASSWORD),
            ("password_repeat", PASSWORD),
        ],
    );
    assert_eq!(response.status, 400);
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM users"), 0);
    let mut remote = test.client();
    remote.loopback = false;
    assert_eq!(remote.get("/setup").status, 403);
    // A reverse proxy on the same computer sends the public host name.
    let proxy = TestApp::with_settings(|s| s.allowed_hosts.push("budget.example".into()));
    let mut client = proxy.client();
    client.host = "budget.example".into();
    assert_eq!(client.get("/setup").status, 403);
}

/// Send a login with the username and the password. Return the status.
fn login_as(client: &mut Client, username: &str, password: &str) -> u16 {
    let page = client.get("/login");
    let response = client.post_no_follow(
        "/login",
        &[("username", username), ("password", password), ("csrf_token", &csrf_from(&page.text()))],
    );
    response.status
}

#[test]
fn the_login_hash_does_not_stop_other_requests() {
    use std::sync::mpsc;
    use std::time::Duration;

    let test = TestApp::new();
    test.create_user("anna");
    // All places for hashes are in use. Thus the next login waits for a place.
    let first = test.app.hash_gate.enter().unwrap();
    let second = test.app.hash_gate.enter().unwrap();
    let mut client = test.client();
    let page = client.get("/login");
    let token = csrf_from(&page.text());
    let login = std::thread::spawn(move || {
        client
            .post_no_follow("/login", &[("username", "anna"), ("password", PASSWORD), ("csrf_token", &token)])
            .status
    });
    std::thread::sleep(Duration::from_millis(200));
    // The waiting login does not keep the database lock. Other requests continue.
    let (sender, receiver) = mpsc::channel();
    let mut other = test.client();
    std::thread::spawn(move || sender.send(other.get("/login").status).unwrap());
    assert_eq!(receiver.recv_timeout(Duration::from_secs(5)), Ok(200), "The request waited for the login");
    drop((first, second));
    assert_eq!(login.join().unwrap(), 303);
}

#[test]
fn failed_logins_of_one_device_are_limited_also_for_unknown_users() {
    let test = family_server();
    test.create_user("anna");
    let mut attacker = via_proxy(&test, "192.168.1.66");
    let wrong = users::random_token();
    for n in 0..feljosit::web::limits::LOGIN_BURST {
        assert_eq!(login_as(&mut attacker, &format!("nobody{n}"), &wrong), 401);
    }
    assert_eq!(login_as(&mut attacker, "nobody", &wrong), 429);
    assert_eq!(login_as(&mut attacker, "anna", PASSWORD), 429);
    // A different device is not affected.
    assert_eq!(login_as(&mut via_proxy(&test, "192.168.1.20"), "anna", PASSWORD), 303);
}

#[test]
fn successful_logins_are_not_limited() {
    let test = TestApp::new();
    test.create_user("anna");
    let mut client = test.client();
    for _ in 0..2 * feljosit::web::limits::LOGIN_BURST {
        assert_eq!(login_as(&mut client, "anna", PASSWORD), 303);
    }
}

#[test]
fn a_new_login_ends_the_old_session_of_the_browser() {
    let test = TestApp::new();
    let (mut http, _) = test.anna();
    let (mut other_device, _) = test.login("anna");
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM sessions"), 2);
    assert_eq!(login_as(&mut http, "anna", PASSWORD), 303);
    // The old session of this browser is deleted. The session of the other device stays.
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM sessions"), 2);
    assert_eq!(http.get_no_follow("/budget").status, 200);
    assert_eq!(other_device.get_no_follow("/budget").status, 200);
}

#[test]
fn setup_is_refused_through_a_reverse_proxy() {
    // A reverse proxy on the same computer sends the Host header of the client.
    let test =
        TestApp::with_settings(|s| s.trusted_proxies = feljosit::net::parse_networks("127.0.0.1").unwrap());
    let mut client = test.client();
    assert_eq!(client.get("/setup").status, 403);
    // An unknown proxy: the proxy headers show that the request did not come directly.
    let test = TestApp::new();
    for header in ["x-forwarded-for", "forwarded", "x-forwarded-host", "x-real-ip"] {
        let mut client = test.client();
        let response = client.send("GET", "/setup", &[(header, "192.168.1.66")], Vec::new());
        assert_eq!(response.status, 403, "{header}");
    }
    // A local request opens the form. The post through the proxy is refused.
    let mut client = test.client();
    let page = client.get("/setup");
    assert_eq!(page.status, 200);
    client.forwarded_for = Some("192.168.1.66".into());
    let response = client.post(
        "/setup",
        &[
            ("csrf_token", &csrf_from(&page.text())),
            ("username", "mallory"),
            ("password", PASSWORD),
            ("password_repeat", PASSWORD),
        ],
    );
    assert_eq!(response.status, 403);
    assert_eq!(test.scalar::<i64>("SELECT count(*) FROM users"), 0);
}
