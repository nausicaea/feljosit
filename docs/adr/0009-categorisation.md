# ADR-0009: Categorise with rules and history, without regular expressions

- Status: Accepted
- Date: 2026-11-25

## Context

Manual categorisation takes too much time, but most transactions repeat.

## Decision

The application uses these steps, in this sequence:

1. Transfer detection: the counterparty IBAN is the IBAN of a different account of the user.
2. Rules of the user: a field, "contains" or "equals", a text, a category and a priority. The comparison is
   case-insensitive. Rules do not use regular expressions, because a bad expression can stop the server (ReDoS).
3. History: the category of the last transaction with the same counterparty IBAN or name.

## Consequences

- Good: Most repeated transactions get a category automatically, and the rules are safe.
- Bad: Rules are less powerful than regular expressions.
