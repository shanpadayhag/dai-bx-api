# Restore a backup

There are two cases. Pick one before you start.

| | A. DaiBX's data is damaged | B. The whole database is gone |
| --- | --- | --- |
| When | tables or rows of DaiBX are wrong or missing, and signing in to Accounts still works | Supabase lost the project, or it can't be opened |
| Restores | DaiBX's tables, in the database it is in now | DaiBX and Accounts, in a new Supabase project |
| Leaves alone | Accounts and Study Aid | Study Aid comes back from its own backup |
| What people lose | what they did in DaiBX since the backup | that, and every password or authenticator change since the backup |

A backup is at most one day old when the nightly job works. In both cases people sign in again and turn notifications on again.

Never try this on production. To practise, use throwaway local databases ("Practising", below).

## You need

- the DaiBX backup key, from the password manager, or from its second place;
- the Cloudflare account, and `aws login`;
- for case B, `TOTP_KEYS` and `TOTP_KEY_CURRENT` from the password manager;
- `age` and the Postgres 17 tools: `brew install age postgresql@17`, then `export PATH="$(brew --prefix postgresql@17)/bin:$PATH"`;
- this repository at its `master`, and for case B the accounts repository next to it.

## 1. Stop the apps

Nobody may write while the data is replaced. Write down what the first command says, because step 7 puts it back.

```sh
for function_name in daibx-api-prod daibx-scheduler-prod; do
  aws lambda get-function-concurrency --region ap-southeast-1 --function-name "$function_name"
  aws lambda put-function-concurrency --region ap-southeast-1 --function-name "$function_name" --reserved-concurrent-executions 0
done
```

In case B, do the same for `accounts-api-prod` and `accounts-scheduler-prod`.

## 2. Open the backup

Work in a private folder that this Terminal window remembers, and stay in the api repository:

```sh
umask 077
export restore_folder="$(mktemp -d)"
```

In the Cloudflare dashboard, open **R2 → daibx-backups → nightly** and download the newest file from before the damage. Then move it, with its real name:

```sh
mv ~/Downloads/<name>.tar.age "$restore_folder/backup.tar.age"
```

Check that it is the file the nightly job made. The SHA-256 the first command prints must be in the line the last one prints:

```sh
shasum -a 256 "$restore_folder/backup.tar.age"
gh run list --repo shanpadayhag/dai-bx-api --workflow backup.yml --limit 20
gh run view <run id from that night> --repo shanpadayhag/dai-bx-api --log | grep 'Backed up'
```

If they differ, someone replaced the file. Don't restore it: take the night before, and rotate the storage keys. GitHub keeps these logs for 90 days, longer than the backups.

Copy the backup key in the password manager, and open the file. The key goes from the clipboard straight to `age` and is never saved:

```sh
pbpaste | age --decrypt --identity - --output "$restore_folder/backup.tar" "$restore_folder/backup.tar.age"
pbcopy </dev/null
tar --extract --file="$restore_folder/backup.tar" --directory="$restore_folder"
cat "$restore_folder/started_at.txt"
```

The last line is when the backup was made. Everything after it is lost.

## 3. Keep what can still be read

Do this even when the data looks useless. It is the only way back if the backup turns out to be worse. Set the address first, as the `postgres` role, with the connection string from the password manager:

```sh
read -rs DATABASE_URL && export DATABASE_URL
source ops/verified-database-url.sh
pg_dump "$(reachable_database_url "$DATABASE_URL")" --format=custom --schema=public --schema=accounts --file="$restore_folder/before-restore.dump"
```

If the database can't be read at all, go on without it.

## 4. Case A: restore DaiBX where it is

```sh
ops/restore-daibx-in-place.sh "$restore_folder"
```

It replaces DaiBX's tables, checks every count, and erases from DaiBX each person who no longer has an account, all in one transaction. If anything fails, nothing has changed. It says how many people it erased. If that number is more than a few, stop and find out why before you go on.

A table added after the backup was made can stop it, because it still points at the old tables. Drop that table, run it again, and step 6 brings it back empty.

Go on at step 6.

## 5. Case B: restore everything into a new project

1. Create a Supabase project in Singapore with Postgres 17. Set `RESTORE_DATABASE_URL` to its session pooler address, as the `postgres` role:
   ```sh
   read -rs RESTORE_DATABASE_URL && export RESTORE_DATABASE_URL
   ops/restore-into-empty-database.sh "$restore_folder"
   export DATABASE_URL="$RESTORE_DATABASE_URL"
   ```
2. Find the people who deleted their account after the backup. Accounts logs a reference for each, and AWS keeps it for 90 days:
   ```sh
   started_at_seconds="$(date -j -u -f '%Y-%m-%dT%H:%M:%SZ' "$(cat "$restore_folder/started_at.txt")" +%s)"
   aws logs filter-log-events --region ap-southeast-1 --log-group-name /aws/lambda/accounts-api-prod \
     --start-time "${started_at_seconds}000" --filter-pattern '{ $.message = "account deleted" }' \
     --query 'events[].message' --output json \
     | grep -oE 'security_ref[\\": ]+[0-9a-f-]{36}' | grep -oE '[0-9a-f-]{36}$' | sort -u >"$restore_folder/deleted-accounts.txt"
   wc -l "$restore_folder/deleted-accounts.txt"
   ```
3. Erase them from Accounts, then from DaiBX. Accounts also queues a message that tells every other app to erase them:
   ```sh
   source ops/verified-database-url.sh
   psql "$(reachable_database_url "$DATABASE_URL")" --set=ON_ERROR_STOP=1 --single-transaction \
     --set=deletion_log_file="$restore_folder/deleted-accounts.txt" \
     --file=ops/erase-people-in-deletion-log.sql --file=ops/erase-people-without-an-account.sql
   ```
4. Give each login a new password with `\password daibx_app`, `\password accounts_app` and `\password daibx_backup` in `psql`, and make the backup login read-only again:
   ```sh
   psql "$(reachable_database_url "$DATABASE_URL")" --set=ON_ERROR_STOP=1 --file=ops/create-backup-role.sql
   ```
5. Put the new addresses where they are used: `DATABASE_URL` on the four functions, `DATABASE_URL` in the `prod` environment of both repositories (as `postgres`), and `BACKUP_DATABASE_URL` in this repository's `backup` environment. `TOTP_KEYS` stays the same, or nobody's authenticator works.

## 6. Bring the tables up to date

```sh
DATABASE_URL="$(reachable_database_url "$DATABASE_URL")" sqlx migrate run
psql "$(reachable_database_url "$DATABASE_URL")" --set=ON_ERROR_STOP=1 --file=ops/schedule-purge.sql
```

In case B, do the same from the accounts repository, with `operator migrate` and its own `ops/schedule-purge.sql`.

## 7. Start the apps

Put back what step 1 showed. When it showed nothing, remove the limit:

```sh
for function_name in daibx-api-prod daibx-scheduler-prod; do
  aws lambda delete-function-concurrency --region ap-southeast-1 --function-name "$function_name"
done
curl --fail https://dai-bx.vercel.app/backend/health
```

Sign in, and check that your own tasks are there. In case B, start Accounts first.

## 8. Tell people, and clean up

- Tell everyone what was lost, and since when. In case B, also say that password and authenticator changes since the backup are undone, so they should be made again.
- Write it down in the private incident register, and follow `docs/security/breach-procedure.md` if someone may have seen the data.
- Start **Nightly backup** by hand, so there is a good copy again.
- Remove every opened file:
  ```sh
  rm -rf "${restore_folder:?}"
  unset DATABASE_URL RESTORE_DATABASE_URL restore_folder
  ```

## Practising

Once for each case, and again whenever the backup job or these scripts change. `ops/tests/test-backup.sh` and `ops/tests/test-restore.sh` do it with made-up data on a throwaway server:

```sh
ACCOUNTS_REPOSITORY=../../accounts ops/tests/test-backup.sh
ACCOUNTS_REPOSITORY=../../accounts ops/tests/test-restore.sh
```

With a real backup, follow steps 2, 4 and 5 against local databases, and leave out everything that touches AWS, Supabase or GitHub. For case B, run Accounts, the API and the web app locally against the copy with the production `TOTP_KEYS` and the local mail settings, so no email can go out. It passes when you can sign in with your own password and code and see your own tasks. Then remove the databases and the opened files, and record the date and how long it took.
