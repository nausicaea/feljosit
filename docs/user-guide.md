# User guide

## The method

Feljosit uses the envelope method. You give each franc a job:

1. Income goes to "Ready to Assign".
2. You assign this money to categories (for example "Rent", "Groceries").
3. When you spend money, the "Available" amount of the category decreases.
4. At the end of the month, a positive "Available" amount moves to the next month.

Your goal: "Ready to Assign" is 0.00, and no category has a negative "Available" amount.

## Procedure: first start

1. Start the Feljosit file (see the README). The browser opens.
2. Type a username, for example `anna`.
3. Type a password two times. Use 12 or more characters.
4. Click "Add the user".

The browser shows the accounts page. Only the first user can be added in the
browser. To add more users, use the command `feljosit create-user NAME` in a
terminal. The password of the new user is temporary: the new user must change it
at the first login.

On a family server, the operator adds your user and gives you a temporary
password:

1. Log in with the temporary password. The settings page opens.
2. Change the password (see "Procedure: change your password"). Use a different
   password. Do not tell it to the operator.

The other pages open only after the change.

## Procedure: add your accounts

1. Click "Accounts".
2. Type a name, for example "UBS private account".
3. Select the type.
4. Type the IBAN. The import uses the IBAN to find the account.
5. If you do not import a statement, type the starting balance and the date.
6. Click "Add the account".

The types private account, savings account, credit card and cash are budget
accounts. The types pillar 3a, investment and loan are tracking accounts.
A tracking account shows only the balance. It is not part of the budget.

An account in a currency other than CHF must be a tracking account.

You do not have to add an account before you import a statement. If no account
has the IBAN of the statement, the import adds the account. See
"Procedure: import a statement".

## Procedure: edit an account

1. Click "Accounts".
2. Click "Edit" in the row of the account.
3. Change the name, the type, or "Budget or tracking".
4. Click "Save".

You cannot change the IBAN or the currency.

CAUTION: If you change a budget account to a tracking account, its transactions
lose their categories. If you change a tracking account to a budget account, its
starting balance goes to "Ready to Assign". You must categorise its other
transactions.

When you change "Budget or tracking", the application finds the transfers
between this account and your other accounts again. A movement between two budget
accounts, or between two tracking accounts, is a transfer. A movement between a
budget account and a tracking account needs a category.

## Procedure: get a camt.053 statement from your bank

1. Log in to your e-banking.
2. Find the account statements or the document export.
3. Select the format "camt.053" (sometimes "ISO 20022" or "XML").
4. Download the file. A ZIP file is also correct.

The name of the function is different for each bank.
Ask your bank if you cannot find it.

## Procedure: import a statement

1. Click "Import".
2. Select the file.
3. Keep "Automatic" for the account, or select the account. Keep "Automatic" if
   the file has statements for more than one account.
4. Click "Import".
5. Read the result.

The import does these steps:

- It finds the account from the IBAN of each statement. If no account has the
  IBAN, it adds a private account. The name comes from the statement, for example
  "Account CH89 0023 5000 0123 4567 8". An account in CHF is a budget account.
  An account in a different currency is a tracking account. Change the name and
  the type after the import (see "Procedure: edit an account").
- It ignores entries that are not booked.
- It ignores transactions that you imported before.
- It uses the opening balance of the first statement as the starting balance.
- It gives categories to known transactions.
- It finds transfers between your budget accounts. If you add an account later,
  the application finds the transfers to this account in the transactions that
  you imported before.
- It finds transfers that have no IBAN, for example a payment to your credit card.
  Two transactions are a transfer if they are on two different accounts, have
  the opposite amount, and are booked at most 4 days apart. Both must be
  uncategorised, and the pair must be clear: if there are two possible partners,
  the application does not decide. The result shows the number of these
  transfers.
  "Apply the rules to uncategorised transactions" on the categories page also
  finds these transfers in the transactions that you imported before.
- It compares the closing balance of the statement with the account balance.

CAUTION: If the closing balance does not agree, transactions are possibly missing.
Import the older statements too.

## Procedure: import the transactions of a credit card

1. In the app or the web portal of the credit card company, export the
   transactions as a CSV file.
2. Add an account with the type "Credit card", if you do not have one (see
   "Procedure: add your accounts").
3. Click "Import".
4. Select the CSV file.
5. In "Account", select the credit card account. The file has no IBAN, thus
   "Automatic" is not possible.
6. Click "Import".

The application finds the format from the content of the file. The file must have
the columns "TransactionId", "Date", "Amount", "Currency" and "StateType".

- A positive amount in the file is a charge to the card. It becomes an outflow.
- A negative amount is a payment to the card or a refund. It becomes an inflow.
- The application imports only lines with the state "BOOKED". It ignores pending
  lines. Import them again after they are booked.
- The application ignores transactions that you imported before. Thus you can
  export overlapping periods.
- The merchant name is the counterparty. If a line has no merchant name (for
  example the annual fee), the details are the counterparty. For a foreign
  currency, the description shows the original amount and the exchange rate.
- The payment of the card bill from your bank account becomes a transfer, if the
  two transactions agree (see the transfers in "Procedure: import a statement").

The file has no balance. Thus the application cannot compare the balance. Compare
the balance of the account with the balance in the app of the credit card company.

CAUTION: Two unrelated transactions with the same amount can become a wrong
transfer. Check the matched transfers: in the import result, click "check them",
or select the category "Transfers found from the amount" on the transactions page.

For a transfer with a known partner, the transactions page shows the other
account and the date below the category (⇄). If a transfer is wrong, select the
correct category, or "— Uncategorised —". Both transactions of the pair stop
being transfers, and the application does not match them again. Give a category
to the other transaction too.

## Procedure: categorise transactions

1. Click "Transactions".
2. In "Category", select "— Uncategorised —".
3. For each transaction, select a category. The change is saved at once.

For a transfer between your accounts, select "Transfer". A transfer from a budget
account to a tracking account (for example to pillar 3a) needs a category,
because the money leaves the budget.

## Procedure: give one category to many transactions

1. Click "Transactions".
2. Filter the transactions. For example, type the name of your health insurance in
   "Search", select "Outflows (−)" and type 300 in "Minimum amount".
3. Select the checkbox of each transaction. Or select "Select all N matching
   transactions".
4. In "Category for the selected transactions", select a category.
5. Click "Assign the category".
6. If you selected all matching transactions, click "OK" to confirm the change.

"Select all N matching transactions" includes the transactions of all pages, not
only the transactions of the current page. If you then clear one checkbox, only the
checked transactions of the page stay selected.

The change is the same as a change of each transaction. If a transaction is in a
transfer pair, the other transaction stops being a transfer too. Transactions in
tracking accounts have no checkbox, and the application does not change them.

CAUTION: If the matching transactions change before you click "Assign the category"
(for example, because of an import), the application changes nothing. Examine the
list and do the change again.

## Procedure: filter the transactions

1. Click "Transactions".
2. Select an account, a category, a direction, or more of them. Or type a text in
   "Search", an amount in "Minimum amount" or "Maximum amount", or a date in
   "From" or "To". Then click "Filter".

To see the transactions of one calendar year, click the year below the filters.
The current year is first. The link sets "From" and "To" to the first and the last
day of the year, and keeps the other filters.

The date filter uses the booking date. It includes the two dates. If you type only
"From", the list shows the transactions from that date. If you type only "To", the
list shows the transactions until that date.

The amount filter compares the amount without its sign. For example, "Minimum
amount" 300 shows an outflow of −450.00 and an inflow of 300.00. To see only
outflows or only inflows, select a value in "Direction". The amount filter
includes the limits.

The list "Category" has these choices, in addition to each category:

- "— Uncategorised —": transactions of budget accounts without a category and
  without a transfer.
- "All transfers": all transfers between your accounts.
- "Transfers found from the amount": the transfers that the application found
  from two matching transactions. Check these transfers after an import.
- "Unmatched transfers (no partner)": transfers without a known partner. For
  example, only one side is imported, you selected "Transfer" manually, or the
  transfer is older than the transfer pairs. Check that each of them is a
  transfer.

To check the transfers of one account, select the account and "All transfers".

## Procedure: sort the transactions by amount

1. Click "Transactions".
2. In "Sort", select one of these values:
   - "Amount, lowest first (largest outflows)".
   - "Amount, highest first (largest inflows)".
   - "Amount without sign, largest first".

The default is "Date, newest first". Transactions with the same amount are newest
first. The sort order stays when you filter, go to a different page of the list,
or change a transaction.

The sort compares the numbers of the amounts, not their value in francs. For
example, 3'000 JPY is before 2'500.00 CHF. To sort only one currency, select its account.

## Procedure: show the account number of the counterparty

1. Click "Transactions".
2. Select "Show account numbers".

Below the name of the counterparty, the list shows its IBAN, if the bank statement
contains it. The option stays when you filter, go to a different page of the list,
or change a transaction.

The search also finds IBANs. Type a part of the IBAN with at least 4 characters
and one digit, with or without spaces, for example "CH93 0076".

## Procedure: move a category into a different group

1. Click "Categories".
2. Put the mouse pointer on ⠿ at the left of the category.
3. Hold the mouse button and drag the category to the new position. The new
   position can be in a different group or in the same group.
4. Release the mouse button.

The application saves the change immediately. The budget page shows the
categories in the same groups and in the same order.

Alternative: select the new group in the list of the category. The category moves
to the end of the group. Use this method on a phone or a tablet, or with the
keyboard.

The transactions, the assigned amounts and the rules of the category do not change.

## Procedure: make a rule

1. Click "Categories".
2. Go to "Categorisation rules".
3. Select the field: counterparty, counterparty IBAN or description.
4. Select "contains" or "equals".
5. Type the text, for example "Migros".
6. Select the category.
7. Click "Add the rule".
8. To apply the rule to the existing transactions, click "Apply the rules to uncategorised transactions".

The rule with the lowest priority number applies first. If no rule applies,
the application uses the category of the last transaction with the same counterparty.

## Procedure: edit a rule

1. Click "Categories".
2. Go to "Categorisation rules".
3. Click "Edit" in the row of the rule.
4. Change the field, the match, the text, the category or the priority.
5. Click "Save".
6. To apply the changed rule to the existing uncategorised transactions, click
   "Apply the rules to uncategorised transactions".

The changed rule applies to the next imports. Transactions that have a category
keep it.

## Procedure: assign money

1. Click "Budget".
2. Select the month with the arrows.
3. In the "Assigned" column, type an amount. You can type `1'200` or `1200.50`.
4. Press Enter.

If "Ready to Assign" is negative, you assigned more money than you have.
Decrease the assigned amounts.

If a category has a negative "Available" amount, you overspent. Move money from
a different category, or the next month has less money to assign.

## Procedure: set a monthly target

A target is the amount that you want to assign to a category each month.

1. Click "Budget".
2. Below the name of the category, click "Set a target".
3. Type the amount for each month.
4. Click "Save".

The text below the name shows the amount that is necessary to assign the target
this month. If you assigned the target or more, it shows "Funded". To remove the
target, delete the amount and click "Save".

## Procedure: filter the categories of the budget

1. Click "Budget".
2. Click a filter above the table. The number next to the filter shows its
   number of categories.

| Filter | Categories |
| --- | --- |
| All | All the categories that are not hidden. |
| Underfunded | The assigned amount is less than the target. |
| Overfunded | The assigned amount is more than the target, and the category has available money. |
| Money available | "Available" is more than zero. |
| Overspent | "Available" is less than zero. |

The totals of the groups and of the month include all the categories.

## Procedure: assign money automatically

CAUTION: Auto-Assign changes the assigned amounts of many categories. You cannot
undo it. You must type the old amounts again.

1. Click "Budget".
2. Select the month with the arrows.
3. Optional: select a filter.
4. Optional: select the categories with the checkboxes. If you select no
   category, Auto-Assign changes all the categories of the list.
5. In "Auto-Assign", click a method. Each method shows the change of "Assigned".

| Method | New assigned amount |
| --- | --- |
| Underfunded | The target. A category without a target does not change. |
| Assigned last month | The assigned amount of the previous month. |
| Spent last month | The spending of the previous month. |
| Average assigned | The average assigned amount of the last 12 months. |
| Average spent | The average spending of the last 12 months. |
| Reduce overfunding | The target. The method removes only available money. |
| Reset available amounts | The amount that makes "Available" zero. |
| Reset assigned amounts | Zero. |

The averages use only the months after the first month with data. Hidden
categories do not change.

## Reports

Click "Reports". Select the period:

- Click a preset period (3, 6, 12 or 24 months). A preset period includes the current month.
- Or, click "This year". The period starts on 1 January of the current year and includes the current month.
- Or, click a year below the preset periods, for example "2025". The period is the full calendar year. The page shows the years before the current year that have transactions.
- Or, click "All". The period starts in the month of your first transaction and includes the current month. If your transactions are more than 20 years old, the page shows only the last 20 years.
- Or, type the dates in "From" and "To" and click "Show". The two dates are included. The maximum period is 20 years.

The page shows:

- Income, expenses, net amount and savings rate.
- Income and expenses for each month.
- Spending by category group and by category. The largest group is first. Below
  each group are its categories, largest first. Uncategorised outflows are one row,
  "Uncategorised".
- Net worth (all accounts, one chart for each currency).

To compare the categories over time, click "Spending by category" below the
title. To compare the counterparties, click "Spending by counterparty". See
"Procedure: find expenses that you can reduce" and "Procedure: compare
counterparties". All report pages use the same period.

The reports use only budget accounts, except the net worth. Transfers are not included.

The charts show one value for each month. If the period starts or stops in a month, that month includes only the transactions in the period. The net worth of the last month is the net worth on the "To" date.

You can save or share the address of a custom period, for example `/reports?from=2026-01-01&to=2026-06-30`.

## Procedure: find expenses that you can reduce

1. Click "Reports".
2. Click "Spending by category".
3. Select a period of 6 months or more. Then the page shows the change.
4. Click "Largest total" or "Largest increase" to sort the categories.
5. Click a category to see the details.

The table shows one row for each expense category with spending in the period:

- "Total", "Share" and "Per month": the spending of the category in the period.
- "Last 3 months": the average spending per month in the last 3 months.
- "Change": the average of the last 3 months against the average of the months
  before. An increase of 10 % or more is red. A decrease of 10 % or more is green.
- One column for each month. For a period of more than 12 months, one column for
  each quarter. For a period of more than 36 months, one column for each year.
  A quarter or year column shows the average spending per month. Thus a quarter
  that is only partly in the period is comparable with the others.
- A colour shows that the spending is more than the average per month of the
  category: light for 10 % more, dark for 100 % or more.

The details of a category show the spending per month and the counterparties with
the most spending. Use them to find where the money goes, for example the shop or
the restaurant.

To see the transactions of the category in the period, click "Show the transactions
of this category in this period". The transaction list then has the same category
and the same dates as the report.

NOTE: The period "12 months" is not the calendar year. It is the current month and
the 11 months before it. To see only the current calendar year, click "This year".
To see an earlier calendar year, click the year.

The report uses the same transactions as "Spending by category" on the overview:
expense categories and uncategorised outflows of budget accounts, without
transfers. A refund decreases the spending of its category.

TIP: Categorise all transactions before you use the report. Uncategorised
outflows are in one row, "Uncategorised".

## Procedure: compare counterparties

1. Click "Reports".
2. Click "Spending by counterparty".
3. Select the period.
4. Click "Largest total" or "Largest increase" to sort the counterparties.
5. Click a counterparty to see the details.

The table is the same as in "Spending by category", but it has one row for each
counterparty: for example a shop, a restaurant or a landlord. It shows the 30
counterparties with the most spending. The other counterparties are in one row,
"Other counterparties". Thus the total is the same as in "Spending by category".

The small text below the name shows the category with the most spending for the
counterparty. The details of a counterparty show its spending per month and its
spending in each category.

To go from a category to a counterparty, click the counterparty in the details
of the category.

NOTE: The report uses the counterparty name of the transaction. If your bank
writes the name of the same shop in different ways (for example with the
location), the shop has more than one row.

## Procedure: change your password

1. Click your username.
2. Type the current password.
3. Type the new password two times.
4. Click "Change the password".

All your other sessions close.

## Procedure: select the colour theme

1. Go to the bottom of a page.
2. In "Theme", select one of these values:
   - "Automatic": the application uses the setting of your operating system or
     browser. This is the default.
   - "Light".
   - "Dark".

The page changes at once. Without JavaScript, click "Apply".

The browser keeps the theme for one year. The theme is the same for all users of
the browser, and the login page uses it too. A different browser or computer has
its own theme.

## Procedure: reset a forgotten password

On a family server, ask the operator. The operator sets a temporary password.
You must change it at the next login.

On your own computer:

1. Open a terminal on the computer with the database.
2. Go to the folder of the Feljosit file.
3. Type `./feljosit set-password --permanent USERNAME` (on Windows: `feljosit.exe set-password --permanent USERNAME`). Use the name of your Feljosit file.
4. Type the new password two times.

This command also unlocks a locked account.
