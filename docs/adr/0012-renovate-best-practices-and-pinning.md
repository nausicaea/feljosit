# ADR-0012: Use the Renovate best practices, pin all dependencies and wait 7 days

- Status: Accepted
- Date: 2026-11-25
- Supersedes: the Renovate part of ADR-0011

## Context

Attackers sometimes publish compromised versions of popular packages. The registries usually remove them in
some days. Feljosit is an application, so exact versions cause no problems for other projects.

## Decision

- Renovate extends `config:best-practices` (pinned digests for actions and images, abandoned-package
  detection and weekly lock file maintenance).
- Renovate pins all dependencies to exact versions. The language version stays a range.
- Renovate waits 7 days after a release (`minimumReleaseAge`, `internalChecksFilter: strict`). Security
  updates do not wait.

## Consequences

- Good: Builds are reproducible from the manifest alone, and a compromised release has 7 days to be found.
- Bad: Each update needs a pull request, and normal fixes arrive 7 days later.
