# SOC 2 crosswalk

- **Owner:** Shan Padayhag
- **Version:** 2026-12-30
- **Next review:** 2027-06-30

SOC 2's 33 common criteria, and the Annex A controls in the [Statement of Applicability](statement-of-applicability.md) that cover each. It covers security only, not availability, confidentiality, processing integrity or privacy.

DaiBX does not have a SOC 2 report. One is written by an independent auditor. The labels are ours: read the AICPA's Trust Services Criteria for the exact wording.

- **Covered:** the controls named are in place.
- **Partly covered:** some of them aren't, for the reason in the note.
- **Not met:** the criterion expects something DaiBX doesn't have.

| Criterion | Our label | Status | Controls | Note |
| --- | --- | --- | --- | --- |
| CC1.1 | Integrity and ethics | Covered | 5.1, 5.4 | |
| CC1.2 | A board that oversees independently | Not met | | one person owns and runs DaiBX, and nobody oversees them |
| CC1.3 | Structure and authority | Partly covered | 5.2, 5.3 | roles are written down, but all belong to one person |
| CC1.4 | Skilled people | Partly covered | 6.3 | no formal training |
| CC1.5 | Holding people to account | Partly covered | 5.4, 5.36 | only checks a machine enforces |
| CC2.1 | Good information to run on | Covered | 5.9, 5.12, 8.15 | |
| CC2.2 | Telling the people inside | Covered | 5.1, 5.2, 5.37 | |
| CC2.3 | Telling the people outside | Partly covered | 5.5, 5.34, 6.8 | the privacy policy and terms come with the launch |
| CC3.1 | Clear goals | Covered | 5.1, 5.31 | |
| CC3.2 | Finding and judging risks | Covered | 5.7, 5.9, 8.8 | the risk register is private |
| CC3.3 | Considering fraud | Partly covered | 5.3, 5.25 | misuse by the operator is in the register, but nobody else could notice it |
| CC3.4 | Noticing what changes | Covered | 5.8, 5.36, 8.9 | |
| CC4.1 | Checking that controls work | Partly covered | 5.35, 5.36, 8.34 | self-assessed, never independently |
| CC4.2 | Reporting what is missing | Covered | 5.27, 5.36 | gaps go to the risk register, with a decision and a date |
| CC5.1 | Controls chosen for the risks | Partly covered | 5.3, 5.8 | duties can't be split |
| CC5.2 | Controls over technology | Covered | 8.9, 8.25, 8.32 | |
| CC5.3 | Policies put into practice | Covered | 5.1, 5.36, 5.37 | |
| CC6.1 | Protecting access to systems | Partly covered | 5.15, 5.17, 8.3, 8.5, 8.24 | the owner's own accounts are being finished |
| CC6.2 | Registering and removing people | Covered | 5.16, 5.18 | |
| CC6.3 | Only the access needed | Partly covered | 5.15, 5.18, 8.2 | the owner's own accounts are being finished |
| CC6.4 | Physical access | Partly covered | 7.7, 7.9 | suppliers protect the servers; the owner's computer is being finished |
| CC6.5 | Disposing of equipment safely | Partly covered | 7.10, 7.14, 8.10 | the owner's computer is being finished |
| CC6.6 | Threats from outside | Covered | 8.20, 8.21, 8.22 | |
| CC6.7 | Data on the move | Partly covered | 5.14, 7.9, 8.24 | the owner's computer is being finished |
| CC6.8 | Unwanted software | Partly covered | 8.7, 8.19 | the computer relies on what macOS includes |
| CC7.1 | Finding weaknesses | Covered | 8.8, 8.9, 8.28 | |
| CC7.2 | Watching for trouble | Partly covered | 8.15, 8.16 | no alarm watches the logs yet |
| CC7.3 | Judging events | Covered | 5.25 | |
| CC7.4 | Responding to incidents | Covered | 5.24, 5.26 | |
| CC7.5 | Recovering | Partly covered | 5.27, 5.30, 8.13 | code can be redeployed; lost data can't be restored |
| CC8.1 | Managing change | Covered | 8.4, 8.31, 8.32 | |
| CC9.1 | Preparing for disruption | Partly covered | 5.29, 5.30, 8.13, 8.14 | nightly backups and practised restores; one region, one database |
| CC9.2 | Managing suppliers | Partly covered | 5.19, 5.20, 5.21, 5.22 | suppliers' own reports haven't been collected |
