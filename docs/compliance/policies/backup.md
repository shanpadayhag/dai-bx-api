# Backup policy

- **Owner:** Shan Padayhag
- **Version:** 2027-01-05
- **Next review:** 2027-07-05

DaiBX and Accounts share one database, and one backup covers both. It is made every night, encrypted before it leaves the machine that makes it, and kept for 14 days.

## What we aim for

- **At most a day of work is lost.** Up to 48 hours in the worst case, if a night fails.
- **Back within a day** of the owner starting the restore.

## How it works

- `.github/workflows/backup.yml` runs every night at about 18:37 UTC, and can be started by hand. Only `master` can run it.
- It signs in to the database as `daibx_backup`, which can read every table and change none.
- Every backup is **restored into an empty database and counted, table by table, before it is stored**. If a count differs, nothing is stored and the night fails.
- It is encrypted with a public key. The private key is not on GitHub, not at Cloudflare and not in the database.
- It is stored in a private Cloudflare R2 bucket. A lock stops anyone, the job included, from changing or deleting a file for 13 days. A rule deletes it after 14.

## What isn't in it

Sessions, tokens, unfinished sign-ins, counters, notification devices and alerts waiting to be sent. After a restore people sign in again and turn notifications back on.

## Deleted people

A deleted person is gone from every backup within 15 days. After a restore, everyone who deleted their account since that backup is deleted again before the app opens.

## The key

The private key is in the owner's password manager and in a second place that is not the owner's computer. **Without it, no backup can be opened by anyone.** Losing it means making a new pair, and backups made before that stay closed.

## Restoring

[`ops/restore-backup.md`](../../../ops/restore-backup.md) has the steps for damaged data and for a lost database. A restore is practised twice a year and after every change to the backup job, and the date goes in the evidence index.

## What can be rebuilt

The code, the schema and these documents are in git, on GitHub and on the owner's computer. Secrets are in the password manager.
