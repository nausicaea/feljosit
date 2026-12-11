# ADR-0025: Add monthly targets, budget filters and Auto-Assign

- Status: Proposed
- Date: 2026-12-06

## Context

YNAB users filter the categories and use "Auto-Assign" to fill the budget of a month. The filters
"Underfunded" and "Overfunded" and some methods need a target for each category.

## Options

1. Add the full YNAB targets: types, dates and snooze.
2. Add one monthly target for each category.
3. Add no targets.

## Decision

We use option 2, because it is simple and enables all filters and methods except "Snoozed".

- The table `category_targets` keeps one amount for each expense category.
- Underfunded: `max(0, target - assigned)`. Overfunded: `min(max(0, assigned - target), max(0, available))`.
- The averages use a maximum of 12 months before the selected month.
- Auto-Assign changes the selected categories, or all categories of the active filter. It changes all of them
  or none.
- The server calculates each change. The browser only adds the changes of the selected categories.

## Consequences

- Good: The user fills the budget of a month in one step, also without JavaScript.
- Bad: There is no "Snoozed" filter, no target with a date and no undo.
