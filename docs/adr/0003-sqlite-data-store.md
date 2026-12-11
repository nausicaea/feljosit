# ADR-0003: Use SQLite as the data store

- Status: Accepted (Alembic is superseded by ADR-0018)
- Date: 2026-11-25

## Context

The application has few users and little data. The backup and the installation must be simple.

## Options

1. SQLite.
2. SQLite with encryption (SQLCipher).
3. PostgreSQL.

## Decision

We use SQLite in WAL mode, with `PRAGMA secure_delete=ON`. The application applies the migrations when it
starts. The database file has mode `0600` and the data directory has mode `0700`.

We do not use SQLCipher, because its bindings need a special build (see also ADR-0015). We recommend
full-disk encryption instead. Some reports use SQLite date functions.

## Consequences

- Good: A backup is one copy of one file, and no database server is necessary.
- Bad: The security of the data at rest relies on full-disk encryption and file permissions.
- Bad: A change to another database needs changes in the reports.
