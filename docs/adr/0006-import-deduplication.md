# ADR-0006: Prevent duplicate transactions with fingerprints

- Status: Accepted
- Date: 2026-11-25

## Context

Users download statements for periods that overlap, and sometimes import a file two times.

## Decision

- The application refuses a file with the SHA-256 hash of an imported file.
- Each transaction has a fingerprint that is unique for each account. It uses the account, the date, the
  amount and the bank reference (`AcctSvcrRef`). Without a reference, it uses the counterparty, the
  description and an occurrence counter.
- The import ignores a transaction with a known fingerprint and counts it as a duplicate.
- The opening balance (`OPBD`) of the first statement becomes the starting balance. After each import, the
  application compares the closing balance (`CLBD`) with the account balance.

## Consequences

- Good: An import can be done again without risk, and the balance check shows missing statements.
- Bad: If a bank changes the reference of a transaction, a duplicate is possible.
