# Scheduler setup

`daibx-scheduler` is the second Lambda in this repository. EventBridge Scheduler calls it once a minute, and each call runs the card schedules that are due: it moves each card to the top of its target list and records the run. It has no HTTP address. It connects to the same database as `daibx-api`, with the same credentials.

Set it up once per environment, before pushing a commit whose deploy workflow uploads it: the deploy only updates the function's code and fails if the function doesn't exist yet. Every step runs in `ap-southeast-1`, in account `566252491895`. Replace `<env>` with `dev` or `prod` throughout.

## 1. Build it

```sh
cargo lambda build --release --arm64 --output-format zip --bin daibx-scheduler
```

The zip lands at `target/lambda/daibx-scheduler/bootstrap.zip`.

## 2. Create its execution role

The function only needs to write its logs.

```sh
aws iam create-role \
  --role-name daibx-scheduler-<env> \
  --assume-role-policy-document '{
    "Version": "2012-10-17",
    "Statement": [{
      "Effect": "Allow",
      "Principal": { "Service": "lambda.amazonaws.com" },
      "Action": "sts:AssumeRole"
    }]
  }'
aws iam attach-role-policy \
  --role-name daibx-scheduler-<env> \
  --policy-arn arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole
```

## 3. Create the function

It needs `DATABASE_URL` (the same value `daibx-api-<env>` uses, from `.env.<env>`) and `RUST_LOG`. Pass the settings through a file readable only by you, and delete it afterwards, so the connection string stays out of your shell history. Sign-in alerts also need the mail settings in step 8.

```sh
umask 077
printf '{"Variables":{"DATABASE_URL":"%s","RUST_LOG":"info"}}' "$DATABASE_URL" > scheduler-env.json
aws lambda create-function \
  --function-name daibx-scheduler-<env> \
  --runtime provided.al2023 \
  --architectures arm64 \
  --handler bootstrap \
  --memory-size 256 \
  --timeout 60 \
  --role arn:aws:iam::566252491895:role/daibx-scheduler-<env> \
  --zip-file fileb://target/lambda/daibx-scheduler/bootstrap.zip \
  --environment file://scheduler-env.json
rm scheduler-env.json
aws lambda wait function-active-v2 --function-name daibx-scheduler-<env>
```

A call handles at most 100 due schedules. 60 seconds leaves room for all of them on a cold start.

## 4. Let the deploy role update it

The deploy role `daibx-api-<env>-deploy` may update only `daibx-api-<env>` so far. Give it the scheduler too, as a second inline policy:

```sh
aws iam put-role-policy \
  --role-name daibx-api-<env>-deploy \
  --policy-name daibx-scheduler-deploy \
  --policy-document '{
    "Version": "2012-10-17",
    "Statement": [{
      "Effect": "Allow",
      "Action": ["lambda:UpdateFunctionCode", "lambda:GetFunction", "lambda:GetFunctionConfiguration"],
      "Resource": "arn:aws:lambda:ap-southeast-1:566252491895:function:daibx-scheduler-<env>"
    }]
  }'
```

## 5. Create the invoke role

Only EventBridge Scheduler, acting for this account, may call the function.

```sh
aws iam create-role \
  --role-name daibx-scheduler-<env>-invoke \
  --assume-role-policy-document '{
    "Version": "2012-10-17",
    "Statement": [{
      "Effect": "Allow",
      "Principal": { "Service": "scheduler.amazonaws.com" },
      "Action": "sts:AssumeRole",
      "Condition": { "StringEquals": { "aws:SourceAccount": "566252491895" } }
    }]
  }'
aws iam put-role-policy \
  --role-name daibx-scheduler-<env>-invoke \
  --policy-name invoke-daibx-scheduler \
  --policy-document '{
    "Version": "2012-10-17",
    "Statement": [{
      "Effect": "Allow",
      "Action": "lambda:InvokeFunction",
      "Resource": "arn:aws:lambda:ap-southeast-1:566252491895:function:daibx-scheduler-<env>"
    }]
  }'
```

## 6. Create the schedule

```sh
aws scheduler create-schedule \
  --name daibx-scheduler-<env> \
  --schedule-expression 'rate(1 minute)' \
  --flexible-time-window Mode=OFF \
  --target '{
    "Arn": "arn:aws:lambda:ap-southeast-1:566252491895:function:daibx-scheduler-<env>",
    "RoleArn": "arn:aws:iam::566252491895:role/daibx-scheduler-<env>-invoke",
    "RetryPolicy": { "MaximumRetryAttempts": 0 }
  }'
```

Retries are off because the next minute's call is the retry: a run that failed leaves its schedule due.

## 7. Check it

Call it once by hand, then read its latest log lines:

```sh
aws lambda invoke --function-name daibx-scheduler-<env> response.json && cat response.json && rm response.json
aws logs tail /aws/lambda/daibx-scheduler-<env> --since 5m
```

The answer looks like `{"ranCount":0,"failedCount":0,"archivedCount":0,"signInAlertsSent":0}`, and the log shows a `due schedules ran` line every minute. A run that fails logs `a due schedule failed to run` with the schedule's id.

To stop the scheduler without deleting anything:

```sh
aws scheduler update-schedule --name daibx-scheduler-<env> --state DISABLED \
  --schedule-expression 'rate(1 minute)' --flexible-time-window Mode=OFF \
  --target '{"Arn":"arn:aws:lambda:ap-southeast-1:566252491895:function:daibx-scheduler-<env>","RoleArn":"arn:aws:iam::566252491895:role/daibx-scheduler-<env>-invoke"}'
```

## 8. Remove the mail settings

Sign-in alerts moved to Accounts in v1.11.0, so neither Lambda sends mail. Once v1.11.0 is deployed, remove `SMTP_*` and `MAIL_FROM` from both functions, and `APP_ORIGIN` from the scheduler. Each copy of a mail password is one more place it can leak from.

The files hold secrets, so they are readable only by you and deleted straight after.

```sh
umask 077
for function_name in daibx-api-<env> daibx-scheduler-<env>; do
  aws lambda get-function-configuration --function-name "${function_name}" \
    --query 'Environment.Variables' > function-env.json
  pattern='^(SMTP_.*|MAIL_FROM)$'
  [ "${function_name}" = daibx-scheduler-<env> ] && pattern='^(SMTP_.*|MAIL_FROM|APP_ORIGIN)$'
  jq --arg pattern "${pattern}" '{Variables: with_entries(select(.key | test($pattern) | not))}' \
    function-env.json > function-env-next.json
  aws lambda update-function-configuration --function-name "${function_name}" \
    --environment file://function-env-next.json --query 'LastUpdateStatus'
  rm function-env.json function-env-next.json
  aws lambda wait function-updated-v2 --function-name "${function_name}"
done
```

## 9. Give it the web push key

The scheduler sends notifications, so it needs `VAPID_PRIVATE_KEY` and `VAPID_SUBJECT`, the same values as `daibx-api-<env>`. The API won't start without them, so set them on the API first, then copy them over before deploying a version that sends notifications. Without them, everything else keeps running and each cold start logs `notifications are off until the VAPID settings are set`.

Each environment has its own key. Make one with:

```sh
openssl ecparam -name prime256v1 -genkey -noout -outform DER | tail -c +8 | head -c 32 | base64 | tr '+/' '-_' | tr -d '=\n'
```

Never change a live key: browsers keep the matching public key, so every device would have to turn notifications on again. Copy the values the same way as the mail settings, with the pattern `^(VAPID_PRIVATE_KEY|VAPID_SUBJECT)$`:

```sh
umask 077
aws lambda get-function-configuration --function-name daibx-api-<env> \
  --query 'Environment.Variables' > api-env.json
aws lambda get-function-configuration --function-name daibx-scheduler-<env> \
  --query 'Environment.Variables' > scheduler-env.json
jq -s '{Variables: (.[1] + (.[0] | with_entries(select(.key | test("^(VAPID_PRIVATE_KEY|VAPID_SUBJECT)$")))))}' \
  api-env.json scheduler-env.json > scheduler-env-next.json
aws lambda update-function-configuration --function-name daibx-scheduler-<env> \
  --environment file://scheduler-env-next.json --query 'LastUpdateStatus'
rm api-env.json scheduler-env.json scheduler-env-next.json
aws lambda wait function-updated-v2 --function-name daibx-scheduler-<env>
```

Notifications run last in each call: at most 500 sends, 8 at a time, each with a 5-second timeout.

## 10. Tell it which pages to watch

Every 5 minutes the scheduler opens the pages in `WATCHED_PAGES`, looks twice before it calls one down, and logs `page down`, which rings `daibx-page-down`. Only production has the setting; without it, nothing is watched. Each page is an address, a space and the text it must contain, with `;` between pages:

```
https://dai-bx.vercel.app/ DaiBX; https://dai-bx.vercel.app/backend/health "status":"ok"; https://sp-account.vercel.app/sign-in Sign in
```
