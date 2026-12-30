# Change management policy

- **Owner:** Shan Padayhag
- **Version:** 2026-12-30
- **Next review:** 2027-06-30

How a change reaches the people who use DaiBX, and why it can't skip its checks.

## The normal way

1. The change is made on a release branch, with its tests. Pushing it runs CI, and deploys the API to development.
2. A pull request to `master` carries the self-review checklist.
3. It merges only when formatting, lint, tests, the dependency audit, code scanning and the self-review have passed. This holds for the owner too, with no way around it.
4. A version tag on the merged commit deploys production. A tag can't be moved or deleted.
5. A GitHub Release says what changed, in plain words, and names any known vulnerability it fixes.

Nobody else can approve a change, so no approval is asked for. The checks stand in for the second person.

Dependabot's pull requests skip the self-review boxes, not the other checks.

## When it can't wait

If GitHub is down, or a fix can't wait, the owner may deploy by hand. Then:

- the same change goes through a pull request afterwards;
- the change log says what was skipped, why, and when it was caught up.

## Undoing a change

- The web app goes back by promoting the previous deployment.
- The API goes back by deploying the previous tag.
- A database migration isn't rolled back. A new migration corrects it, so a migration is written to work with the version before it.

## Settings outside the code

A change to GitHub, AWS, Vercel or Supabase settings goes in the platform checklist with its date. `ops/check-controls.sh` finds the ones that changed without anyone noticing.
