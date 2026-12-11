# ADR-0010: Make the charts on the server as SVG

- Status: Accepted (the language is changed by ADR-0018)
- Date: 2026-11-25

## Context

Chart libraries for the browser are large, often need inline styles that a strict Content Security Policy
refuses, and a CDN sends data about the user to third parties.

## Decision

The server calculates the chart geometry. The templates make inline SVG with escaped text. Each chart has a
table with the same data for screen readers.

## Consequences

- Good: No JavaScript dependency, no CDN, and a strict Content Security Policy.
- Bad: The charts are simple. They have no zoom and no animation.
