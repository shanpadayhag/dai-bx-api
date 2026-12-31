# Data retention policy

- **Owner:** Shan Padayhag
- **Version:** 2027-01-05
- **Next review:** 2027-07-05

How long DaiBX keeps things, and how they go away. The [GDPR notes](../../security/gdpr-notes.md) have the full table, for each kind of data.

## Rules

- What a person writes is kept until they delete it, or delete their account.
- Everything else has an end date, and a job that enforces it.

| What | Kept for | Removed by |
| --- | --- | --- |
| Tasks, board, calendar, time tracking, schedules | until the person deletes them or the account | the person |
| Sessions, tokens, sign-in requests, counters | until they expire, at most 30 days | the daily purge |
| Notification deliveries | 2 days | the scheduler |
| Security log | 12 months | the daily purge |
| Nightly backup | 14 days, gone within 15 | the storage bucket's own rule |
| Logs in CloudWatch, DaiBX's and Accounts' | 90 days in production, 30 in development | AWS |

## Deleting an account

It takes effect at once, in one transaction, and removes everything the person owned. The security log keeps its rows, which no longer lead to anyone. Backups made before the deletion are gone within 15 days, and a restore deletes the person again. `tests/schema/account_deletion_cascade.rs` fails when a new table is left out.

## Records about DaiBX itself

Control checks, reviews, the risk register, the change log and the incident register are kept for as long as DaiBX runs.

## Checking it

`ops/check-purge.sql` shows the purge and its last runs. `ops/check-controls.sh` checks the log retention.
