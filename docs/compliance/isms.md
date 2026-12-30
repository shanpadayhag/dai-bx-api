# How DaiBX manages security

This page says what is protected, for whom, who is responsible, how risks are judged and what is reviewed when. It follows the shape of ISO/IEC 27001:2022, clauses 4 to 10. The other documents hang off it:

- [Statement of Applicability](statement-of-applicability.md): the 93 Annex A controls, and where each stands
- [SOC 2 crosswalk](soc2-crosswalk.md): the same controls seen from SOC 2's common criteria
- [Policies](policies/): eight, one page each
- [ASVS 5.0 Level 2 record](../security/asvs-l2.md), [GDPR notes](../security/gdpr-notes.md) and [breach procedure](../security/breach-procedure.md)

**What this is not.** DaiBX is not ISO 27001 certified and has no SOC 2 report. This is a self-assessment by the person who built it. A certificate would need an independent auditor.

## What is in scope

The DaiBX web app, API and scheduler, the accounts they run on, and the one computer they are run from.

| Asset | What it holds | Where |
| --- | --- | --- |
| Production database | everything people write, their sessions, the security log | Supabase, Singapore |
| API and scheduler | the running code, their settings and secrets, their logs | AWS Lambda and CloudWatch, Singapore |
| Web app | pages, the forwarding of `/backend`, the origin secret | Vercel |
| Source code and pipeline | both repositories, CI, deploy secrets | GitHub |
| Secrets | keys and passwords for all of the above | the owner's password manager and computer |
| The owner's computer | the code, secrets for production, the means to deploy | the owner's home |
| Development environment | test data only | a separate Supabase project and separate Lambdas |

**Accounts**, the shared sign-in service, is an internal supplier: the same owner runs it, and its own record covers passwords, authenticators, invites and account emails. DaiBX's documents point there and don't repeat it.

**Out of scope:** the suppliers' own buildings, networks and staff, which their certificates cover, and the devices people use DaiBX from.

## Who relies on DaiBX, and what they need

| Who | What they need |
| --- | --- |
| People who use it | their tasks, notes and calendar stay private, correct and available; they can leave and take nothing behind |
| The National Privacy Commission | the Data Privacy Act of 2012 (RA 10173) is followed, and breaches are reported in 72 hours |
| European data protection authorities | the GDPR, which DaiBX holds itself to |
| Suppliers | their terms are kept |
| Readers of the code | an honest account of what is and isn't done |

No contract, sector rule or card scheme adds anything to these today.

## Who is responsible

Shan Padayhag owns DaiBX, and is its operator, developer, personal information controller and data protection officer. Nobody else has access to production. Where a control normally needs two people, a machine does the second person's part: required checks on every change, and a command that tests the settings outside the code.

## Security goals

1. Nobody reads or changes another person's data. Measured by the cross-account tests on every change.
2. No known vulnerability of high severity stays in production longer than 7 days. Measured by the dependency audits and code scanning.
3. No control outside the code is off for longer than a month without being noticed. Measured by the control check.
4. Every change reaches production through its checks, or its exception is written down. Measured by the change log.

## How risks are judged

Each risk gets a likelihood and an impact from 1 to 3. Multiplied, they give its level.

| Level | Score | What happens |
| --- | --- | --- |
| Low | 1–2 | accepted |
| Medium | 3–4 | treated, or accepted with a reason |
| High | 6–9 | treated until it is lower, or accepted by the owner by name |

Impact is judged by what happens to the people who use DaiBX first, and to the owner second. The risk register is private, because it lists weak spots. Public documents name a risk by its ID.

## What is reviewed, and when

| What | When |
| --- | --- |
| Control check, `ops/check-controls.sh` | at every release, and once a month |
| Dependency updates | weekly, from Dependabot |
| Access to every platform account | every six months |
| Risk register, policies, Statement of Applicability | every six months, and after any incident |
| Self-assessment and management review | every six months |
| ASVS record and GDPR notes | with every change that touches them |

The first self-assessment and the first management review are dated 2026-12-30. The next are due by 2027-06-30. One person can't audit their own work independently, and the self-assessment says so.

## When something is wrong

A failed check, a finding or an incident gets a fix, or an entry in the risk register with a decision and a date. A fixed bug ships with the test that would have caught it. An incident follows the [breach procedure](../security/breach-procedure.md).
