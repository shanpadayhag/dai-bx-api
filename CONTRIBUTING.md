# Contributing

Thank you for wanting to help. Small, focused changes are the easiest to accept.

## Before you start

- **A bug:** open an [issue](https://github.com/shanpadayhag/dai-bx-api/issues) with what you did, what you expected and what happened.
- **A feature:** open an issue first, so nobody builds something that doesn't fit.
- **A vulnerability:** don't open an issue. Follow [SECURITY.md](SECURITY.md).

## Making a change

1. Fork the repository, and branch from `master`.
2. Set it up as the [README](README.md#getting-started) describes.
3. Write the test first, then the code. New behaviour needs a test, and so does a fixed bug.
4. Run what CI runs:
   ```sh
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```
5. Commit with a one-line message like `feat: add a weekly summary`. The types are `feat`, `fix`, `refactor`, `chore`, `docs` and `test`.
6. Open a pull request and tick the checklist honestly. A box that doesn't apply is ticked too: say why beside it.

## What the code looks like

- One folder per feature in `src/features/`, each with its handlers, actions and data sources.
- Tests run against a real Postgres. Only what is outside the app is faked.
- Names say what they hold. There are no comments: a clearer name goes in their place.
- Every new route goes into `tests/features/core/cross_account_access.rs`.
- A new table deletes its rows with the account, and turns on row level security.

## What happens to your pull request

A pull request from a fork starts no checks by itself. After reading it, the maintainer pushes your branch to this repository, which runs them. That keeps unread code away from CI. You stay the author of your commits.

It can merge once every check passes. Expect an answer within 14 days.

By contributing, you agree that your work is published under the [MIT licence](LICENSE).
