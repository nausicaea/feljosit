# ADR-0023: Let an operator host Feljosit for a family on a private server

- Status: Proposed
- Date: 2026-11-27
- Supersedes: the deployment model of ADR-0002

## Context

With the container image (ADR-0022), one person can operate Feljosit for the family on a home server. Then the
user and the operator are different persons, and other devices on the home network can connect. Feljosit has no
two-factor authentication (ADR-0007) and a small HTTP server (ADR-0021), so it is not for the open internet.

## Options

1. Keep the requirement that the user is the operator.
2. Support the personal computer and a private family server with an operator.
3. Make Feljosit a public internet service.

## Decision

We use option 2:

| Model | Operator | Users | Network |
| --- | --- | --- | --- |
| Personal computer | The user | 1 | Only `127.0.0.1` |
| Family server | One trusted family member | 1 to 10 | A home network or a VPN, through a TLS reverse proxy |

The operator installs and updates Feljosit, adds the users, sets passwords and makes the backups. The operator
can read all data (ADR-0015). Each user sees only their own data. The [operator guide](../operator-guide.md)
gives the rules and the procedures, and the [threat model](../threat-model.md) gives the threats.

## Consequences

- Good: Family members need only a browser, also on phones. The data stays in the home.
- Good: One person makes the updates and the backups.
- Bad: More devices can guess passwords or open slow connections. ADR-0024 and the reverse proxy decrease
  these risks.
- Bad: A family member who does not trust the operator must use a personal computer.
