# ADR-0007: Use local accounts and server-side sessions

- Status: Accepted (the first user: ADR-0019; a family server: ADR-0023; the lockout is superseded by ADR-0024)
- Date: 2026-11-25

## Context

Up to 10 persons use one installation, and each must see only their own data. Other programs on the computer
and web pages in the browser can send requests to the server.

## Decision

- The administrator adds users with the CLI. There is no public registration.
- Passwords have a minimum of 12 characters and are hashed with Argon2id (64 MiB, 3 iterations, 4 lanes,
  RFC 9106). The login always calculates one hash, so the response time does not show if a user exists.
- The session token is 256 random bits. The database keeps only its SHA-256 hash. The cookie is `HttpOnly`,
  `SameSite=Strict`, and `Secure` with TLS. A session expires after 12 hours. A logout deletes the session, and a
  password change deletes all sessions of the user.
- Each form has a CSRF token. The server checks the `Origin` and the `Host` headers (DNS rebinding). The
  `Referrer-Policy` is `same-origin`, because `no-referrer` makes browsers send `Origin: null`.
- The Content Security Policy permits only scripts and styles from the server. The body size is limited.
- Each table has a `user_id` column, and each query filters by it. An object of a different user gives 404.

## Consequences

- Good: The protection is in the application, not only in the network. Tests check each control.
- Bad: There is no shared budget for two users. A household can use one user.
- Bad: There is no two-factor authentication. We accept this risk because the server listens only on
  `localhost`.
