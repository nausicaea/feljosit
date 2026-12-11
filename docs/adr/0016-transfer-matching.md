# ADR-0016: Find transfers from matching transactions

- Status: Proposed
- Date: 2026-11-26

## Context

Some statements do not show the IBAN of the other account (ADR-0009), for example card statements. Then a
transfer is an expense and an income in the budget. A transfer is an outflow and an inflow of the same amount on
two accounts, often on different days. A wrong transfer is worse than a missing one: it hides an expense.

## Options

1. Do nothing. The user selects "Transfer" manually.
2. Match the two transactions automatically, with strict rules.
3. Suggest matching pairs. The user accepts each pair.

## Decision

We use option 2. Two transactions are a transfer if all these conditions are true:

- Both are uncategorised and are not transfers or starting balances.
- The accounts are different, belong to one user and have the same budget setting.
- The currency is the same, the amounts are opposite, and the dates are at most 4 days apart.
- Each transaction is the only nearest candidate of the other.
- The user did not reject this pair before.

The import applies the methods in this order: IBAN, matching, rules, history. The table `transfer_pairs`
records each pair, its method and its status. If the user gives a category to one transaction of a pair, both
stop being transfers, and the pair is `rejected`. The budget and the reports use only `is_transfer`.

## Consequences

- Good: Transfers to and from accounts without IBAN are found, and a category that the user set never changes.
- Good: The user can see the matched transfers and correct one with one action.
- Bad: A payment and a refund of the same amount on two accounts can be a wrong transfer. The import result
  shows the number of matched transfers.
- Bad: Transfers from before this change have no pair.
