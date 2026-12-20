# Conventions

- Branches use feat/, fix/, perf/, test/, docs/, refactor/, chore/ or ci/ followed by lowercase kebab-case. One purpose per branch.
- Commit and PR titles use `type(scope): imperative summary` or `type: imperative summary`. Examples include `feat(weather): validate airport forecast dates` and `perf(http): bound queued bodies`.
- Write repository documentation and identifiers in English. Keep onboarding and user reports in Indonesian when appropriate.
- Rust stable, rustfmt and clippy. Commit Cargo.lock for the CLI workspace. Prefer small typed interfaces, explicit units, fallible parsing and propagated errors. Avoid unchecked unwraps in production paths.
- Use ISO 8601 dates. Record exact time zones. JSON uses snake_case. Keep diagnostics separate from machine output.
- Never stage generated artifacts, credentials, local absolute paths, private URLs or production captures. Prefer explicit file paths over broad staging.
- A user-visible change gets changes/<branch-with-dashes>.md. Begin with Added, Changed, Fixed, Performance or Security and one concrete user impact. Keep release history in CHANGELOG.md.
