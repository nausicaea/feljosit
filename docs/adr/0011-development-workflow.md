# ADR-0011: Use conventional commits, CI and Renovate

- Status: Accepted (the Renovate part is superseded by ADR-0012, the Python tools by ADR-0018)
- Date: 2026-11-25

## Context

One person must be able to maintain the project for a long time, and dependencies get security updates
frequently.

## Decision

- Commit messages follow Conventional Commits. Commitizen checks them and makes the version and the changelog.
- CI does the checks of [CONTRIBUTING.md](../../CONTRIBUTING.md). The workflows use actions pinned to a
  commit SHA and have read-only permissions.
- Renovate opens pull requests for dependency updates.
- All documentation is in ASD-STE100 (see [the writing rules](../writing-style.md)).

## Consequences

- Good: The history and the changelog are clear, and dependencies stay current.
- Bad: Contributors must learn the commit format and the writing rules.
