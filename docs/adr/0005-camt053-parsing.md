# ADR-0005: Parse camt.053 safely and for all versions

- Status: Accepted (the ZIP limits are superseded by ADR-0014, `defusedxml` by ADR-0018)
- Date: 2026-11-25

## Context

Swiss banks supply statements in the ISO 20022 format camt.053, in different versions and sometimes in a ZIP
archive. A file from the internet is not trusted: XML parsers can be attacked with external entities (XXE),
entity expansion and ZIP bombs.

## Decision

- The parser refuses DTDs and entities.
- We accept the namespaces `camt.053.001.02` to `camt.053.001.13`, and read the elements by name. The parser
  handles the differences of the status (`Sts` or `Sts/Cd`) and of the parties (`Dbtr/Nm` or `Dbtr/Pty/Nm`).
- We import only booked entries (`BOOK`). We split a batch entry only if each detail has its own amount.
- For a debit, the counterparty is the creditor. For a credit, it is the debtor. We keep the creditor
  reference (for example the QR reference).
- We refuse invalid amounts, indicators, IBANs and currencies.
- We do not validate against the XSD files, because they are large. The parser checks the fields that it uses.

## Consequences

- Good: Statements of most Swiss banks are accepted, and the known XML attacks do not work.
- Bad: A file that is not valid against the XSD can be accepted if the used fields are correct.
