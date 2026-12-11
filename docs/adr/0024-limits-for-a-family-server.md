# ADR-0024: Limit failed logins and connections for each client, and force a change of temporary passwords

- Status: Proposed
- Date: 2026-11-27
- Supersedes: the lockout rule of ADR-0007

## Context

On a family server (ADR-0023), three risks stay:

1. One device can keep a user locked with 5 wrong passwords in each 15 minutes.
2. The operator gives a temporary password, but nothing forces a change. Thus the operator knows it.
3. A device can keep all 64 connections open with one byte in each 30 seconds.

Behind a reverse proxy, all connections come from the proxy, and a client can send a false `X-Forwarded-For`.

## Options

- Lockout: for each user (as before), for each user and client, or for each user and client plus a limit for
  all clients.
- Temporary passwords: documentation only, or a forced change.
- Slow connections: the limits of the proxy only, or limits in Feljosit.

## Decision

- `FELJOSIT_TRUSTED_PROXIES` lists the proxies (default: empty). Only from a trusted proxy, Feljosit reads
  `X-Forwarded-For` from the right, and the first untrusted address is the client. The client key is the IPv4
  address or the IPv6 /64 network.
- After 5 failed logins from one client, the user is locked for 15 minutes for that client. After 50 from all
  clients, the user is locked for all clients. A login, or `feljosit set-password`, resets the counters. The
  counters of clients without a lock are deleted after 24 hours. The response does not show a lock.
- Passwords from the command line are temporary unless `--permanent` is given. With a temporary password, the
  user can only change the password or log out. The new password must be different.
- The headers must arrive in 10 seconds, and the request in 120 seconds (else 408). One client can have a
  maximum of 16 connections. Behind a trusted proxy, the server counts a connection
  after the headers, before the body. The log shows the client address, not the proxy.

## Consequences

- Good: One device cannot lock a user for the other devices or keep connections open.
- Good: The operator does not know the passwords of the users, and the log shows each device.
- Bad: The operator must set `FELJOSIT_TRUSTED_PROXIES` correctly. Without it, the limits apply to the proxy.
- Bad: An attacker with 10 or more addresses can still lock a user for all clients.
- Bad: The schema revision 0003 is new. Feljosit 0.3.0 cannot open the database after the upgrade.
