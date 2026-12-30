# Backup policy

- **Owner:** Shan Padayhag
- **Version:** 2026-12-30
- **Next review:** 2027-06-30

**DaiBX keeps no backups.** The owner decided that on 2026-11-19. If the database is lost, what people wrote is gone.

## Why it says so here

A policy that promises backups nobody makes is worse than none. This one records the decision, what it means, and when it is made again.

## What this means

- Nothing can be restored: not after a supplier's failure, a bad migration, or a mistake.
- A deleted account is really gone, at once. No copy brings it back.
- Restoring can't be tested, so there is no evidence of a tested restore.

It is an accepted risk, R-09, for an invite-only service whose owner is its main user.

## What still protects the data

- Supabase looks after the disks the database is on. That does nothing against deletion.
- The app's own account, `daibx_app`, can't drop or change tables.
- Migrations run on development first, and against a fresh database in CI.
- Changes that must succeed together run in one transaction.

## What can be rebuilt

The code, the schema and these documents are in git, on GitHub and on the owner's computer. Secrets are in the password manager.

## When it is decided again

Before sign-ups open to everyone. From then on, other people's data is at stake, not mainly the owner's.
