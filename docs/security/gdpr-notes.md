# GDPR notes

What personal data DaiBX holds, why, where, for how long, and how it's deleted. This covers everything stored as of api v1.14.0: identity from Accounts, sessions, tasks, the board, the calendar, time tracking, activity, schedules, notifications, the nightly backup and crash reports. People read the same facts on [dai-bx.vercel.app/privacy](https://dai-bx.vercel.app/privacy); `tests/compliance/privacy_record.rs` fails when the names in the tables below change, until the web app's page changes with them. What to do if data is lost or exposed is in `breach-procedure.md`.

## Accounts and DaiBX

Since api v1.11.0 people sign in through Accounts, the owner's shared sign-in service for DaiBX, Study Aid and Savings Tracker. Accounts and DaiBX are one controller, the owner, so DaiBX receiving a person's identity from Accounts is not a disclosure to a third party. Accounts' own notes (`accounts/docs/security/gdpr-notes.md`) cover what moved there with this release: the password, authenticator, recovery codes, email links, invites, the terms version each person was shown, remembered devices, known browsers, sign-in alerts, every account email, and the sign-in security log. The same release dropped those from DaiBX's database.

What DaiBX keeps from Accounts:
- At each sign-in it receives an ID token and keeps the account id (Accounts' `sub`, which is DaiBX's `users.id`), name and email from it, refreshed at every sign-in.
- Each session keeps the Accounts session id and the ID token, so signing out can end the Accounts session too, and a sign-out in Accounts can end the matching DaiBX sessions; both go with the session.

## Who holds the data

DaiBX is run by its owner, Shan Padayhag, as an invite-only personal service; Accounts issues the invites. The owner is the controller and the data protection officer. The owner never reads anyone's content except at that person's request. The services below process data on the owner's behalf under their standard data processing terms.

| Service | What it does | Where |
| --- | --- | --- |
| Supabase (Postgres) | stores everything listed below | Singapore (ap-southeast-1) |
| AWS Lambda | runs the API and the minute scheduler; keeps their logs in CloudWatch | Singapore (ap-southeast-1) |
| Vercel | serves the web app and forwards `/backend` requests to the API | its global edge network; requests pass through and Vercel keeps its own short-lived request logs |
| Browser push services (Apple, Google, Mozilla, Microsoft) | deliver notifications to each device a person turned them on for; the device's browser decides which service | their own infrastructure; each message is encrypted for the device (`aes128gcm`), so the service sees only its size, time to live and urgency, never the text |
| Cloudflare R2 | stores the nightly backup, encrypted before it arrives, in a private bucket | Asia-Pacific |
| GitHub Actions | makes each backup on a machine that is thrown away afterwards, and keeps no copy | wherever GitHub runs it |

## What's stored, and why

Data minimisation: each item exists because a feature needs it, and nothing is collected for analytics.

| Data | Purpose | Lawful basis |
| --- | --- | --- |
| Account id, name and email, copied from Accounts | identifying the person and showing who is signed in | contract |
| Display and planning settings: accent colour, theme, working and planning hours, time zone, check-ins and the category for tracked time | making DaiBX look and work the way the person chose | contract |
| Tasks, task groups and categories: titles, notes, dates, order, and when a group was hidden | the task list the person keeps | contract |
| The board: boards, lists and what each list does by itself when a card enters or leaves, cards with titles and notes, properties the person defines and their values, archived cards, and each card's move history, with what a move started, stopped or ticked so it can be undone | the board the person keeps | contract |
| The calendar: events with titles, notes, times, repeats and their exceptions | the calendar the person keeps | contract |
| Time tracking: when a task or card was started, paused and finished, kept as calendar events | showing where the person's time went | contract |
| Activity: what the person started, finished, moved and planned, with its title and when | showing the day on Today and Activity | contract |
| Card schedules, card triggers and group schedules, with a log of each run | creating and moving cards on the person's schedule | contract |
| Notification devices: the browser's push address and encryption keys, a device name, its time zone, when it was added and last reached, and the session that added it | sending notifications to that device, and the device list in Settings | contract: the person turns them on per device |
| Notification switches and notification deliveries: which item went to which device, and when it was due | sending only the kinds the person chose, each once | contract |
| Sessions: IP address, browser user agent, created and last-seen times, the Accounts session id and the ID token | keeping the person signed in, and ending the session when Accounts says so | contract; legitimate interest in account security |
| Sign-in requests: a hash of the state, the nonce, the PKCE verifier encrypted with AES-256-GCM, and the page to return to | finishing a sign-in that started in the same browser | contract |
| Back-channel message ids from Accounts | acting on each sign-out or erase message once | legitimate interest in security |
| Throttle counters, keyed by account | capping writes, test notifications and crash reports | legitimate interest in security |
| Security log: event type, time, IP address, user agent, a few non-personal details | detecting and investigating attacks on sessions | legitimate interest in security |
| Nightly backup: DaiBX's data and Accounts' in one encrypted file, without the rows of sessions, session tokens, sign-in requests, back-channel message ids, throttle counters, notification devices and notification deliveries | bringing people's data back if the database is lost | legitimate interest in keeping people's data safe |
| Technical logs: for each request its method, route pattern, status, duration and a request id, with the `security_ref` only on a refused one | finding and fixing faults | legitimate interest in keeping DaiBX working |
| Crash reports: when a page breaks, the kind of error, the page's name, the version and the positions in DaiBX's own scripts | finding and fixing faults | legitimate interest in keeping DaiBX working |

Tasks, notes, calendar events and time entries are free text, and people write health, money and family details into them. DaiBX treats that content as possibly sensitive personal information: it is never logged, never sent to any service except the database and the encrypted backup, and only its owner's signed-in sessions can read it. The app connects to the database as `daibx_app`, a role limited to the app's own tables.

## Cookies

Every cookie is strictly necessary for signing in, so none needs consent. All are `__Host-`, `Secure` and `HttpOnly`, so scripts can't read them and they are never sent over plain HTTP.

| Cookie | What it does | Lasts |
| --- | --- | --- |
| `__Host-daibx_access` | proves the session on each request | 15 minutes |
| `__Host-daibx_refresh` | renews the access cookie | the session's life |
| `__Host-daibx_sign_in` | ties the return from Accounts to the browser that started the sign-in | 10 minutes |

Accounts sets its own cookies on its own address; its notes list them.

The browser also keeps a few `daibx:` entries in its own storage: the appearance choice, and the last board, task group and view opened. Signing out, or a session ending, clears all of them except the appearance choice, which holds only a theme and a colour.

The security log never holds passwords, tokens, codes, secrets or email addresses: detail names are checked against a deny-list in code (`SecurityEventDetails`). Each row points to the account through `users.security_ref`, a random reference used nowhere else, never through the account id or email.

## How long it's kept

| Data | Kept until |
| --- | --- |
| Account id, name, email, settings and activity | the person deletes the account in Accounts |
| Sessions | ended (sign-out, sign-out from Accounts, 7 days idle, or 30 days after sign-in), then deleted by the daily purge |
| Tasks, board, calendar, time tracking, schedules and their run logs | the person deletes them, or deletes the account |
| Session tokens, sign-in requests, throttle counters | they expire (between 10 minutes and 30 days), then deleted by the daily purge |
| Back-channel message ids | 1 day, then deleted by the daily purge |
| Notification devices | removed in Settings, the session that added it is ended, the push service reports it gone, or the account is deleted |
| Notification deliveries | 2 days, then deleted by the scheduler |
| Security log | 12 months, then deleted by the daily purge |
| Nightly backup | 14 days, then deleted by the bucket's own rule within a day, so a deleted person is gone from every backup within 15 days |
| Lambda and scheduler logs in CloudWatch, crash reports included | 90 days in production, 30 in development |

The purge is `purge_expired_auth_data()`, which runs daily at 03:17 UTC through Supabase's `pg_cron` in each environment (`ops/schedule-purge.sql`).

## Erasure

A person deletes their account in Accounts, which asks for the password and a code. Accounts then sends DaiBX a signed erase message, and DaiBX deletes the person at once and completely, in one database transaction:
- the account row and everything it owns is deleted: sessions, tokens, notification devices and deliveries, and every task, board, card, calendar event, time entry and schedule;
- the security log keeps its rows, and an `account_deleted` row is added with `erased_by: accounts`. With the account gone, its `security_ref` matches nothing, so the rows can't be tied back to the person. They're deleted after 12 months like any other.

If DaiBX can't be reached, Accounts keeps retrying the message; one that still fails after 7 days goes to the operator (Accounts' notes, "Erasure"). There's no grace period and no undo. CloudWatch logs age out on their own schedule.

**Backups.** A deleted person stays in the encrypted backups made before the deletion until the last of them is deleted, within 15 days. After a restore, everyone Accounts deleted since that backup is deleted again before the app opens (`ops/restore-backup.md`), so a backup never brings a deleted person back.

## Crash reports

When a signed-in page breaks, the browser sends `POST /client-errors`. The API accepts only an error kind from a fixed list, one of the app's page names, a version number and up to 10 positions in DaiBX's own script files. It refuses anything else, so the error's message, which could quote what someone wrote, never leaves the browser. The log line carries no account and no `security_ref`.

## A copy of someone's data

Anyone can ask by email for a copy of what DaiBX keeps about them, and gets it within 30 days.

1. Check that the request came from the address on the account. If it didn't, answer to that address and ask.
2. As the database owner, run `psql "$DATABASE_URL" --no-psqlrc -At -v account_email='<address>' -f ops/export-person.sql > <file>.json`. It only reads. Accounts has the same script for its own data.
3. Send the file only to the address on the account, then delete it from the computer and from the sent mail.

The file leaves out session token hashes, the ID token from Accounts and the addresses and keys of notification devices: they are keys, not facts about the person. `tests/schema/export_person.rs` fails when a table is left out.

## Not yet offered

- **An export button.** People ask by email (see above).
