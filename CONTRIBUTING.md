# Contributing

Start with the [design](docs/design.md), [coverage table](docs/coverage.md) and [test commands](docs/testing.md). Keep new runtime checks local and deterministic. Agent hooks must never grant a tool permission just because a scan passed.

For a detection change, include a small inert test for the intended signal and a nearby legitimate case. Keep raw Skill text, prompts and credentials out of diagnostics. Update the engine identity whenever a verdict could change. For agent changes, describe exactly which host event is covered and test a denial and a clean control.

Use a temporary home for manual setup tests. Run `bouncer init --no-service` there. Do not register a test service in your live login session. Use the [security reporting process](SECURITY.md) for sensitive reports.
