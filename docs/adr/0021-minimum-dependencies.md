# ADR-0021: Use the minimum number of external libraries

- Status: Accepted
- Date: 2026-11-26
- Supersedes: the HTTP server (`axum` on `tokio`) and the CSV library (`csv`) of ADR-0018

## Context

Each library runs with the data of the user, but we do not review it. It can get a vulnerability, become
unmaintained (ADR-0020) or be compromised, and it makes Renovate pull requests. Version 0.4.0 has 21 direct
libraries and 135 packages in `Cargo.lock`. Many do small tasks: `axum` and `tokio` for a synchronous
handler, `open`, `rpassword`, `dirs`, `csv`, `minijinja-contrib`, `serde_json`, `form_urlencoded`, `hex`,
`base64` and `tempfile`.

## Options

1. Keep all libraries.
2. Keep only the libraries for difficult or security-critical tasks. Replace the others with the standard
   library and small tested functions.

## Decision

We use option 2. These libraries stay: `argon2`, `sha2` and `getrandom` (cryptography), `rusqlite`,
`minijinja` and `serde`, `roxmltree` (ADR-0014), `zip`, `jiff` (ADR-0020), and `libc` on Unix.

The replacements:

- An HTTP/1.1 server with `std::net` (`src/web/server.rs`): one thread for each connection, at most 64
  connections, one request for each connection, time limits, header limits (64 KiB, 100 lines) and the body
  limit. It refuses `Transfer-Encoding` (no request smuggling) and header values with line ends. A panic in a
  handler gives status 500.
- The browser start, the password prompt, the data directory, the CSV fields, the encodings and the test
  directories use small functions in the project.

## Consequences

- Good: 10 direct libraries and 80 packages. The Linux executable is 5.2 MB, not 6.0 MB.
- Good: Fewer `cargo audit` warnings and fewer Renovate pull requests.
- Bad: We maintain approximately 600 more lines of tested code.
- Bad: The HTTP server has no keep-alive, no HTTP/2 and no chunked bodies. Other computers need a TLS reverse
  proxy.
- Rule: before you add a library, write in the pull request why the standard library is not sufficient.
