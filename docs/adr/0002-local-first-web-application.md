# ADR-0002: Use a local-first web application in Python

- Status: Accepted (the Python stack is superseded by ADR-0018, the deployment model by ADR-0023)
- Date: 2026-11-25

## Context

Feljosit is a budget for 1 to 10 users. Bank data is very sensitive, so no cloud service must receive it. One
person must be able to maintain the application.

## Options

1. A desktop application (for example Tauri or Qt).
2. A browser-only application with IndexedDB.
3. A small web server on the local computer with server-rendered HTML.

## Decision

We use option 3: FastAPI, Jinja2 templates, SQLAlchemy and Alembic (ADR-0003), and almost no JavaScript. The
server listens on `127.0.0.1` by default.

The layers are: parsers and domain types without a database, `services` with the business logic for the web
and the CLI, and `web` with the routes, templates and security middleware.

## Consequences

- Good: The data stays on the computer of the user.
- Good: Server-rendered HTML is simple and permits a strict Content Security Policy.
- Bad: The user must start a server process, and there is no mobile application.
