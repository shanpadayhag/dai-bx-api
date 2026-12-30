# Secure development policy

- **Owner:** Shan Padayhag
- **Version:** 2026-12-30
- **Next review:** 2027-06-30

How code is written so that security isn't added at the end.

## Before code

- A feature starts with written requirements and a design. Both say which ASVS chapters it touches and what personal data it stores.
- A new table deletes its rows with the account, and is closed to Supabase's own API. `tests/schema/account_deletion_cascade.rs` and `tests/schema/data_api_exposure.rs` fail otherwise.

## While writing

- Tests come first, against a real database. Every route is in the cross-account table.
- Input is read into typed shapes with limits. SQL is parameterized. Rust's `unsafe` is forbidden.
- Warnings are errors, for the formatter, Clippy, ESLint and the TypeScript compiler.
- No secret is in the code. GitHub scans for them and refuses a push that holds one.
- Tests make their own data. Real people's data is never used outside production.

## Dependencies

- Lockfiles are committed, and CI installs only from them. GitHub Actions are pinned to a commit.
- `cargo audit` and `npm audit` run on every push. Dependabot looks for updates every week.
- Fix times and the rule for an advisory without a fix are under "Dependencies" in the [ASVS record](../../security/asvs-l2.md).

## Before it ships

- CodeQL scans the Rust, TypeScript and workflow code. A high alert is fixed, or dismissed with a written reason.
- The change goes through the [change management policy](change-management.md).

## Help from outside

Contributions arrive as pull requests, and are read before any of our CI runs them: see [CONTRIBUTING.md](../../../CONTRIBUTING.md). Vulnerabilities are reported as [SECURITY.md](../../../SECURITY.md) says.
