# Security policy

## Report a vulnerability

Do not open a public issue for a vulnerability.
Use the "Report a vulnerability" function of GitHub (private vulnerability reporting).
We reply in 7 days.

## Supported versions

Only the latest release gets security fixes.

## Security design

Feljosit runs on the personal computer of the user, or on a private family server with an operator
(ADR-0023). It is not designed for the open internet. The [threat model](docs/threat-model.md) gives each
threat and its control. The ADRs give the details, mainly ADR-0007 (authentication and sessions), ADR-0014
(limits of an import) and ADR-0024 (limits for each client).

## Recommendations

1. Use full-disk encryption, and encrypt the backups.
2. Keep the default address `127.0.0.1`.
3. Update the application regularly.
4. Compare the checksum of a downloaded file with the file `SHA256SUMS` of the release. Verify the signature
   of the container image (see [README.md](README.md)).
5. On a family server, follow the [operator guide](docs/operator-guide.md).

## Code scanning results in the tests

CodeQL (`security-extended`) also examines the files in `tests/`. These results are
known and are not vulnerabilities. Dismiss them with the given reason:

| Rule | Location | Dismissal reason | Explanation |
| --- | --- | --- | --- |
| `rust/hard-coded-cryptographic-value` | `tests/users.rs`, `tests/importer.rs`, `tests/common/mod.rs` (the constant `PASSWORD`) | Used in tests | The tests must use known passwords: they hash a password and verify it, and `tests/users.rs` verifies a hash of version 0.3.0 with its known password. These passwords protect no data. The application has no hard-coded password, salt or key: the salts come from `getrandom`. |
| `rust/cleartext-storage-database` | `tests/common/mod.rs` (the function `scalar`) | False positive | The data is the SQL text `SELECT password_hash FROM users` of `tests/users.rs`. The test reads the Argon2id hash. It does not write a password to the database. |

If a result is in `src/`, examine it. Do not dismiss it without a reason in the
dismissal comment.
