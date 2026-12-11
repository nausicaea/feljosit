# ADR-0014: Limit the resources that one camt.053 import can use

- Status: Accepted (the parser and the import lock are superseded by ADR-0018)
- Date: 2026-11-25
- Supersedes: the ZIP limits of ADR-0005

## Context

A security review found that manipulated files can still do damage after ADR-0005:

1. An amount such as `1E999999` used the CPU for 18 seconds and stopped all requests.
2. A ZIP file of 95 KB expanded to 95 MB and used 530 MB of memory.
3. A 10 MB file with 2.6 million empty elements used 260 MB of memory.
4. Invalid dates and very large amounts gave HTTP 500, and some error messages showed values from the file.
5. Two imports at the same time could race the duplicate check.
6. The protection against some libexpat attacks depends on the libexpat version of the Python build.

## Options

1. Keep the parser and add limits in the application.
2. Use `lxml`. It is a large C dependency, and its defaults are not safe for all versions.
3. Validate each file against the XSD. This does not limit the memory before the parse.

## Decision

We use option 1:

- The parser limits the elements (1,000,000), the nesting depth (64) and the attributes of each element (16).
  A real statement of 7 MB has approximately 425,000 elements.
- An amount must agree with `\d{1,12}(\.\d{1,5})?` before it is converted.
- Invalid values give a parse error. Error messages do not show values from the file.
- ZIP limits: 50 files, 10 MB for each file and 25 MB in total.
- Only one import runs at a time. The import is committed before the next one starts.
- At start, the application warns if libexpat is older than 2.7.2.

## Consequences

- Good: One upload cannot stop the server or use much memory, and a bad file gives an error message.
- Bad: A ZIP file with more than 25 MB of XML is refused. The user imports the files one by one.
- Bad: Imports of different users wait for each other.
- Bad: A file with many attributes on one element can still use approximately 280 MB of memory before the
  limit has an effect, because libexpat reads all attributes first. The upload limit of 10 MB limits this.
