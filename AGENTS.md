# Instructions for coding agents

This file gives the rules for AI coding agents that change Feljosit. Human
contributors use [CONTRIBUTING.md](CONTRIBUTING.md). The rules in CONTRIBUTING.md
also apply to agents. This file does not repeat them.

## Read before you change the code

1. Read [CONTRIBUTING.md](CONTRIBUTING.md), especially the section "Rules".
2. Read [docs/writing-style.md](docs/writing-style.md) before you write documentation.
3. Read the related ADR in [docs/adr](docs/adr/README.md) before you change a feature.

## Structure

| Path | Contents |
| --- | --- |
| `src/camt053.rs`, `src/cardcsv.rs` | Parsers for the import files. They do not use the database. |
| `src/money.rs`, `src/iban.rs`, `src/dates.rs` | Domain types and Swiss formats. |
| `src/services/` | Business logic and SQL. One file for each feature. |
| `src/web/routes/` | HTTP handlers. They call the services and render the templates. |
| `src/web/` (other files) | HTTP server, limits, security controls and charts. |
| `templates/`, `static/` | HTML templates (minijinja), CSS and JavaScript. |
| `migrations/` | SQL migrations. |
| `tests/` | Integration tests. `tests/common/` has the test helpers. |

## Rules

- Keep the HTTP handlers small. Put the logic into `src/services/`.
- Keep money as an integer in the minor unit (`src/money.rs`, ADR-0004). Do not use floating point for money.
- Do not add a dependency without a new ADR (ADR-0021). Use the standard library when possible.
- Do not add a JavaScript build step or a JavaScript library. The server makes the HTML and the charts (ADR-0010).
- The executable contains the templates and the static files. When you add a template, add it to the list in `src/web/render.rs`. When you add a static file, add it to the list in `src/web/mod.rs`.
- Do not change a migration that is in a release. Add a new migration (see CONTRIBUTING.md).
- Use the names of the "Terms of this project" table in docs/writing-style.md in code, pages and documentation.
- Update `docs/user-guide.md` when you change the behaviour that a user sees.

## Tests

- Use the helpers in `tests/common/mod.rs`: `database_with_user()` for service tests, `TestApp` and `Client` for HTTP tests.
- Use `tests/common/server.rs` only when the test needs the real executable (for example signals or connections).
- Put test files into `tests/fixtures/`. Use only synthetic data.
- No test examines `static/app.js` in a browser. Do a manual check of changes to this file.

## Procedure: complete a change

1. Do the checks of CONTRIBUTING.md ("Procedure: do the checks before a pull request").
2. Make sure that all checks pass without warnings.
3. Write the commit message as a Conventional Commit.
4. Do not change the version number or `CHANGELOG.md`. The maintainer does this with `cz bump`.

## Old names

Feljosit was a Python application before version 0.4.0 (ADR-0018). Some names
are from that version, for example the table `alembic_version`. Do not change
this name. The application uses it to update old databases. Some ADRs describe
the Python tools. Their status tells which ADR supersedes them.
