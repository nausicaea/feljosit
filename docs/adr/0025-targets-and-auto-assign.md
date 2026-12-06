# ADR-0025: Add monthly targets, budget filters and Auto-Assign

- Status: Proposed
- Date: 2026-12-06

## Context

YNAB users fill the budget each month with the same steps. They filter the
categories and use "Auto-Assign" to assign money in one step. The filters
"Underfunded" and "Overfunded" and some Auto-Assign methods need a target for
each category. Feljosit did not have targets.

## Options

1. Add the full YNAB targets: different types, dates and snooze.
2. Add one monthly target for each category.
3. Add no targets. Use only the methods from the history.

## Decision

We use option 2, because it is simple and it enables all the filters and methods
of the budget page except "Snoozed".

- A new table `category_targets` keeps one amount for each expense category.
- Underfunded amount: `max(0, target - assigned)`.
- Overfunded amount: `min(max(0, assigned - target), max(0, available))`. The
  method does not make "Available" negative.
- The averages use a maximum of 12 months before the selected month. They do not
  use the months before the first month with data.
- Auto-Assign changes the selected categories. If no category is selected, it
  changes all the categories of the active filter.
- Auto-Assign examines all the new amounts before it writes. It changes all the
  categories or none.
- The server calculates the change of each method for each category. The browser
  only adds the changes of the selected categories.

## Consequences

- Good: The user fills the budget of a month in one step.
- Good: The filters and the methods work without JavaScript.
- Bad: There is no "Snoozed" filter and no target with a date.
- Bad: Auto-Assign has no undo.
