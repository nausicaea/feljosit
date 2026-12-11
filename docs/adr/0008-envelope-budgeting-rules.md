# ADR-0008: Use the envelope budgeting rules of YNAB

- Status: Accepted
- Date: 2026-11-25

## Context

The reference application is YNAB. Users know its method: "give every franc a job".

## Decision

- Income (a category of the kind `income`) goes to "Ready to Assign". The user assigns money to expense
  categories for each month.
- `available = positive available of the previous month + assigned + activity`. A negative available amount
  does not roll over: the next month subtracts it from "Ready to Assign".
- Money assigned to future months reduces "Ready to Assign" now.
- Budget accounts are part of the budget. Tracking accounts are not. A transfer between two budget accounts has
  no category. A transfer to a tracking account needs a category.
- The application calculates the budget from the transactions each time. It keeps no calculated values.

## Consequences

- Good: YNAB users understand the budget, and no calculated value can become wrong.
- Bad: The calculation reads all months. This is fast enough for 1 to 10 users.
- Bad: Split transactions and credit card payment categories are not available.
