# Statement of Applicability

- **Owner:** Shan Padayhag
- **Version:** 2026-12-31, for api v1.14.1 and web v3.14.1
- **Next review:** 2027-06-30

Every control in Annex A of ISO/IEC 27001:2022, and where DaiBX stands on it. The numbers are the standard's. The labels are ours, because the standard's text is copyrighted: read it for the exact wording. This is a self-assessment, not a certificate: see [How DaiBX manages security](isms.md).

**Status key**
- **In place:** done, with a link to the proof.
- **Partly in place:** some of it is done. The risk ID names what is left.
- **Accepted risk:** not done, and the owner has decided to live with it for now.
- **Not applicable:** there is nothing here for the control to act on, for the reason given.

`R-` numbers point to the risk register, which is private because it lists weak spots. Paths are in this repository unless they start with `web:`.

## 5. Organisation

| Control | Our label | Status | Where, or why |
| --- | --- | --- | --- |
| 5.1 | Security policies | In place | [eight policies](policies/), reviewed every six months |
| 5.2 | Who is responsible | In place | [ISMS page](isms.md#who-is-responsible) |
| 5.3 | Splitting conflicting duties | Accepted risk | R-15: one person does everything. Required checks stand in for the second person, see [change management](policies/change-management.md) |
| 5.4 | Management holds people to the policies | In place | the owner is the management, and reviews them on the [dates set](isms.md#what-is-reviewed-and-when) |
| 5.5 | Contact with authorities | In place | the National Privacy Commission, in the [breach procedure](../security/breach-procedure.md) |
| 5.6 | Contact with security communities | In place | RustSec and GitHub's advisories reach every push and every week: `.github/workflows/ci.yml`, `.github/dependabot.yml` |
| 5.7 | Knowing about new threats | Partly in place | R-02: advisories for what DaiBX uses arrive by themselves; nothing wider is followed |
| 5.8 | Security in every project | In place | each feature's spec names its ASVS chapters and data: [secure development](policies/secure-development.md) |
| 5.9 | List of assets | In place | [ISMS page](isms.md#what-is-in-scope); keys and services in the [ASVS record](../security/asvs-l2.md) |
| 5.10 | Acceptable use | In place | "The owner's access" in [access control](policies/access-control.md) |
| 5.11 | Getting assets back | Not applicable | nobody else has been given any equipment, data or access |
| 5.12 | Classifying information | In place | "Data classification" in the [ASVS record](../security/asvs-l2.md) |
| 5.13 | Labelling information | Not applicable | data is classified by the table that holds it, and no documents with people's data are passed around |
| 5.14 | Moving information | In place | "Services DaiBX talks to" in the [ASVS record](../security/asvs-l2.md): every connection is encrypted and listed |
| 5.15 | Rules for access | In place | [access control](policies/access-control.md) |
| 5.16 | Identities | In place | each person is one Accounts identity: `tests/features/auth/accounts_sign_in.rs`; each platform has one owner |
| 5.17 | Passwords and other proof of identity | Partly in place | R-01: a password manager holds them; the owner's own accounts are being finished |
| 5.18 | Giving and removing access | In place | reviewed every six months: [access control](policies/access-control.md#reviews) |
| 5.19 | Security of suppliers | Partly in place | R-07: suppliers are few, large and listed in the [GDPR notes](../security/gdpr-notes.md); their own reports haven't been collected |
| 5.20 | Supplier agreements | In place | their standard data processing terms: [GDPR notes](../security/gdpr-notes.md) |
| 5.21 | Software supply chain | In place | lockfiles, audits and pinned actions: `ops/check-action-pins.sh`, `.cargo/audit.toml` |
| 5.22 | Watching suppliers change | Partly in place | R-07: settings are checked monthly by `ops/check-controls.sh`; changes in their services are noticed only when announced |
| 5.23 | Cloud services | In place | what each is for, and how it is reached: [ASVS record](../security/asvs-l2.md); settings checked by `ops/check-controls.sh` |
| 5.24 | Preparing for incidents | In place | [incident response](policies/incident-response.md) |
| 5.25 | Judging events | In place | section 3 of the [breach procedure](../security/breach-procedure.md) |
| 5.26 | Responding | In place | sections 1 to 4 of the [breach procedure](../security/breach-procedure.md) |
| 5.27 | Learning from incidents | In place | section 5 of the [breach procedure](../security/breach-procedure.md) |
| 5.28 | Collecting evidence | In place | a security log the app can't alter: `tests/schema/app_database_role.rs`; a private incident register |
| 5.29 | Security during a disruption | Partly in place | R-18: a hand deploy keeps the same build and secrets, and is caught up afterwards; nothing else is planned |
| 5.30 | Ready to keep running | Partly in place | [backup](policies/backup.md) and practised restore steps in [`ops/restore-backup.md`](../../ops/restore-backup.md); R-18: one region, one database |
| 5.31 | Laws and contracts | In place | RA 10173 and the GDPR: [ISMS page](isms.md#who-relies-on-daibx-and-what-they-need), [GDPR notes](../security/gdpr-notes.md) |
| 5.32 | Intellectual property | In place | [MIT licence](../../LICENSE); dependencies come under open-source licences, looked through on 2026-12-30 |
| 5.33 | Protecting records | In place | git history, a security log the app can only add to, and the periods in [data retention](policies/data-retention.md) |
| 5.34 | Privacy | In place | [GDPR notes](../security/gdpr-notes.md) |
| 5.35 | Independent review | Accepted risk | R-15: one person can't review their own work independently |
| 5.36 | Following our own rules | In place | `ops/check-controls.sh`, `tests/compliance/main.rs` and the self-review on every change |
| 5.37 | Written operating steps | In place | [README](../../README.md), [scheduler setup](../scheduler-setup.md), [breach procedure](../security/breach-procedure.md) |

## 6. People

| Control | Our label | Status | Where, or why |
| --- | --- | --- | --- |
| 6.1 | Checking people before hiring | Not applicable | DaiBX employs nobody |
| 6.2 | Terms of employment | Not applicable | DaiBX employs nobody |
| 6.3 | Awareness and training | Partly in place | R-15: the owner builds against ASVS and reviews these documents; there is no formal training |
| 6.4 | Disciplinary process | Not applicable | DaiBX employs nobody |
| 6.5 | Duties after leaving | Not applicable | nobody else has access that could end |
| 6.6 | Confidentiality agreements | Not applicable | nobody else can see people's data; contributors see only public code |
| 6.7 | Working from anywhere | Partly in place | R-10: all work happens on one computer outside an office |
| 6.8 | Reporting events | In place | [SECURITY.md](../../SECURITY.md), for anyone |

## 7. Places and equipment

DaiBX has no office or server room. Its servers belong to AWS, Supabase and Vercel, whose own certificates cover their buildings. What is left is the owner's computer.

| Control | Our label | Status | Where, or why |
| --- | --- | --- | --- |
| 7.1 | Secure perimeters | Not applicable | no premises of its own; the suppliers protect their data centres |
| 7.2 | Entry to buildings | Not applicable | no premises of its own; the suppliers protect their data centres |
| 7.3 | Offices and rooms | Not applicable | no office: the owner works from home |
| 7.4 | Watching the premises | Not applicable | no premises of its own; the suppliers protect their data centres |
| 7.5 | Fire, flood and the like | Not applicable | no servers of its own; losing the computer is covered by 7.9 |
| 7.6 | Working in secure areas | Not applicable | there are no secure areas |
| 7.7 | Clear desk and screen | Partly in place | R-10: the computer's protection is being finished |
| 7.8 | Placing equipment | Not applicable | no servers or network equipment of its own |
| 7.9 | Equipment away from a site | Partly in place | R-10: the computer's protection is being finished |
| 7.10 | Storage media | Partly in place | R-10: the computer's own disk is the only media in use, and its protection is being finished |
| 7.11 | Power and other utilities | Not applicable | the suppliers run the servers; the computer can be off without affecting DaiBX |
| 7.12 | Cabling | Not applicable | no cabling of its own beyond a home connection, and all traffic is encrypted |
| 7.13 | Maintaining equipment | Partly in place | R-10, R-17: one computer, kept up to date as far as its age allows |
| 7.14 | Disposing of equipment | Partly in place | R-10: erased before it is passed on |

## 8. Technology

| Control | Our label | Status | Where, or why |
| --- | --- | --- | --- |
| 8.1 | The computers people work on | Partly in place | R-10, R-17: checked by `ops/check-controls.sh`, and being finished |
| 8.2 | Powerful access | Partly in place | R-01: owner accounts are few and separate from the app's; the last ones are being finished |
| 8.3 | Limiting access to information | In place | `tests/features/core/cross_account_access.rs` holds every route to it |
| 8.4 | Access to source code | In place | public to read; only the owner can write, and only through a pull request: [change management](policies/change-management.md) |
| 8.5 | Signing in securely | In place | a password and a second factor through Accounts: V6, V7 and V10 in the [ASVS record](../security/asvs-l2.md) |
| 8.6 | Capacity | In place | "Business limits" and "Resource-heavy functions" in the [ASVS record](../security/asvs-l2.md); a spending alert, checked by `ops/check-controls.sh` |
| 8.7 | Malware | Partly in place | R-10: the servers run only our own builds and store no uploads; the computer relies on what macOS includes |
| 8.8 | Known vulnerabilities | In place | audits on every push, weekly updates, fix times: "Dependencies" in the [ASVS record](../security/asvs-l2.md) |
| 8.9 | Configuration | In place | settings live in code where they can; the rest is checked by `ops/check-controls.sh` |
| 8.10 | Deleting information | In place | `tests/schema/account_deletion_cascade.rs`, `tests/features/auth/backchannel.rs`, [data retention](policies/data-retention.md) |
| 8.11 | Masking data | In place | logs carry a random reference, never a name, email or content: `src/core/logging.rs` |
| 8.12 | Stopping leaks | In place | secret scanning refuses a push; pages may call only their own site: `web:src/core/security/security-headers.ts` |
| 8.13 | Backups | In place | [backup](policies/backup.md): encrypted, made every night, restored and counted before it is stored |
| 8.14 | Spare capacity | Accepted risk | R-18: one region and one database |
| 8.15 | Logging | In place | "Log inventory" in the [ASVS record](../security/asvs-l2.md) |
| 8.16 | Watching for trouble | In place | nine alarms email the owner: [`ops/set-up-alarms.sh`](../../ops/set-up-alarms.sh), the [runbook](../runbook.md), and the scheduler opening the public pages every 5 minutes |
| 8.17 | Clocks | In place | every service uses its cloud's clock and UTC: 16.2.2 in the [ASVS record](../security/asvs-l2.md) |
| 8.18 | Powerful tools | In place | the scripts in `ops/` need the database owner role, which the app doesn't have |
| 8.19 | Installing software in production | In place | only what CI built, or a recorded exception: [change management](policies/change-management.md) |
| 8.20 | Networks | In place | "Services DaiBX talks to" in the [ASVS record](../security/asvs-l2.md) |
| 8.21 | Network services | In place | TLS on every connection, with certificates checked: V12 in the [ASVS record](../security/asvs-l2.md) |
| 8.22 | Separating networks | In place | the API answers only the website: `tests/features/core/origin_secret.rs`; each environment has its own database and functions |
| 8.23 | Filtering websites | Not applicable | there is no staff network to filter, and the servers can reach only the listed services |
| 8.24 | Cryptography | In place | [cryptography](policies/cryptography.md) |
| 8.25 | Developing securely | In place | [secure development](policies/secure-development.md) |
| 8.26 | Security requirements | In place | OWASP ASVS 5.0 Level 2: [record](../security/asvs-l2.md) |
| 8.27 | Secure design | In place | the documentation sections of the [ASVS record](../security/asvs-l2.md), and the layers in the [README](../../README.md) |
| 8.28 | Secure coding | In place | Clippy and ESLint with warnings as errors, no `unsafe` (`Cargo.toml`), CodeQL |
| 8.29 | Security testing | In place | `tests/features/core/cross_account_access.rs`, `tests/features/core/csrf_protection.rs` and the rest of the suite, on every change |
| 8.30 | Development by others | Not applicable | nothing is outsourced; contributions are read and tested like any change |
| 8.31 | Separate environments | In place | separate databases, functions, roles and secrets: `.github/workflows/deploy.yml` |
| 8.32 | Managing change | In place | [change management](policies/change-management.md) |
| 8.33 | Test data | In place | every test makes its own: `tests/features/support.rs` |
| 8.34 | Safe audits | In place | `ops/check-controls.sh` only reads, and never asks for a secret |
