# ADR-0015: Do not encrypt the data in the application

- Status: Rejected
- Date: 2026-11-25

## Context

We examined encryption of the database file, encryption of the rows of each user with a key of that user, and
a host that is not trusted. The threats are a stolen computer, copies of the database file, and an operator who
reads the data of other users.

## Options

1. Keep file permissions, full-disk encryption and encrypted backups (ADR-0003).
2. Encrypt the database file with SQLCipher.
3. Encrypt the rows of each user with a key from the password of that user.
4. Keep the data only on the devices of the user, with end-to-end encrypted synchronisation.

## Decision

We keep option 1, and reject the others:

- Option 2 gives no more protection than full-disk encryption. A key near the database protects nothing, and a
  passphrase must be typed at each start.
- Option 3 does not protect the users from the operator, who controls the code and can record the passwords.
  The access control already separates the users. The reports, the search, the categorisation and a unique
  IBAN constraint need plaintext, and a password reset destroys the data.
- Option 4 is a new architecture. The parser leaves the server and loses its protections (ADR-0014). The cost is
  too high for 1 to 10 users.

## Consequences

- Good: The design stays simple, and the reports and the search use SQL.
- Bad: The operator can read the data of all users. The threat model records this risk.
- Bad: The application cannot be used on a host that is not trusted. If this becomes necessary, start from
  option 4.
