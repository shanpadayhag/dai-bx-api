# Cryptography policy

- **Owner:** Shan Padayhag
- **Version:** 2026-12-30
- **Next review:** 2027-06-30

Which cryptography DaiBX uses, and how its keys are looked after. The full inventory, key by key, is under "Key management and cryptography inventory" in the [ASVS record](../../security/asvs-l2.md).

## Rules

- **In transit:** everything travels over TLS 1.2 or later. The database connection checks Supabase's certificate against its root, and never falls back.
- **At rest:** Supabase and AWS encrypt their disks. Session tokens are stored only as SHA-256 hashes, and sign-in verifiers only encrypted.
- **Algorithms:** AES-256-GCM for encryption, SHA-256 for hashing, ES256 for signatures. Nothing weaker than 128 bits of security.
- **Libraries:** maintained, widely used ones. DaiBX never invents its own cryptography.
- **Randomness:** from the operating system only.

## Keys and secrets

- Each has one purpose, except `TOTP_KEYS`, which DaiBX shares with Accounts until Accounts has a key of its own.
- They live in the password manager and in the encrypted settings of the service that uses them. Production and development have their own database password and origin secret.
- They are never in the code, a log, a chat, an issue or a commit.
- A key is replaced at once when it may have leaked. The [breach procedure](../../security/breach-procedure.md) says how, for each one.

## The owner's computer

Its disk is encrypted, because it holds secrets for production. The recovery key is kept somewhere else. Until that is finished it is R-10 in the risk register.
