# ADR-0019: Add the first user in the browser

- Status: Accepted
- Date: 2026-11-26

## Context

ADR-0007 adds users with the command line. With ADR-0018, a user starts the application with a double-click
and has no terminal. Without a user, nobody can log in.

## Options

1. Keep the command line as the only method.
2. Let each visitor register in the browser.
3. Let the browser add the first user only, while the database has no user.

## Decision

We use option 3:

- If the database has no user, the login page goes to `/setup`. The page adds one user with the rules of the
  command line. The check and the new user are in one database transaction.
- The page works only for a loopback connection with a loopback `Host` header. Behind a reverse proxy, the
  administrator uses the command line.
- The form has the CSRF protection of the login form. After the setup, the browser has a session.

More users and forgotten passwords still need the command line.

## Consequences

- Good: A user can start Feljosit without a terminal, and public registration is not possible.
- Bad: Before the setup, another program on the computer can add the first user. Then the real user sees the
  login page. The attacker must already run code on the computer.
