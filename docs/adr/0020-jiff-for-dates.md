# ADR-0020: Use jiff for dates and times

- Status: Accepted
- Date: 2026-11-26
- Supersedes: the date library (`chrono`) of ADR-0018

## Context

RUSTSEC-2026-0543 marked `chrono` as unmaintained. Feljosit uses dates in 23 files: booking dates, months,
today's local date, UTC times, `strftime` formats, parsing and `serde`.

## Options

1. `jiff` 1.0.3: a stable API, the `strftime` syntax of `chrono`, built-in month arithmetic and the same `serde`
   format. It adds approximately 400 KB (650 KB on Windows).
2. `time` 0.3.55: a different format syntax (all strings change), no month arithmetic, and a version below 1.0.
   It adds approximately 25 KB.

## Decision

We use `jiff`, because the format strings, the `serde` output and the templates stay the same. The module
`src/dates.rs` contains all date functions. Thus a later change of the library changes one file.

## Consequences

- Good: `cargo audit` shows no warning, and all date code is in one module.
- Bad: The executable is larger: +293 KB on Linux and +572 KB on Windows, mostly the time zone database that
  Windows needs for today's local date.
