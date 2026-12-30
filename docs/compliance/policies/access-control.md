# Access control policy

- **Owner:** Shan Padayhag
- **Version:** 2026-12-30
- **Next review:** 2027-06-30

Who can reach what, and how that is kept small.

## People who use DaiBX

- They sign in through Accounts, with a password and a second factor. DaiBX has no other way in.
- Each person reaches only their own data. An id that belongs to someone else is answered as not found.
- There are no admin accounts and no shared resources. The access rules are in the [ASVS record](../../security/asvs-l2.md), and `tests/features/core/cross_account_access.rs` holds every route to them.

## The owner's access

- Only the owner has access to GitHub, Vercel, AWS, Supabase and the Google account that sends Accounts' email.
- Each of those uses a passkey or a second factor.
- The AWS root user has no access key and is not used day to day.
- Each secret has one purpose and lives in the password manager. Copies exist only where the software needs them.
- The computer used for this has an encrypted disk, a firewall and a screen that locks within 5 minutes.
- The owner reads someone's content only when that person asks, and only what the request needs.

What isn't finished yet is in the risk register, under R-01 and R-10.

## Software

- The API and scheduler connect to the database as `daibx_app`, which can't change the schema or alter the security log. Migrations use the owner role.
- A deploy gets a short-lived AWS role, limited to its own environment. Production's secrets open only for a version tag.
- Workflows start with read-only permission.

## Reviews

Every six months the owner lists who and what can reach each platform, removes what isn't needed, and records the date. A leaked secret is replaced at once, following the [breach procedure](../../security/breach-procedure.md).
