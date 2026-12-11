# ADR-0004: Keep money as integer minor units

- Status: Accepted
- Date: 2026-11-25

## Context

Floating point numbers cannot show 0.10 exactly, but the budget must be exact to the Rappen. A budget with more
than one currency needs exchange rates, which make it difficult to understand.

## Decision

- Each amount is a signed integer in the minor unit of its currency. A negative amount is an outflow.
- The parser refuses more decimal places than the currency permits (ISO 4217).
- The budget has one currency (default: CHF). An account in a different currency must be a tracking account.
- Amounts show in the Swiss style: `1'234.50`.

## Consequences

- Good: There are no rounding errors, and the budget is simple.
- Bad: A EUR account cannot be part of the budget. The net worth report shows one chart for each currency.
