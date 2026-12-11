# ADR-0013: Use uv for project and dependency management

- Status: Superseded by ADR-0018
- Date: 2026-11-25

## Context

The Python version of Feljosit needed reproducible builds with hashes, lock files that Renovate updates
(ADR-0012), few tools, PEP 621 metadata and fast CI.

## Options

1. uv: one tool for Python, environments, lock files and the build. A company (Astral) develops it.
2. Hatch: a PyPA project. Its lock files (`pylock.toml`) are new, need the uv locker to apply, and Renovate
   does not update them.
3. Poetry: mature, but slower, and its Python installation is experimental.
4. setuptools with pip: needs three or four tools for the same work.

## Decision

We use uv, because only it satisfies all requirements with one tool. The metadata stays PEP 621, and
`uv export` can write lock files that work without uv.

## Consequences

- Good: One tool and one lock file give reproducible builds and fast CI.
- Bad: If uv is not maintained, we must change the tool (less than one day of work).
