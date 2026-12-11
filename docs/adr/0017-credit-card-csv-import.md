# ADR-0017: Import credit card transactions from a CSV file

- Status: Proposed
- Date: 2026-11-26

## Context

Swiss credit card companies do not supply camt.053. Their portals export a CSV file with the columns
`TransactionId`, `CardId`, `Date`, `ValutaDate`, `Amount`, `Currency`, `OriginalAmount`, `OriginalCurrency`,
`MerchantName`, `MerchantPlace`, `MerchantCountry`, `StateType`, `Details`, `Type` and `Exchange Rate`. The file
has no IBAN and no balances.

## Options

1. A general CSV import with a column assignment of the user.
2. A parser for this one format, with the same result structure as the camt.053 parser.

## Decision

We use option 2, because it needs no configuration and uses the import, the duplicate check, the
categorisation and the transfer matching without change.

- The import finds the format from the header line. The separator is a comma or a semicolon. The encoding is
  UTF-8 or Windows-1252.
- The user selects the account. A positive `Amount` is an outflow.
- Only `BOOKED` lines become transactions. The fingerprint is the SHA-256 hash of `TransactionId`.
- `MerchantName` (or `Details`) is the counterparty. The description has the details, the place, the country and
  the original amount. A field without a letter is ignored.
- All transactions of one file must be in the currency of the account.
- Limits: 100,000 lines, 1,000 characters for each field, and the upload limit. Error messages show the line
  number, not the values.

## Consequences

- Good: A credit card imports as a bank account, and the card payment becomes a transfer (ADR-0016).
- Bad: The import cannot check the balance.
- Bad: Each different CSV format needs a new parser. With many formats, option 1 is better.
