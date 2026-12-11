# ADR-0018: Make Feljosit one executable file in Rust

- Status: Accepted (`chrono` is superseded by ADR-0020; `axum`, `tokio` and `csv` by ADR-0021)
- Date: 2026-11-26
- Supersedes: the stack of ADR-0002, ADR-0013, and the parser library of ADR-0005 and ADR-0014

## Context

To start version 0.3.0 (Python), a user must install Python and uv, get the source code and use a terminal.
Many users of a household budget can only copy a file and open it. The design of ADR-0002 stays correct. Only
the packaging and the language are the problem. The maintainer wants Rust, Java or Kotlin, not Go.

## Options

1. A Python freezer (PyInstaller, Nuitka, PyApp): no rewrite, but a slow start, a file of 40 to 80 MB that
   antivirus programs often block, and fragile builds.
2. Java or Kotlin: a JAR needs a Java runtime. A `jlink` or native image is large and needs much configuration.
3. Rust: one executable of approximately 6 MB with no runtime, a static file on Linux, a fast start and a
   small memory use. A rewrite of approximately 6,000 lines takes time and can add errors.

## Decision

We use Rust. The templates, the static files, the migrations and SQLite are in the executable.

| Task | Python (0.3.0) | Rust |
| --- | --- | --- |
| HTTP server | FastAPI, Uvicorn | `axum` on `tokio` |
| Templates | Jinja2 | `minijinja` |
| Database | SQLAlchemy, Alembic | `rusqlite` with bundled SQLite |
| Passwords | `argon2-cffi` | `argon2` |
| XML | `defusedxml` | `roxmltree` |
| ZIP, CSV | standard library | `zip`, `csv` |
| Dates | standard library | `chrono` |

These rules keep the change safe for the users:

- The SQL migrations make the schema of the Alembic migrations, and `alembic_version` keeps the revision. The
  values have the same formats. Thus the Rust version opens a database of 0.3.0 without a change.
- The Argon2id hashes, the fingerprints (ADR-0006), the routes, the HTML and the messages stay the same. The
  tests are ported, and a test opens a database of the Python version.

We use `minijinja`, not `askama` or `handlebars`. The conversion from Jinja2 changed 39 lines, and the macros
and the HTML stay the same. `askama` checks the templates at compile time, but its conversion needs 1 to 2 days
and a Rust structure for each page. `handlebars` has no template inheritance and no calculations. A unit test
compiles all templates, and the tests open each page. Examine `askama` again if template errors get into a
release.

The layers of ADR-0002 stay. One database connection behind a mutex runs the requests one after the other.
This replaces the import lock of ADR-0014. `roxmltree` refuses DTDs, and a pre-scan applies the limits of
ADR-0014 before the parse.

The release workflow builds the executables for Linux, Windows and macOS. `cargo audit` replaces `pip-audit`,
and Cargo replaces uv. `Cargo.toml` pins the direct dependencies with `=` (ADR-0012).

## Consequences

- Good: Users copy one file and open it. They keep their database and their passwords.
- Good: Manipulated XML files use less memory than with Python.
- Bad: The executables are not signed. Windows and macOS show a warning at the first start.
- Bad: A long import makes the other requests wait. This is acceptable for 1 to 10 users.
- Bad: Contributors must know Rust.
