# Using the scanner in another project

Bouncer exposes the same local checks through its Rust library and the CLI. Neither interface executes a Skill. Reputation is a separate signal. Scan the complete directory you intend to use, including support files.

## Rust

The Cargo package is `bouncer-cli` and the Rust library is `bouncer`. Use a path dependency in a local checkout or pin a reviewed Git revision. See the [tested in-memory example](https://github.com/olyaiy/bouncer/blob/main/src/lib.rs). Use `Snapshot::read` for local files or `Snapshot::from_files` for a list of relative names and bytes supplied by a registry. Keep the snapshot alive and publish its contents only if `report.verdict.denies()` is false. Reject errors, including unreadable files and size limits. Re-reading a mutable source after approval can install different content.

## CLI

From a server or agent, call an absolute, trusted executable with separate arguments. Avoid interpolating Skill names into a shell script. A read-only deployment can run with `--no-cache`. Pass an absolute folder path after `--` to keep untrusted names separate from options.

```sh
bouncer scan --offline --no-cache --json -- /path/to/skill
```

For a single Skill the result contains a path, cache status, engine identifier, SHA-256, file and byte counts, verdict, findings and omitted count. A finding has a rule identifier, severity, title, path and optional line number. Treat every path as untrusted when rendering a report. Do not paste arbitrary file names into an agent prompt. Do not show internal filesystem paths on a public website.

| Exit | Meaning for a local scan |
| --- | --- |
| 0 | Complete scan with `pass` or `info` |
| 1 | Policy stops use with `review` or `block` |
| 2 | Incomplete input or operational error. Do not infer a verdict. |

A process failure, timeout, malformed result or absent verdict also indicates an incomplete scan. Use the exit status together with the JSON. A usage error can print only to stderr. A directory inventory returns `summary`, `checks` and `issues`. A single incomplete check takes precedence over exit 1, so inspect the checks for individual decisions.

`watch --json` produces newline-delimited events. `ready` describes the initial inventory, `checked` contains a changed result, `removed` identifies a former path and `issues` reports discovery errors. Initial alerts can precede the ready event.

## Serving untrusted submissions

Use an isolated worker without credentials and impose memory, CPU, request and archive limits before handing bytes to Bouncer. The scanner's own limits are a second layer. Never offer a public endpoint that accepts arbitrary host paths or unrestricted fetch URLs. Associate the resulting report with the immutable artifact, engine version and scan date. If the user installs a different commit, do not display the old result as applying to it.
