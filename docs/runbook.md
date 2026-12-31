# Runbook

What to do when an alarm writes. Each section says what the alarm means, what to look at and what to try first. `ops/set-up-alarms.sh` creates the alarms.

An alarm sends one email when it starts. If people's data may be at risk, stop here and follow the [breach procedure](security/breach-procedure.md) first.

## How to read the logs

Everything runs in `ap-southeast-1`. Sign in with `aws login`, then follow one function's log:

```sh
aws logs tail /aws/lambda/daibx-api-prod --region ap-southeast-1 --since 1h \
  --filter-pattern '{ $.level = "ERROR" }'
```

Each request writes one line with its `route`, `status`, `duration_ms` and `request_id`. A fault also writes its cause, with the same id in `span.request_id`. To see both together:

```sh
aws logs tail /aws/lambda/daibx-api-prod --region ap-southeast-1 --since 1h \
  --filter-pattern '"<request_id>"'
```

## Going back a version

If the trouble began with a release, go back first and look for the cause afterwards.

- **Web:** in Vercel, open the project's deployments and choose Instant Rollback on the one before.
- **API and scheduler:** run the deploy workflow again for the tag before. Do this only if the newer release has no migration the older code can't live with.

## daibx-faults

**What it means:** at least one `ERROR` line in five minutes, in DaiBX, Accounts or either scheduler. Someone probably saw "Something went wrong".

**Look at:** the `ERROR` lines of `daibx-api-prod`, `daibx-scheduler-prod`, `accounts-api-prod` and `accounts-scheduler-prod`, one after the other, with the first command above.

**Try first:** if the cause names the database, open Supabase's status page and project. If it began with a release, go back a version. One lone line that doesn't return needs a note, not a rescue.

If this rings falsely more than twice in a week, change it to 3 lines in 15 minutes.

## daibx-browser-errors

**What it means:** five or more crash reports in an hour. Pages break for people, though the API is fine.

**Look at:** the reports, which name the page, the version and the position in our scripts.

```sh
aws logs tail /aws/lambda/daibx-api-prod --region ap-southeast-1 --since 3h \
  --filter-pattern '{ $.message = "browser error" }'
```

**Try first:** open the named page yourself. Its script has a source map beside it, at the same address with `.map` added, which turns the position into a line of our code. If every report carries the newest version, go back a version.

## daibx-api-crashes

**What it means:** the API function stopped or ran out of time before it could answer.

**Look at:** lines AWS wrote itself.

```sh
aws logs tail /aws/lambda/daibx-api-prod --region ap-southeast-1 --since 1h \
  --filter-pattern '?"Task timed out" ?panicked ?"Runtime exited" ?INIT_REPORT'
```

**Try first:** if it fails while starting, a setting is missing or wrong: compare the function's setting names with `.env.example`. If it times out, look at the database.

## daibx-api-refused

**What it means:** AWS turned calls away, because too many ran at once.

**Look at:** the number of requests, and whether one route or many are called.

```sh
aws logs tail /aws/lambda/daibx-api-prod --region ap-southeast-1 --since 15m \
  --filter-pattern '{ $.route = * }'
```

**Try first:** if it is a flood, turn on Attack Mode in Vercel's firewall. If it is slow requests piling up, treat it as a database problem.

## daibx-scheduler-failed

**What it means:** one run of the scheduler failed. It runs every minute, so the next run usually catches up.

**Look at:** the scheduler's last lines.

```sh
aws logs tail /aws/lambda/daibx-scheduler-prod --region ap-southeast-1 --since 30m
```

**Try first:** if the next run worked, only note it. If every run fails, look at the database, then at the last release.

## daibx-scheduler-silent

**What it means:** the scheduler hasn't run for 15 minutes. Schedules, automations and notifications wait.

**Look at:** whether its timer is still on.

```sh
aws scheduler list-schedules --region ap-southeast-1 \
  --query 'Schedules[].[Name,State]' --output table
```

**Try first:** turn the timer on again if it is off. What was missed runs when it is back. The steps that made it are in [scheduler-setup.md](scheduler-setup.md).

## daibx-accounts-crashes

**What it means:** Accounts stopped or ran out of time. People may not be able to sign in, to any app that uses it.

**Look at:** the same lines as `daibx-api-crashes`, in `/aws/lambda/accounts-api-prod`.

**Try first:** open the sign-in page yourself. People who are already signed in to DaiBX can keep working. The steps in Accounts' own repository apply.

## daibx-backup-missing

**What it means:** no backup was finished for two days. The older ones are still there, for up to 14 days.

**Look at:** the last runs of the job.

```sh
gh run list --repo shanpadayhag/dai-bx-api --workflow backup.yml --limit 5
```

**Try first:** if the job is switched off, which GitHub does after 60 quiet days, turn it on with `gh workflow enable backup.yml --repo shanpadayhag/dai-bx-api`. If it failed, open the run: the failed step says whether it was the login, a table that changed, the count or the storage. Then start it by hand and see it finish. Never skip the count to make it pass.

## daibx-page-down

**What it means:** the site, the API or the sign-in page didn't open, twice within a minute. The scheduler looks every 5 minutes, through Vercel, at the pages named in its `WATCHED_PAGES` setting. It runs on AWS, so if AWS itself is down in Singapore no email comes.

**Look at:** which page, and why.

```sh
aws logs filter-log-events --log-group-name /aws/lambda/daibx-scheduler-prod --region ap-southeast-1 \
  --filter-pattern '{ $.message = "page down" }' --max-items 5 --query 'events[].message' --output text
```

| Which one | Where the trouble probably is |
| --- | --- |
| the site | Vercel, or the last web release |
| `/backend/health` | the API or the database, if the site itself opens |
| the sign-in page | Accounts, or the database if both this and the API are down |

**Try first:** open the page yourself, then the supplier's status page: [Vercel](https://www.vercel-status.com), [AWS](https://health.aws.amazon.com/health/status), [Supabase](https://status.supabase.com). If no supplier reports anything, go back a version.
