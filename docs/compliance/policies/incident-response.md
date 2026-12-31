# Incident response policy

- **Owner:** Shan Padayhag
- **Version:** 2027-01-05
- **Next review:** 2027-07-05

What counts as an incident, and what happens then. The steps themselves are in the [breach procedure](../../security/breach-procedure.md).

## What counts

- Someone may have seen, changed or taken data that isn't theirs.
- A secret, an account or the owner's computer may be in someone else's hands.
- DaiBX is down, or has lost or damaged data.
- A security control turns out to be off.

When unsure, it is an incident until shown otherwise.

## How we hear about it

- A private report, as [SECURITY.md](../../../SECURITY.md) describes, answered within 7 days.
- The control check, code scanning, the dependency audits, or an alert from a platform.
- An alarm. Nine of them watch the logs, the functions, the scheduler and the nightly backup, and email the owner. The [runbook](../../runbook.md) says what each one means and what to try first.
- One of those alarms comes from the scheduler opening the site, the API and the sign-in page every 5 minutes, the way a visitor would.

## What happens

1. **Contain** it first. The procedure lists the step for each thing that may be exposed.
2. **Record** it in the private incident register, with the time the owner first knew. False alarms too.
3. **Judge** the risk to the people affected.
4. **Tell** the National Privacy Commission and those people within 72 hours, when the procedure says so.
5. **Learn** from it: a fix, a test that would have caught it, and a look at the risk register.

## Who

The owner decides and acts. If the owner can't act, nobody can. That is a known risk, in the register.
