# ASVS 5.0 Level 2 record

This maps every Level 1 and Level 2 requirement in OWASP ASVS 5.0, one table per chapter, to where DaiBX meets it, or why it doesn't apply. Requirement numbers and levels come from the OWASP ASVS repository (`5.0/en`, commit `2b47a9d`, 15 October 2026). The requirement summaries below are paraphrased; read the standard for the exact wording.

**Status key**
- **Met:** implemented, with a pointer to the code or the test that proves it.
- **Met, documented deviation:** implemented differently from the letter of the requirement, for a reason written here.
- **Not applicable:** DaiBX has no such feature.
- **Gap (F*n*):** not met yet; the numbered fix is tracked for this release.
- **Moved to Accounts:** since api v1.11.0 people sign in through Accounts, the shared sign-in service, and this requirement is met there: see the same row in `accounts/docs/security/asvs-l2.md`.

Since api v1.11.0 DaiBX is a confidential OpenID Connect client of Accounts. Passwords, authenticator codes, recovery codes, email links, invites, the breached-password check and every account email live in Accounts; the same release removed them from DaiBX (Accounts spec task T21). DaiBX keeps its own sessions, created from a verified ID token, and ends them when Accounts says so.

Paths are relative to the API repository unless they start with `web:`.

## Documentation the requirements ask for

### Anti-automation (6.1.1, 6.3.1)

Sign-in, code and email limits belong to Accounts: see "Anti-automation" in its record. DaiBX never locks an account, and its own limits answer `429` with a `Retry-After` header (`src/features/throttling/`):

- **Writes:** 600 in 10 minutes per account, account changes included.
- **Test notifications:** 5 an hour per account.
- **Crash reports:** 20 an hour per account.
- **Client IP:** it comes from `x-vercel-forwarded-for`, which Vercel sets. The API refuses every call that doesn't carry the website's `ORIGIN_SECRET` (F17), so a caller can't skip Vercel to pick their own IP address.

### Signing in (6.1.2, 6.1.3, 6.3.4)

The only way into DaiBX is a completed Accounts sign-in:

| Step | What happens | Where |
| --- | --- | --- |
| Start | the API stores a single-use sign-in request (state, nonce, PKCE verifier) and sends the browser to Accounts | `GET /auth/sign-in/start` |
| Accounts | the person proves themselves with a password and a second factor, as Accounts' record documents | Accounts |
| Return | the API checks `state` and `iss`, swaps the code for an ID token with its client secret, verifies the token, and creates a DaiBX session | `GET /auth/callback` |

Password rules, context-specific words and every Accounts sign-in path are in Accounts' record. DaiBX has no other way in: no password of its own, social sign-in, magic links, SMS or API keys.

### Session lifetimes and concurrency (7.1.1, 7.1.2)

- **Tokens:** an access token lives 15 minutes. The refresh token renews it, rotates on every use, and is good for 7 days. A replaced refresh token is accepted once more within 30 seconds (two tabs renewing at once); after that, any use counts as theft and ends the session.
- **Inactivity:** a session unused for 7 days ends.
- **Absolute limit:** every session ends 30 days after sign-in, whatever its activity.
- **Deviation from NIST SP 800-63B:** its AAL2 guidance asks for re-authentication within hours, not weeks. DaiBX deviates on purpose. It holds one person's own tasks, not money or other people's data. Every session token is server-side and revocable. Any change to the account's security happens in Accounts, which asks for the password and a code again. The person can see and end sessions at any time. Under these conditions a 7-day idle and 30-day absolute window is a reasonable trade for not typing a code daily.
- **Concurrent sessions:** unlimited. Each sign-in is its own DaiBX session, tied to the Accounts session it came from. Accounts' devices list shows the Accounts sessions; ending one there ends the DaiBX sessions started from it, and "sign out everywhere" ends them all.

### Input rules and checks across data (2.1.1, 2.1.2)

Every request body is JSON, at most 64 KB (`DefaultBodyLimit`, `src/lib.rs`), and is read into typed entities: each endpoint uses only the fields it names, and a missing or wrongly typed field is refused. Text is trimmed, and a value that is empty after trimming is refused where a name is required. Lengths are counted in characters, not bytes.

| Value | Rule |
| --- | --- |
| Name | 1 to 100 characters |
| Task name, card title | 1 to 500 characters |
| Task group name | 1 to 500 characters |
| Board name, list name | 1 to 100 characters |
| Category, property and option names | 1 to 50 characters |
| Card notes | at most 20,000 characters |
| Card text property | at most 500 characters |
| Card number property | at most 15 whole and 6 decimal digits |
| Planned calendar block title | 1 to 200 characters |
| Repeats | an interval of 1 to 99, at most 999 occurrences, block length at most 1,440 minutes |
| Dates and times | ISO 8601 with a time zone from the IANA database |
| Push device | an `https` address on a known push service, at most 1,000 characters (see "Services DaiBX talks to") |
| Ids | UUIDs; an id that isn't the caller's own is answered as not found |

The email address isn't input: it comes from Accounts' ID token at each sign-in.

Checks across combined data, made in the same transaction as the write:
- a task's parent must be in the same group and the same account, and a move can't put a task under itself or nest deeper than 32 levels;
- a card is a task, a group or on its own, never two of these, and its task or group must belong to the same account;
- a card's list must be on the card's board, and a property value must match its property's type and options;
- a card trigger's target list must be on the same board, and a schedule's category and card must belong to the same account;
- a calendar event ends after it starts; a task or card that is already running can't be started again, and a running event must be finished before its times change or it is deleted.

### Business limits (2.1.3, 2.3.2)

Per account and per call, enforced in code with a test each:

| Limit | Value |
| --- | --- |
| Writes | 600 in 10 minutes per account (`allow_write`); more get `429` |
| Test notifications | 5 an hour per account, however many devices it has |
| Notification devices | 10 per account |
| Crash reports | 20 an hour per account |
| Blocks in one accepted plan | 200 |
| Properties per board | 20 |
| Options per property | 50 |
| Schedules per card | 20 |
| Tasks in one group import | 2,000 |
| Archived cards per page, card moves per page, schedule runs per page | 50, 50, at most 100 |
| Scheduler work per minute | 100 due schedules and 100 idle cards per run |

Sign-in, code and email limits are in Accounts' record.

### Group import file (5.1.1)

The only upload is the task-group import, `POST /task-groups/import`, and its preview, `POST /task-groups/import/preview`, which writes nothing. It is JSON, at most 1 MB, read into memory and never stored as a file. It holds a group name (1 to 500 characters) and up to 2,000 tasks nested at most 32 deep, each name following the task name rule. A task may point to a card, which must be one of the caller's own. Anything else is refused with the path of the first problem, and nothing is written unless the whole file is valid.

### Access rules (8.1.1, 8.1.2)

- **Who can do what:** DaiBX has one kind of user. A signed-in person can read and change only their own data: every query is scoped by the session's user id, and an id belonging to anyone else is answered as not found, never forbidden. There are no admin or shared resources in the API.
- **Signed out:** only `GET /health`, `POST /auth/refresh` (which needs a valid refresh cookie), `GET /auth/sign-in/start`, `GET /auth/callback` and `POST /auth/backchannel` (which acts only on a logout token signed by Accounts) work without a session. The route table in `tests/features/core/cross_account_access.rs` lists every route as signed-in or signed-out, and a route missing from it fails the suite.
- **The operator:** DaiBX has no operator binary. The owner runs the `ops/` scripts with the database owner role, and registers DaiBX as a client with Accounts' operator CLI. The owner never reads anyone's content except at that person's request.
- **Fields:** a person can change only the fields each endpoint lists. Owner ids, creation times, `security_ref` and server-set values can't be set through the API, the account id and email come only from Accounts' ID token, and the name is copied from it again at every sign-in; each request entity names exactly the fields it accepts.
- **The database:** the app connects as `daibx_app`, which can read and write the app's tables, and only add and read rows in `security_events`, never change or delete them.

### Key management and cryptography inventory (11.1.1, 11.1.2)

| Use | Algorithm | Key or secret | Where it lives | Replaced |
| --- | --- | --- | --- | --- |
| Session and refresh tokens, sign-in request state | 32 random bytes from the operating system; stored only as SHA-256 | none | `src/core/security/opaque_token.rs` | on every use or at expiry |
| PKCE verifiers of sign-in requests | AES-256-GCM, bound to the sign-in request id | `TOTP_KEYS`, versioned (`v1:…,v2:…`), `TOTP_KEY_CURRENT` seals | Lambda environment and the password manager | a new version added when one may have leaked; requests live 10 minutes |
| Accounts ID and logout tokens (checked, not signed) | ES256 | Accounts' public keys from its JWKS | memory, 24 hours | when Accounts rotates its keys |
| Accounts client secret | 32 random bytes, sent with HTTP Basic | `ACCOUNTS_CLIENT_SECRET` | Lambda environment | `operator client rotate-secret` in Accounts; the old one works for 24 hours |
| Push sender identity | ES256 (VAPID, RFC 8292) | `VAPID_PRIVATE_KEY` | Lambda environment and the password manager | a new key pair; every device then turns notifications on again |
| Push message contents | `aes128gcm` (RFC 8291), per device | the device's own public key and secret, from its browser | `push_devices` | when the browser renews its subscription |
| Request origin | 64 random hex characters, compared in constant time | `ORIGIN_SECRET` | Vercel Production and the API Lambda | at once if Vercel or the Lambda may be exposed (see `breach-procedure.md`) |
| Database connection | TLS, `verify-full` against the Supabase root CA | the `daibx_app` password | Lambda environment | at once if it may have leaked |

`TOTP_KEYS` keeps its name from when it also sealed authenticator secrets; in DaiBX it now seals only sign-in requests. Accounts holds the same versions until its own follow-up 1 gives it a key of its own (its deviation D5).

Rules: keys come only from a cryptographic random source, never from code or the repository; each key has one purpose; a secret is never logged or printed; the owner is the only person with access, and every key is in the password manager.

### Services DaiBX talks to (13.1.1, 13.2.4, 13.2.5)

| From | To | Why | How |
| --- | --- | --- | --- |
| Browser | `dai-bx.vercel.app` | pages and `/backend` calls | HTTPS only (HSTS) |
| Vercel (`web/src/proxy.ts`) | the API Lambda's Function URL | forwarding `/backend` | HTTPS, with `ORIGIN_SECRET` |
| API and scheduler Lambdas | Supabase session pooler, `aws-0-ap-southeast-1.pooler.supabase.com:5432` | the database | TLS `verify-full` |
| API Lambda | Accounts at `ACCOUNTS_ISSUER` (`sp-account.vercel.app` in prod) | swapping sign-in codes, fetching signing keys | HTTPS, HTTP Basic client secret, 5-second timeout, no redirects |
| API and scheduler Lambdas | browser push services: `fcm.googleapis.com`, `updates.push.services.mozilla.com`, `*.push.apple.com`, `*.notify.windows.com` | notifications and test notifications | HTTPS, VAPID, encrypted contents, 5-second timeout, no redirects |
| Accounts | `dai-bx.vercel.app/backend/auth/backchannel`, through the web proxy | sign-out and erase messages | HTTPS, a signed logout token |
| EventBridge | the scheduler Lambda | the minute run | AWS-internal invoke |
| GitHub Actions | Supabase, AWS Lambda | migrations, deploys | TLS; short-lived AWS role for deploys |
| GitHub Actions, nightly | Supabase, Cloudflare R2 (`daibx-backups`), CloudWatch | the backup, and the note that it was made | TLS; the `daibx_backup` login, a key for that bucket only, a short-lived AWS role; encrypted before upload |
| CloudWatch alarms | the owner's email, through SNS | telling the owner that something is wrong | the alarm's name only |

That table is the allowlist. The database and Accounts addresses are fixed by configuration (`DATABASE_URL`, `ACCOUNTS_ISSUER`). A push address comes from the person's browser, so it is accepted only as plain `https` on one of the four push services above, with no login or port, at most 1,000 characters (`src/features/notifications/entities/push_endpoint.rs`). No request can name any other host, URL or file for the server to fetch, and the HTTP client follows no redirects (`src/core/http_client.rs`), so a request can't send the server anywhere else.

### Data classification (14.1.1, 14.1.2, 14.2.4)

| Level | What | Required protection |
| --- | --- | --- |
| Secret | tokens, sign-in verifiers, keys, client and origin secrets, push device secrets, connection strings | never stored in plain form (hashed or encrypted as in the crypto table, or kept only in the Lambda environment), never logged, never returned after creation, never in a URL query |
| Sensitive | tasks, notes, cards, calendar events, time tracking, schedules | only the owner's sessions can read it; never logged; `Cache-Control: no-store` on every API response; deleted with the account |
| Personal | name, email, IP addresses, user agents, sign-in times, push devices | kept only as long as the GDPR notes say; IP addresses and user agents only in sessions and the security log; email never in the security log |
| Public | the changelog, landing page and app code | none beyond integrity |

Every level travels only over TLS. Logs follow the log inventory below, and retention follows `gdpr-notes.md` (CloudWatch 90 days in production, 30 in development).

### Dependencies (15.1.1, 15.1.2)

- **Inventory:** `Cargo.lock` and `web:package-lock.json` are committed and are the full list, with exact versions. CI installs only from them.
- **Checks:** `cargo audit` and `npm audit` run in each CI on every push and fail it on a known advisory. Dependabot checks both repos and the GitHub Actions they use weekly and opens update requests.
- **Fix times:** a critical or high advisory in code that runs in production is fixed or replaced within 7 days; a moderate one within 30 days; one only in build or test tools, or in code that isn't compiled, by the next release. An advisory with no fix, or in code that is never compiled, is recorded with its reason and a review date in the audit configuration (`.cargo/audit.toml`, `web:` `audit:dependencies`) and checked again by that date.

### Resource-heavy functions (15.1.3)

| Function | Cost | Guard |
| --- | --- | --- |
| Sign-in return | one HTTPS call to Accounts, and a JWKS fetch at most once a minute | 5-second timeout; the sign-in request is single use |
| Sending notifications | one HTTPS call per device | 5-second timeout per call; at most 10 devices and 5 test notifications an hour per account |
| Starting a sign-in | one row, without a session | the origin secret; rows are cleared daily; no count (R-21) |
| Search | a text search over the person's own rows | needs a session; a page size and the request timeout |
| Planning a day | reads the person's tasks and events, then up to 200 inserts on accepting | needs a session; one day per request, 200 blocks, the write limit |
| Group import | up to 1 MB of JSON and 2,000 inserts | the limits above, one transaction |
| Calendar range reads | expanding repeating events | at most 7 days per request, 999 occurrences per series |
| The minute scheduler | due schedules, idle cards and notifications | 100 schedules and 100 cards per run |
| Every request | Lambda time and memory | a request timeout, 64 KB bodies, and the write limit |

### Log inventory (16.1.1, 16.2.3)

| Log | Written by | Holds | Kept | Goes to |
| --- | --- | --- | --- | --- |
| API logs | `daibx-api-*` through `tracing`, as JSON | one line per request (method, route pattern, status, duration, request id; `security_ref` only on a refused one), refused sign-in returns with their reason, internal errors with the same request id, and crash reports from signed-in pages (`src/features/browser_errors/`); never bodies, cookies, tokens or content | 90 days prod, 30 dev | CloudWatch Logs, `ap-southeast-1` |
| Scheduler logs | `daibx-scheduler-*` | each run's counts, push send failures | 90 days prod, 30 dev | CloudWatch Logs, `ap-southeast-1` |
| Security log | the API, table `security_events` | sign-ins through Accounts, ended sessions, refresh token reuse, push devices added and removed, erasure; with time, IP, user agent and a pseudonymous `security_ref` | 12 months | Supabase |
| Vercel request logs | Vercel | request lines for pages and `/backend` | Vercel's own retention | Vercel |
| CI logs | GitHub Actions | build, test, deploy and backup steps, the last with row counts only; secrets masked | GitHub's retention | GitHub |

CloudWatch counts `ERROR` lines and crash reports, and an alarm emails the owner (`ops/set-up-alarms.sh`, [runbook](../runbook.md)). The email names the alarm and carries no log content.

Logs go nowhere else: no third-party log service, no email of log content. The API's log calls are the only writers, and their fields are fixed in code.

## V1 Encoding and Sanitization

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 1.1.1 | 2 | Input is decoded to its canonical form once, before use | Met | axum's extractors decode paths and query strings once, and each body is parsed once as JSON |
| 1.1.2 | 2 | Output is encoded as the last step before its interpreter | Met | React escapes at render, notification text is serialized as JSON, and SQL values are bound |
| 1.2.1 | 1 | HTTP, HTML and similar output is encoded for its context | Met | API bodies are serialized JSON and the web app renders through React |
| 1.2.2 | 1 | Dynamic URLs encode untrusted data and allow only safe protocols | Met | `web:src/features/calendar/data_sources/backend/calendar-event-source.ts` encodes path and query values; note links pass the Markdown URL filter in `web:src/features/board/components/card-notes.tsx` |
| 1.2.3 | 1 | JavaScript and JSON built dynamically are escaped | Met | JSON comes from `serde` and `JSON.stringify`; the inline scripts in `web:src/app/layout.tsx` are constants, and a production page runs only the inline scripts it was built with (3.4.3) |
| 1.2.4 | 1 | Database queries are parameterized | Met | every query is a static `sqlx` statement with bound values, for example `src/features/cards/data_sources/postgres` |
| 1.2.5 | 1 | OS commands can't be injected | Not applicable | the deployed binaries run no OS commands |
| 1.2.6 | 2 | LDAP injection is prevented | Not applicable | no LDAP |
| 1.2.7 | 2 | XPath injection is prevented | Not applicable | no XPath or XML |
| 1.2.8 | 2 | LaTeX is processed safely | Not applicable | no LaTeX |
| 1.2.9 | 2 | Regular expression metacharacters are escaped | Not applicable | the API has no regex dependency and the web app builds no expression from input |
| 1.3.1 | 1 | HTML from rich-text editors is sanitized | Not applicable | there is no HTML editor; notes are Markdown and raw HTML isn't rendered |
| 1.3.2 | 1 | `eval` and similar dynamic code are avoided | Met | neither the API nor `web:src` uses `eval` or `new Function` |
| 1.3.3 | 2 | Data bound for dangerous contexts is made safe first | Met | the contexts in use are SQL and HTML, covered by 1.2.4 and 1.2.1 |
| 1.3.4 | 2 | User-supplied SVG can't carry scripts | Not applicable | users can't upload SVG, and an image in a note loads through `<img>`, where scripts don't run |
| 1.3.5 | 2 | Markdown and similar user content is sanitized | Met | `web:src/features/board/components/card-notes.tsx` renders notes with `react-markdown`, without raw HTML |
| 1.3.6 | 2 | Server-side request forgery is prevented | Met | Accounts' address is configuration; a push address from the browser must be plain `https` on one of four push services: `src/features/notifications/entities/push_endpoint.rs` (`rejects_look_alike_hosts`, `rejects_plain_http_ip_literals_logins_and_ports`); no redirects are followed (`src/core/http_client.rs`) |
| 1.3.7 | 2 | Templates aren't built from untrusted input | Met | there is no template engine; notification text is built in code |
| 1.3.8 | 2 | JNDI injection is prevented | Not applicable | no JNDI |
| 1.3.9 | 2 | Content sent to memcache is sanitized | Not applicable | no memcache |
| 1.3.10 | 2 | Format strings can't be abused | Met | Rust format strings are fixed at compile time |
| 1.3.11 | 2 | Mail input can't inject SMTP or IMAP commands | Not applicable | DaiBX sends no email since api v1.11.0; Accounts sends every account email |
| 1.4.1 | 2 | Memory-safe operations prevent buffer overflows | Met | safe Rust only: `unsafe_code = "forbid"` in `Cargo.toml` |
| 1.4.2 | 2 | Integer overflow is prevented | Met | numeric input is typed and range-checked, for example `src/core/recurrence.rs` and `src/features/cards/entities/card.rs` |
| 1.4.3 | 2 | Memory is released without dangling references | Met | Rust ownership, with `unsafe` forbidden |
| 1.5.1 | 1 | XML parsers are locked down | Not applicable | no XML parsing |
| 1.5.2 | 2 | Deserialization of untrusted data is safe | Met | `serde` parses into fixed types, and the client can't choose a type: `src/core/recurrence.rs` |

## V2 Validation and Business Logic

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 2.1.1 | 1 | Documentation defines input validation rules | Met | "Input rules and checks across data" above |
| 2.1.2 | 2 | Documentation defines checks across combined data | Met | "Input rules and checks across data" above |
| 2.1.3 | 2 | Business limits are documented, per user and overall | Met | "Business limits" above |
| 2.2.1 | 1 | Input is validated against business expectations | Met | limits and allowed values live in the entities, for example `src/features/cards/entities/card.rs` and `src/features/card_schedules/entities/card_schedule.rs` |
| 2.2.2 | 1 | Validation is enforced at a trusted service layer | Met | the API validates everything; checks in the web app are for convenience only |
| 2.2.3 | 2 | Combinations of related values are checked | Met | `src/features/calendar_events/entities/calendar_event.rs`, `src/features/calendar_events/entities/event_series.rs`, `src/core/recurrence.rs` |
| 2.3.1 | 1 | Flows run in order, without skipped steps | Met | a sign-in return is accepted only for a single-use, 10-minute sign-in request started in the same browser: `src/features/sign_in_requests/`; `tests/features/auth/accounts_sign_in.rs` |
| 2.3.2 | 2 | Business limits are enforced as documented | Met | "Business limits" above |
| 2.3.3 | 2 | Business operations commit or roll back as a whole | Met | actions run in database transactions, for example `src/features/auth/actions/finish_accounts_sign_in.rs` |
| 2.3.4 | 2 | Locks stop limited resources being over-allocated | Met | changes take the parent's lock before checking a limit: `src/features/boards/actions/lock_board.rs` |
| 2.4.1 | 2 | Anti-automation limits excessive use | Met, documented deviation | 600 writes in 10 minutes per account, account changes included (F10); `tests/features/account/write_limit.rs`. Reads (search, planning, calendar) need a session and have no count of their own: each is bounded by a page size or date range and the request timeout. Starting a sign-in needs no session and is not counted; its rows are cleared daily (accepted, R-21) |

## V3 Web Frontend Security

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 3.2.1 | 1 | Responses can't render in the wrong browser context | Met | API responses are JSON with `nosniff` (F1, `tests/features/core/response_headers.rs`); pages get the CSP and `nosniff` (F13, `web:src/security-headers.test.ts`) |
| 3.2.2 | 1 | Text is rendered with safe functions | Met | React renders text nodes, and `dangerouslySetInnerHTML` is used only for constants in `web:src/app/layout.tsx` |
| 3.3.1 | 1 | Cookies are `Secure` and prefixed | Met | all three cookies (access, refresh, sign-in) are `__Host-` and `Secure`: `src/core/cookie.rs` |
| 3.3.2 | 2 | Each cookie's `SameSite` fits its purpose | Met | `Lax` for all three: they're first-party (the browser reaches the API through the web app's own `/backend` proxy), the sign-in cookie must survive the top-level return from Accounts, and state-changing requests are separately protected (3.5.1) |
| 3.3.3 | 2 | Cookies use the `__Host-` prefix unless shared | Met | none are shared |
| 3.3.4 | 2 | Script-hidden values are `HttpOnly` and only sent by `Set-Cookie` | Met | session and sign-in cookies are `HttpOnly` and never appear in response bodies |
| 3.4.1 | 1 | HSTS is sent for at least a year, including subdomains | Met | Vercel sends a two-year policy with `includeSubDomains` (checked live on 2026-11-18) |
| 3.4.2 | 1 | CORS origins are fixed or allowlisted | Not applicable | no CORS headers are sent: `tests/features/core/cross_origin_headers.rs` |
| 3.4.3 | 2 | A Content Security Policy is sent | Met | `web:src/core/security/security-headers.ts` on every page (F13). Since web v3.13.0 production allows no `'unsafe-inline'` script: `web:scripts/lock-page-policies.ts` gives each page the SHA-256 hashes of its own inline scripts and those of the not-found and error pages, and the deploy stops if a page lost its policy (`web:scripts/check-output-policies.ts`). Styles still allow inline. `web:src/security-headers.test.ts`, `web:scripts/page-policies.test.ts`, `web:scripts/output-policies.test.ts`; no violations on a production build, signed in and out, on 2026-12-30 |
| 3.4.4 | 2 | `X-Content-Type-Options: nosniff` is on every response | Met | API: `tests/features/core/response_headers.rs` (F1); pages: `web:src/security-headers.test.ts` (F13) |
| 3.4.5 | 2 | A referrer policy limits leakage | Met | `Referrer-Policy: strict-origin-when-cross-origin` on every page (F13); `web:src/security-headers.test.ts` |
| 3.4.6 | 2 | `frame-ancestors` prevents embedding | Met | `frame-ancestors 'none'` in the CSP (F13); `web:src/security-headers.test.ts` |
| 3.5.1 | 1 | Cross-origin requests to sensitive functions are rejected | Met | non-GET requests need `Sec-Fetch-Site: same-origin`, or an `Origin` listed in `APP_ORIGINS`, and a JSON body: `src/core/middlewares/csrf_protection.rs`; `tests/features/core/csrf_protection.rs` |
| 3.5.2 | 1 | If relying on CORS preflight, it can't be bypassed | Not applicable | DaiBX doesn't rely on CORS; the API sends no CORS headers, and 3.5.1's checks apply instead |
| 3.5.3 | 1 | Sensitive functions use unsafe HTTP methods | Met | every change is `POST`, `PATCH`, `PUT` or `DELETE`; `GET` endpoints only read, except the two sign-in steps, which are redirects that can't change anything a person made (7.6.2) |
| 3.5.4 | 2 | Separate applications live on separate hostnames | Met | DaiBX has one web app, on `dai-bx.vercel.app` (v2 and its site were retired on 2026-10-29); each API Lambda has its own Function URL host |
| 3.5.5 | 2 | `postMessage` origins and syntax are checked | Not applicable | the web app listens for no `postMessage` events |
| 3.7.1 | 2 | Only supported client technologies are used | Met | current browsers' standard features, with no plugins |
| 3.7.2 | 2 | Automatic redirects to other hosts are allowlisted | Met | return paths must stay on the site: `web:src/features/auth/entities/return-path.ts` |

## V4 API and Web Service

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 4.1.1 | 1 | Each response's `Content-Type` matches its body | Met | the API returns `application/json` and Next.js returns HTML with a UTF-8 charset |
| 4.1.2 | 2 | Only user-facing addresses redirect HTTP to HTTPS | Met, documented deviation (D3) | Vercel redirects plain HTTP to HTTPS on every path, including `/backend`. The web app is the only intended caller and always uses HTTPS, session cookies are `__Host-` and `Secure` (`src/core/cookie.rs`), and HSTS keeps browsers on HTTPS. Accepted by the owner on 2026-11-18 |
| 4.1.3 | 2 | Headers set by intermediaries can't be overridden | Met | `web:src/proxy.ts` replaces any `x-daibx-origin-secret` the browser sent, and the API refuses calls without it (F17); `tests/features/core/origin_secret.rs`, `web:src/proxy.test.ts` |
| 4.2.1 | 2 | All components agree on HTTP message boundaries | Met | Vercel and Lambda parse HTTP, and the API receives whole requests through `lambda_http` |
| 4.3.1 | 2 | GraphQL query cost is limited | Not applicable | no GraphQL |
| 4.3.2 | 2 | GraphQL introspection is off in production | Not applicable | no GraphQL |
| 4.4.1 | 1 | WebSockets use TLS | Not applicable | no WebSockets |
| 4.4.2 | 2 | WebSocket handshakes check `Origin` | Not applicable | no WebSockets |
| 4.4.3 | 2 | WebSockets use compliant session tokens | Not applicable | no WebSockets |
| 4.4.4 | 2 | WebSocket tokens come from the authenticated session | Not applicable | no WebSockets |

## V5 File Handling

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 5.1.1 | 2 | Documentation defines allowed files and sizes | Met | "Group import file" above |
| 5.2.1 | 1 | Only files of a manageable size are accepted | Met | group imports stop at 1 MiB (`src/features/tasks/entities/group_import.rs`, `src/features/tasks/handlers/post_task_group_import.rs`) |
| 5.2.2 | 1 | File extension and contents are checked | Met | the picker asks for JSON (`web:src/features/tasks/components/import-group-dialog.tsx`), and the contents must parse and fit the import shape (`web:src/features/tasks/entities/group-import-preview.ts`, `src/features/tasks/entities/group_import.rs`) |
| 5.2.3 | 2 | Archives are checked before unpacking | Not applicable | archives aren't accepted |
| 5.3.1 | 1 | Uploaded files can't execute from public folders | Not applicable | the API stores and serves no uploaded files |
| 5.3.2 | 1 | File paths don't come from user file names | Not applicable | the API doesn't work with file paths |
| 5.4.1 | 2 | User file names are ignored or validated on download | Not applicable | the API stores and serves no uploaded files |
| 5.4.2 | 2 | Served file names are encoded | Not applicable | the API stores and serves no uploaded files |
| 5.4.3 | 2 | Untrusted files are scanned for malware | Not applicable | the API stores and serves no uploaded files |

## V6 Authentication

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 6.1.1 | 1 | Anti-automation controls are documented | Moved to Accounts | the same row in Accounts' record |
| 6.1.2 | 2 | A list of context-specific words is documented | Moved to Accounts | the same row in Accounts' record |
| 6.1.3 | 2 | All authentication paths are documented | Moved to Accounts | the same row in Accounts' record |
| 6.2.1 | 1 | Passwords are at least 8 characters, 15 recommended | Moved to Accounts | the same row in Accounts' record |
| 6.2.2 | 1 | Users can change their password | Moved to Accounts | the same row in Accounts' record |
| 6.2.3 | 1 | Changing it needs the current and new password | Moved to Accounts | the same row in Accounts' record |
| 6.2.4 | 1 | New passwords are checked against at least the top 3,000 that fit the policy | Moved to Accounts | the same row in Accounts' record |
| 6.2.5 | 1 | No composition rules | Moved to Accounts | the same row in Accounts' record |
| 6.2.6 | 1 | Password fields are masked, with an optional reveal | Moved to Accounts | the same row in Accounts' record |
| 6.2.7 | 1 | Paste and password managers work | Moved to Accounts | the same row in Accounts' record |
| 6.2.8 | 1 | Passwords are verified exactly as typed | Moved to Accounts | the same row in Accounts' record |
| 6.2.9 | 2 | Passwords of at least 64 characters are allowed | Moved to Accounts | the same row in Accounts' record |
| 6.2.10 | 2 | No forced periodic rotation | Moved to Accounts | the same row in Accounts' record |
| 6.2.11 | 2 | The context words are enforced | Moved to Accounts | the same row in Accounts' record |
| 6.2.12 | 2 | New passwords are checked against breached passwords | Moved to Accounts | the same row in Accounts' record |
| 6.3.1 | 1 | Brute-force controls are implemented as documented | Moved to Accounts | the same row in Accounts' record |
| 6.3.2 | 1 | No default accounts | Moved to Accounts | the same row in Accounts' record |
| 6.3.3 | 2 | Multi-factor authentication is required | Moved to Accounts | the same row in Accounts' record |
| 6.3.4 | 2 | No undocumented paths; strength is consistent | Moved to Accounts | the same row in Accounts' record |
| 6.4.1 | 1 | Initial secrets are random, expire, and can't become the password | Moved to Accounts | the same row in Accounts' record |
| 6.4.2 | 1 | No password hints or secret questions | Moved to Accounts | the same row in Accounts' record |
| 6.4.3 | 2 | Password reset doesn't bypass MFA | Moved to Accounts | the same row in Accounts' record |
| 6.4.4 | 2 | Replacing a lost factor needs the same proof as enrolment | Moved to Accounts | the same row in Accounts' record |
| 6.5.1 | 2 | Recovery codes and TOTP codes work once | Moved to Accounts | the same row in Accounts' record |
| 6.5.2 | 2 | Secrets under 112 bits are stored with a password hash and salt | Moved to Accounts | the same row in Accounts' record |
| 6.5.3 | 2 | Secrets come from a CSPRNG | Moved to Accounts | the same row in Accounts' record |
| 6.5.4 | 2 | Recovery codes have at least 20 bits of entropy | Moved to Accounts | the same row in Accounts' record |
| 6.5.5 | 2 | TOTP codes live 30 seconds; out-of-band codes 10 minutes | Moved to Accounts | the same row in Accounts' record |
| 6.6.1 | 2 | Phone and SMS codes are restricted | Moved to Accounts | the same row in Accounts' record |
| 6.6.2 | 2 | Out-of-band codes are bound to their request | Moved to Accounts | the same row in Accounts' record |
| 6.6.3 | 2 | Out-of-band codes are rate limited | Moved to Accounts | the same row in Accounts' record |
| 6.8.1 | 2 | Identities can't be spoofed across identity providers | Met | Accounts is DaiBX's only identity provider, and a person is the Accounts `sub`, which is DaiBX's `users.id`: `src/features/users/actions/record_accounts_user.rs` |
| 6.8.2 | 2 | Assertion signatures are validated | Met | ID tokens are checked for an ES256 signature from Accounts' published keys before any claim is read: `src/features/accounts_client/actions/verify_accounts_token.rs` |
| 6.8.3 | 2 | SAML assertions are used once | Not applicable | no SAML |
| 6.8.4 | 2 | Authentication strength from an IdP is checked | Not applicable | Accounts always requires a password and a second factor; there is no weaker level for DaiBX to tell apart |

## V7 Session Management

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 7.1.1 | 2 | Idle and absolute limits are documented, with any NIST deviation justified | Met, documented deviation | "Session lifetimes and concurrency" above |
| 7.1.2 | 2 | Concurrent-session behaviour is documented | Met | "Session lifetimes and concurrency" above |
| 7.1.3 | 2 | Federated session coordination is documented | Met | Accounts' record, "Single sign-on between Accounts and the apps". DaiBX's part: each session stores the Accounts `sid`; a back-channel logout ends the sessions with that `sid`, or all of the person's sessions when it has none: `tests/features/auth/backchannel.rs` |
| 7.2.1 | 1 | Session tokens are verified by the backend | Met | `CurrentSession` looks up every access token in Postgres: `src/features/sessions/entities/current_session.rs` |
| 7.2.2 | 1 | Session tokens are dynamic, not static secrets | Met | new opaque tokens per session and per renewal |
| 7.2.3 | 1 | Reference tokens are unique, CSPRNG-made, at least 128 bits | Met | 256 bits: `src/core/security/opaque_token.rs` |
| 7.2.4 | 1 | Authentication issues a new token and ends the old one | Met | every sign-in through Accounts creates a new DaiBX session: `src/features/auth/actions/finish_accounts_sign_in.rs`; renewal rotates both tokens |
| 7.3.1 | 2 | An inactivity timeout forces re-authentication | Met | 7 days: `get_session_returns_401_for_a_session_idle_over_7_days` |
| 7.3.2 | 2 | An absolute lifetime forces re-authentication | Met | 30 days: `get_session_returns_401_for_a_session_older_than_30_days` |
| 7.4.1 | 1 | Ended sessions can't be used again | Met | `revoked_at` is checked on every request and refresh: `sign_out_revokes_this_session_only` |
| 7.4.2 | 1 | Deleting an account ends all its sessions | Met | Accounts' erase message deletes the person, and sessions cascade with the user row: `an_erase_removes_the_person_and_keeps_the_security_log` in `tests/features/auth/backchannel.rs`. There is no disabled-account state |
| 7.4.3 | 2 | Other sessions can be ended after an authentication factor changes | Met | a password change, reset or authenticator replacement in Accounts ends all of the person's DaiBX sessions, in this browser too, through one back-channel logout without a session id (Accounts v1.0.2 on), and removes their notification devices, also one whose session has run out: `a_sign_out_without_a_session_id_ends_every_session` in `tests/features/auth/backchannel.rs`, `signing_out_everywhere_also_removes_a_device_whose_session_is_gone` in `tests/features/notifications/session_end.rs` |
| 7.4.4 | 2 | Sign-out is easy to reach on every authenticated page | Met | the sidebar's account card on every app page, and Settings: `web:src/features/auth/components/sidebar-account.tsx`. Signing out also ends the Accounts session in that browser |
| 7.4.5 | 2 | Administrators can end a user's sessions or everyone's | Met | DaiBX has no admin accounts; the operator runs `ops/end-account-sessions.sql` or `ops/end-all-sessions.sql` (README) |
| 7.5.1 | 2 | Changing security-relevant attributes needs full re-authentication | Moved to Accounts | email, password, recovery codes, authenticator and deletion are changed in Accounts, which asks for the password and a code |
| 7.5.2 | 2 | Users can see their sessions and end any after re-authenticating | Met | Accounts' devices list shows each Accounts session; ending one there, after the password, ends the DaiBX sessions started from it. A DaiBX session whose Accounts session has run out isn't in that list; "Sign out everywhere" in Accounts ends it, and so does a password change. The account page can also sign the person out of DaiBX alone |
| 7.6.1 | 2 | Relying-party and identity-provider sessions behave as documented | Met | Accounts' record, "Single sign-on between Accounts and the apps"; DaiBX's side in `tests/features/auth/accounts_sign_in.rs` and `backchannel.rs` |
| 7.6.2 | 2 | Sessions are created only by an explicit user action | Met, documented deviation | a DaiBX session is created only by a completed Accounts sign-in this browser started. Another website can open `/auth/sign-in/start`; with a live Accounts session that signs the person in to their own DaiBX account without a click. Nothing is shown to that website and no data changes, so it is accepted |

## V8 Authorization

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 8.1.1 | 1 | Documentation defines function and data access rules | Met | "Access rules" above |
| 8.1.2 | 2 | Documentation defines field-level access rules | Met | "Access rules" above |
| 8.2.1 | 1 | Functions are limited to permitted consumers | Met | every signed-in route refuses a second account and a signed-out caller (F5); `tests/features/core/cross_account_access.rs` |
| 8.2.2 | 1 | Data items are limited to permitted consumers | Met | another account's ids, in the path or the body, are answered as not found (F5); `tests/features/core/cross_account_access.rs` |
| 8.2.3 | 2 | Fields are limited to permitted consumers | Met | each person reaches only their own records, and responses are explicit types, for example `src/features/cards/responses/card_detail_response.rs` |
| 8.3.1 | 1 | Authorization is enforced at a trusted service layer | Met | the API decides from the server-side session: `src/features/sessions/entities/current_session.rs` |
| 8.4.1 | 2 | One tenant's actions can't affect another | Met | each account is its own tenant, and every query is scoped by its user id (F5); `tests/features/core/cross_account_access.rs` |

## V9 Self-contained Tokens

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 9.1.1 | 1 | Token signatures are validated before use | Met | ID tokens and back-channel logout tokens are verified before any claim is read: `src/core/security/es256_jwt.rs`, `src/features/accounts_client/actions/verify_accounts_token.rs` |
| 9.1.2 | 1 | Only allowlisted token algorithms are accepted | Met | only `ES256`; the header's `alg` must say so, and `none` is refused: `es256_jwt.rs` tests |
| 9.1.3 | 1 | Token keys come from trusted sources | Met | keys come only from Accounts' JWKS at the configured `ACCOUNTS_ISSUER`, cached for 24 hours; a token's `kid` must name one, and an unknown `kid` refetches at most once a minute: `src/features/accounts_client/entities/accounts_key_cache.rs` |
| 9.2.1 | 1 | Token validity times are enforced | Met | `exp` and `iat` are checked with 60 seconds of clock skew: `check_common_claims` in `src/features/accounts_client/entities/id_token.rs` |
| 9.2.2 | 2 | Token type and purpose are checked | Met | an ID token must carry the `nonce` of this sign-in; a logout token must carry `events` and no `nonce`, so neither passes for the other: `src/features/backchannel/entities/backchannel_message.rs` |
| 9.2.3 | 2 | Token audience is checked | Met | `aud` must contain `ACCOUNTS_CLIENT_ID` and `azp`, when present, must equal it: `check_common_claims` |
| 9.2.4 | 2 | Tokens for different audiences are distinguishable | Met | Accounts sets one client id as each token's `aud` and `azp` |

## V10 OAuth and OIDC

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 10.1.1 | 2 | Tokens go only to components that need them | Met, documented deviation | the ID token goes from Accounts to the API only; the browser carries only the one-time code. The API keeps the ID token server-side for `id_token_hint`, which travels once in the sign-out address to Accounts, as OIDC RP-Initiated Logout defines. It holds the account id, the session id, and the person's name and email. By then it has expired (5 minutes), so it can't sign anyone in, but it can stay in that browser's history (accepted, R-22) |
| 10.1.2 | 2 | Authorization responses match the started flow | Met | `state` is bound to the `__Host-daibx_sign_in` cookie and a stored, single-use, 10-minute sign-in request, compared in constant time: `src/features/auth/actions/finish_accounts_sign_in.rs` |
| 10.2.1 | 2 | The code flow resists request forgery | Met | PKCE `S256` with a 256-bit verifier sealed in the stored request, plus `state` and `nonce`: `src/features/sign_in_requests/` |
| 10.2.2 | 2 | Clients resist mix-up attacks | Met | the callback's `iss` must equal `ACCOUNTS_ISSUER`, and so must the ID token's: `tests/features/auth/accounts_sign_in.rs` |
| 10.3.1 | 2 | Access tokens are checked for audience | Not applicable | DaiBX accepts no OAuth access tokens; its API uses its own opaque session tokens |
| 10.3.2 | 2 | Delegated claims are enforced | Not applicable | no access tokens or delegated scopes |
| 10.3.3 | 2 | Users are identified by claims that can't be reassigned | Met | a person is the ID token's `sub`, Accounts' account UUID, never the email |
| 10.3.4 | 2 | Authentication strength in tokens is verified | Not applicable | Accounts always requires two factors; there is no weaker level to check |
| 10.4.1 | 1 | Redirect URIs match an exact allowlist | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.4.2 | 1 | Authorization codes work once | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.4.3 | 1 | Authorization codes are short-lived | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.4.4 | 1 | Clients get only the grants they need | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.4.5 | 1 | Refresh token replay is mitigated | Not applicable | DaiBX receives no refresh token from Accounts |
| 10.4.6 | 2 | PKCE is required | Met | DaiBX always sends an `S256` challenge and its verifier; Accounts requires them |
| 10.4.7 | 2 | Dynamic client registration is controlled | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.4.8 | 2 | Refresh tokens have an absolute expiry | Not applicable | DaiBX receives no refresh token from Accounts |
| 10.4.9 | 2 | Users can revoke tokens | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.4.10 | 2 | Confidential clients authenticate | Met | DaiBX authenticates to the token endpoint with HTTP Basic and `ACCOUNTS_CLIENT_SECRET`: `src/features/accounts_client/data_sources/http/accounts_source.rs` |
| 10.4.11 | 2 | Clients get only the scopes they need | Met | DaiBX asks for `openid` only |
| 10.5.1 | 2 | ID token replay is prevented | Met | each sign-in's random `nonce` is stored with the request and must match the ID token's, in constant time; the request is deleted when used: `check_id_token_claims` in `id_token.rs` |
| 10.5.2 | 2 | Users are identified by stable ID token claims | Met | `sub`, Accounts' account UUID, is DaiBX's `users.id`; name and email are refreshed copies |
| 10.5.3 | 2 | Authorization server metadata is verified | Met | DaiBX reads no discovery document: the issuer is configured (`ACCOUNTS_ISSUER`, `https` in production) and every endpoint is derived from it: `src/core/config/accounts_settings.rs` |
| 10.5.4 | 2 | ID token audience is checked | Met | `aud` and `azp` are checked: `check_common_claims` in `id_token.rs` |
| 10.5.5 | 2 | Back-channel logout is protected | Met | `POST /auth/backchannel` verifies the logout token's signature, `iss`, `aud`, `iat` and `exp`, requires `events` and no `nonce`, and acts on each `jti` once; it sits behind the web proxy's origin secret like every API route: `tests/features/auth/backchannel.rs` |
| 10.6.1 | 2 | Only safe response types are allowed | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.6.2 | 2 | Forced logout is prevented | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.7.1 | 2 | Users consent to each authorization | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.7.2 | 2 | Consent screens are clear | Not applicable | a requirement on the authorization server: met by Accounts, see its record |
| 10.7.3 | 2 | Users can review and revoke consent | Not applicable | a requirement on the authorization server: met by Accounts, see its record |

## V11 Cryptography

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 11.1.1 | 2 | A key management policy is documented | Met | "Key management and cryptography inventory" above |
| 11.1.2 | 2 | A cryptographic inventory is kept | Met | "Key management and cryptography inventory" above |
| 11.2.1 | 2 | Industry-validated crypto implementations are used | Met | maintained RustCrypto and `getrandom` crates: `src/core/security` |
| 11.2.2 | 2 | Algorithms and parameters can be changed | Met | the sealing key is versioned (`src/core/security/totp_secret_cipher.rs`), and Accounts' signing keys are chosen by `kid` from its JWKS |
| 11.2.3 | 2 | Primitives give at least 128 bits of security | Met | AES-256-GCM, SHA-256 and ES256 on P-256 |
| 11.3.1 | 1 | Insecure block modes and padding are unused | Met | AES-GCM only: `src/core/security/totp_secret_cipher.rs` |
| 11.3.2 | 1 | Only approved ciphers and modes are used | Met | AES-256-GCM: `src/core/security/totp_secret_cipher.rs` |
| 11.3.3 | 2 | Encrypted data is protected from modification | Met | authenticated encryption, bound to the id of the sign-in request it belongs to: `src/core/security/totp_secret_cipher.rs` |
| 11.4.1 | 1 | Only approved hash functions are used | Met | SHA-256 for stored tokens; the SHA-1 uses (authenticator codes, the breached-password check) moved to Accounts with api v1.11.0, see its D2 |
| 11.4.2 | 2 | Passwords use an approved slow hash | Moved to Accounts | DaiBX stores no passwords since api v1.11.0 |
| 11.4.3 | 2 | Hashes used for integrity are collision resistant | Met | SHA-256, and the ES256 signatures on Accounts' tokens and VAPID |
| 11.4.4 | 2 | Keys derived from passwords use stretching | Not applicable | no key is derived from a password |
| 11.5.1 | 2 | Unguessable values come from a CSPRNG with 128 bits or more | Met | tokens, state, nonce and PKCE verifiers are 32 bytes from the operating system: `src/core/security/random_bytes.rs`, `src/core/security/opaque_token.rs` |
| 11.6.1 | 2 | Key generation and signatures use approved algorithms | Met | keys are random bytes from the operating system (`src/core/security/random_bytes.rs`); the only signature DaiBX makes is the ES256 VAPID header on push calls (`web-push-native`) |

## V12 Secure Communication

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 12.1.1 | 1 | Only current TLS versions are enabled | Met | the site and the API address refuse TLS 1.0 and 1.1 and accept 1.2 and later (checked live on 2026-11-18) |
| 12.1.2 | 2 | Only recommended cipher suites are enabled | Met | Vercel manages them; it refused the older non-forward-secret and SHA-1 suites tried on 2026-11-18 |
| 12.1.3 | 2 | mTLS client certificates are validated | Not applicable | no mTLS |
| 12.2.1 | 1 | External HTTP services use TLS without fallback | Met | the API address doesn't answer plain HTTP, and the site redirects it to HTTPS (see 4.1.2) |
| 12.2.2 | 1 | External services use publicly trusted certificates | Met | Vercel's and AWS's certificates validated against the public trust store on 2026-11-18 |
| 12.3.1 | 2 | All inbound and outbound connections are encrypted | Met | database TLS `verify-full` (F6), and HTTPS through rustls to Accounts and the push services; `src/core/database.rs` tests |
| 12.3.2 | 2 | TLS clients validate server certificates | Met | the database is checked against the Supabase root CA built into every binary (F6); HTTPS uses the platform verifier; `src/core/database.rs` tests |
| 12.3.3 | 2 | Internal HTTP connections use TLS without fallback | Met | the web app reaches the API over HTTPS only |
| 12.3.4 | 2 | Internal TLS uses trusted certificates | Met | the API address has a public AWS certificate |

## V13 Configuration

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 13.1.1 | 2 | All communication needs are documented | Met | "Services DaiBX talks to" above |
| 13.2.1 | 2 | Backend connections use individual service accounts | Met, documented deviation | separate database roles: `daibx_app` for the app (F7), `daibx_backup` for the nightly backup, the owner role only for migrations and the `ops/` scripts (`invite_operator` was dropped with api v1.11.0); DaiBX's own client id and secret at Accounts; secrets stay in encrypted environment settings (D2) |
| 13.2.2 | 2 | Backend connections use least privilege | Met | the app connects as `daibx_app`, with table reads and writes only (F7); the nightly backup connects as `daibx_backup`, which can read every row of DaiBX and Accounts, because a backup needs that, and can change none (`ops/create-backup-role.sql`, `ops/tests/test-backup.sh`); `tests/schema/app_database_role.rs`, `tests/features/core/app_database_role.rs` |
| 13.2.3 | 2 | Service credentials aren't defaults | Met | Supabase, Accounts and the VAPID key issue no default secrets |
| 13.2.4 | 2 | Outbound destinations are allowlisted | Met | "Services DaiBX talks to" above |
| 13.2.5 | 2 | The server can reach only allowlisted resources | Met | "Services DaiBX talks to" above |
| 13.3.1 | 2 | Backend secrets live in a secrets manager | Met, documented deviation (D2) | secrets are kept in encrypted Lambda settings and GitHub secrets, outside the code and build output, rather than in a separate vault. Accepted by the owner on 2026-11-18, to be revisited when anyone else gets AWS access |
| 13.3.2 | 2 | Access to secrets follows least privilege | Met | each function holds only its own settings (`docs/scheduler-setup.md`), and its AWS role can only write logs |
| 13.4.1 | 1 | Source control metadata isn't deployed or reachable | Met | a compiled binary and the Next.js build are deployed; `/.git/config` returned 404 on 2026-11-18 |
| 13.4.2 | 2 | Debug modes are off in production | Met | release builds: the `build` job in `.github/workflows/ci.yml` |
| 13.4.3 | 2 | Directory listings aren't exposed | Met | neither host serves directories |
| 13.4.4 | 2 | HTTP TRACE isn't supported | Met | returned 405 on 2026-11-18 |
| 13.4.5 | 2 | Documentation and monitoring endpoints aren't exposed | Met | API docs and metrics paths returned 404 on 2026-11-18; `/health` says only `ok` |

## V14 Data Protection

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 14.1.1 | 2 | Sensitive data is identified and classified | Met | "Data classification" above |
| 14.1.2 | 2 | Each protection level has documented requirements | Met | "Data classification" above |
| 14.2.1 | 1 | Sensitive data stays out of URLs | Met, documented deviation | DaiBX sends no emailed links. The sign-in return carries only Accounts' single-use code and the state in its query, as OAuth requires, and the expired ID token, which holds the person's name and email, travels once in the sign-out address (10.1.1, R-22) |
| 14.2.2 | 2 | Sensitive data isn't cached by server components | Met | `Cache-Control: no-store` on every API response (F1); `tests/features/core/response_headers.rs` |
| 14.2.3 | 2 | Sensitive data doesn't reach untrusted parties | Met | the web app has no analytics or trackers: `web:package.json` |
| 14.2.4 | 2 | Protection rules for sensitive data are applied | Met | "Data classification" above |
| 14.3.1 | 1 | Authenticated data is cleared from the client at session end | Met | sign-out and a session ending clear every `daibx:` storage key but the appearance choice (F14); `web:src/features/auth/components/sidebar-account.test.tsx`, `web:src/features/auth/components/session-gate.test.tsx` |
| 14.3.2 | 2 | Anti-caching headers stop browser caching | Met | `Cache-Control: no-store` on every API response (F1); `tests/features/core/response_headers.rs` |
| 14.3.3 | 2 | Browser storage holds no sensitive data | Met | browser storage holds only view choices and the appearance choice (F14); `web:src/core/browser-data.test.ts` |

## V15 Secure Coding and Architecture

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 15.1.1 | 1 | Update and fix time frames are documented | Met | "Dependencies" above |
| 15.1.2 | 2 | A dependency inventory is kept | Met | "Dependencies" above |
| 15.1.3 | 2 | Resource-heavy functions are documented | Met | "Resource-heavy functions" above |
| 15.2.1 | 1 | Components are within their update time frames | Met | CI fails on known issues: `.github/workflows/ci.yml`, `.cargo/audit.toml`, `web:audit-ignore.json` |
| 15.2.2 | 2 | Resource-heavy functions are protected | Met | request timeout and body limit (`src/lib.rs`), the write and test-notification limits (`src/features/throttling/entities/throttle_limit.rs`, `src/features/throttling/entities/write_session.rs`), and 5-second timeouts on outbound calls |
| 15.2.3 | 2 | Production has no test or development functions | Met | only the API and scheduler binaries are built and deployed: `.github/workflows/ci.yml` and `.github/workflows/deploy.yml` |
| 15.3.1 | 1 | Only the required fields are returned | Met | responses are explicit types, for example `src/features/cards/responses/card_detail_response.rs` |
| 15.3.2 | 2 | Backend calls don't follow redirects unintentionally | Met | the shared HTTP client is built with `redirect::Policy::none()` (F8): `src/core/http_client.rs` |
| 15.3.3 | 2 | Mass assignment is prevented | Met | each endpoint reads a fixed request type and updates named columns |
| 15.3.4 | 2 | The client IP comes from trusted fields | Met | the client IP comes from `x-vercel-forwarded-for`, and only Vercel can reach the API (F17); `tests/features/core/origin_secret.rs` |
| 15.3.5 | 2 | Types and comparisons are strict | Met | Rust's type system, and strict TypeScript on the web |
| 15.3.6 | 2 | JavaScript avoids prototype pollution | Met | the web app doesn't copy user-chosen keys onto plain objects |
| 15.3.7 | 2 | HTTP parameter pollution is prevented | Met | path, query and body values are read separately into fixed types |

## V16 Security Logging and Error Handling

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 16.1.1 | 2 | A log inventory exists | Met | "Log inventory" above |
| 16.2.1 | 2 | Log entries carry when, where, who and what | Met | JSON log lines with time, route, status and request id, and `security_ref` on a refusal (F2, F3); `src/core/logging.rs` tests, `tests/features/core/request_logging.rs` |
| 16.2.2 | 2 | Log times are synchronized and in UTC | Met | UTC timestamps from the Lambda clock (F3); `src/core/logging.rs` tests |
| 16.2.3 | 2 | Logs go only to documented destinations | Met | "Log inventory" above |
| 16.2.4 | 2 | Logs use a format the processor can read | Met | one JSON object per line, read by CloudWatch (F3); `src/core/logging.rs` tests |
| 16.2.5 | 2 | Sensitive data is logged only as its level allows | Met | log lines carry route templates, statuses and `security_ref`, never bodies, tokens, push addresses or content (F4); `src/core/logging.rs` tests, `tests/features/core/request_logging.rs` |
| 16.3.1 | 2 | Authentication attempts are logged | Met | completed sign-ins are security events (`src/features/security_log/entities/security_event.rs`). A refused return from Accounts has no known person yet, so it is a log line with its reason, not a security event (`src/features/auth/handlers/get_callback.rs`). Wrong passwords and codes happen in Accounts and are in its security log |
| 16.3.2 | 2 | Failed authorization is logged | Met | every 4xx is logged with its route template and status, never ids (F2); `tests/features/core/request_logging.rs` |
| 16.3.3 | 2 | Security events and bypass attempts are logged | Met | refusals and security events are logged (F2) as well as recorded in `security_events`; `tests/features/core/request_logging.rs` |
| 16.3.4 | 2 | Unexpected errors and control failures are logged | Met | `src/core/error.rs` |
| 16.4.1 | 2 | Log data is encoded against injection | Met | a line break in a value stays inside one JSON entry (F3); `keeps_a_value_with_a_line_break_inside_one_entry` in `src/core/logging.rs` |
| 16.4.2 | 2 | Logs are protected from access and change | Met | the app role can only add and read security log rows (F7); CloudWatch is readable only by the owner's AWS account; `tests/schema/app_database_role.rs` |
| 16.4.3 | 2 | Logs go to a logically separate system | Met | CloudWatch is separate from the functions, whose AWS role can only write to it |
| 16.5.1 | 2 | Errors return a generic message | Met | `src/core/error.rs` |
| 16.5.2 | 2 | The app stays secure when external services fail | Met | a failed Accounts call sends the browser back to `/sign-in?error=sign_in_failed` without a session; a push service that reports a device gone gets it removed (`src/features/notifications/actions/remove_gone_push_device.rs`); database failures refuse the request |
| 16.5.3 | 2 | Failures don't open access | Met | errors end the request and roll back its transaction: `src/core/error.rs` |

## V17 WebRTC

| # | Level | Requirement (paraphrased) | Status | Where, or why |
| --- | --- | --- | --- | --- |
| 17.1.1 | 2 | TURN can't reach reserved addresses | Not applicable | DaiBX has no WebRTC, TURN or media features |
| 17.2.1 | 2 | DTLS keys are managed by policy | Not applicable | DaiBX has no WebRTC, TURN or media features |
| 17.2.2 | 2 | Media servers use approved DTLS suites | Not applicable | DaiBX has no WebRTC, TURN or media features |
| 17.2.3 | 2 | SRTP authentication is checked | Not applicable | DaiBX has no WebRTC, TURN or media features |
| 17.2.4 | 2 | Malformed SRTP doesn't stop media | Not applicable | DaiBX has no WebRTC, TURN or media features |
| 17.3.1 | 2 | Signaling survives floods | Not applicable | DaiBX has no WebRTC, TURN or media features |
| 17.3.2 | 2 | Signaling survives malformed messages | Not applicable | DaiBX has no WebRTC, TURN or media features |

## Endpoint test coverage

Every endpoint has feature tests, in the folder of its feature under `tests/features/`. `tests/features/core/cross_account_access.rs` tries every route with another person's account. The table lists the sign-in and account endpoints, with every status each returns. `403` (cross-site request) and `415` (not JSON) come from shared middleware and are tested once in `tests/features/core/csrf_protection.rs`; the `403` for a call without the website's origin secret is tested once in `tests/features/core/origin_secret.rs`. A request that times out answers `408`, from the shared timeout layer.

| Endpoint | Statuses | Tests |
| --- | --- | --- |
| `POST /auth/refresh` | 200, 401 | `tests/features/auth/refresh.rs` |
| `POST /auth/sign-out` | 200, 401 | `sign_out.rs` |
| `GET /auth/session` | 200, 401 | `session.rs` |
| `GET /account` | 200, 401 | `tests/features/account/profile.rs`, `signed_out.rs` |
| `PATCH /account` | 200, 401, 422, 429 | `profile.rs`, `signed_out.rs`, `write_limit.rs` |
| `GET /auth/sign-in/start` | 302 | `tests/features/auth/accounts_sign_in.rs` |
| `GET /auth/callback` | 302 (signed in, or back to `/sign-in?error=sign_in_failed`) | `accounts_sign_in.rs` |
| `POST /auth/backchannel` | 200, 400 | `backchannel.rs` |
| `GET /health` | 200, 500 | `tests/features/health/` |
