#!/usr/bin/env bash
# Checks the controls that live outside the code. It only reads, and never prints a value.
# Anything it can't read counts as failed. Usage: ops/check-controls.sh [--save <folder>]
set -uo pipefail

readonly GITHUB_OWNER="shanpadayhag"
readonly AWS_REGION_NAME="ap-southeast-1"
readonly SITE_ORIGIN="https://dai-bx.vercel.app"
readonly SITE_PAGES="/ /sign-in /tasks"
readonly PROD_FUNCTION_URL="https://feezjo6k7aw7kbbtgqhgojacre0menau.lambda-url.ap-southeast-1.on.aws/"
readonly OLDEST_PATCHED_MACOS_MAJOR=15
readonly LONGEST_UNLOCKED_SECONDS=300
readonly SHORTEST_HSTS_SECONDS=31536000
readonly OLDEST_BACKUP_HOURS=48
readonly FEWEST_SECURITY_TXT_DAYS=30
readonly ALARM_NAMES="daibx-faults daibx-page-down daibx-browser-errors daibx-api-crashes daibx-api-refused daibx-scheduler-failed daibx-scheduler-silent daibx-accounts-crashes daibx-backup-missing"

passed_count=0
failed_count=0

check() {
  local label="$1"
  shift
  if "$@" >/dev/null 2>&1; then
    passed_count=$((passed_count + 1))
    printf 'PASS  %s\n' "$label"
  else
    failed_count=$((failed_count + 1))
    printf 'FAIL  %s\n' "$label"
  fi
}

github_says() {
  local expected_answer="$1" api_path="$2" filter="$3" actual_answer
  actual_answer="$(gh api "repos/$GITHUB_OWNER/$api_path" --jq "$filter")" || return 1
  [[ "$actual_answer" == "$expected_answer" ]]
}

any_ruleset_matches() {
  local repository="$1" target="$2" filter="$3" ruleset_ids ruleset_id
  ruleset_ids="$(gh api "repos/$GITHUB_OWNER/$repository/rulesets?per_page=100" \
    --jq ".[] | select(.target == \"$target\" and .enforcement == \"active\") | .id")" || return 1
  for ruleset_id in $ruleset_ids; do
    github_says true "$repository/rulesets/$ruleset_id" "$filter" && return 0
  done
  return 1
}

master_needs_every_check() {
  local repository="$1" test_check_name="$2"
  any_ruleset_matches "$repository" branch "
    (.bypass_actors == [])
    and (.conditions.ref_name.exclude == [])
    and (.conditions.ref_name.include | any(. == \"~DEFAULT_BRANCH\" or . == \"refs/heads/master\"))
    and ([\"pull_request\", \"non_fast_forward\", \"deletion\"] - [.rules[].type] == [])
    and ([\"Dependency audit\", \"Self-review\", \"$test_check_name\"]
      - [.rules[] | select(.type == \"required_status_checks\")
        | .parameters.required_status_checks[].context] == [])
    and any(.rules[] | select(.type == \"code_scanning\") | .parameters.code_scanning_tools[];
      .tool == \"CodeQL\" and (.security_alerts_threshold
        | . == \"high_or_higher\" or . == \"medium_or_higher\" or . == \"all\"))"
}

version_tags_are_locked() {
  any_ruleset_matches "$1" tag '
    (.bypass_actors == [])
    and (.conditions.ref_name.exclude == [])
    and (.conditions.ref_name.include | any(. == "refs/tags/v*" or . == "~ALL"))
    and (["update", "deletion"] - [.rules[].type] == [])'
}

prod_opens_only_for_version_tags() {
  local repository="$1" tag_pattern="$2"
  github_says true "$repository/environments/prod" '.deployment_branch_policy.custom_branch_policies' \
    && github_says "tag $tag_pattern" "$repository/environments/prod/deployment-branch-policies" \
      '[.branch_policies[] | .type + " " + .name] | join(", ")'
}

dependabot_alerts_are_on() {
  gh api "repos/$GITHUB_OWNER/$1/vulnerability-alerts"
}

no_open_alert() {
  local api_path="$1" severity
  for severity in critical high; do
    github_says 0 "$api_path&severity=$severity&state=open&per_page=1" 'length' || return 1
  done
}

check_passed_on() {
  local repository="$1" commit="$2" check_name="$3"
  github_says success "$repository/commits/$commit/check-runs?per_page=100" \
    "[.check_runs[] | select(.name == \"$check_name\")] | max_by(.started_at) | .conclusion"
}

master_passed_its_checks() {
  local repository="$1" test_check_name="$2" pull_request_commit
  check_passed_on "$repository" master "Dependency audit" || return 1
  check_passed_on "$repository" master "$test_check_name" || return 1
  pull_request_commit="$(gh api "repos/$GITHUB_OWNER/$repository/commits/master/pulls" \
    --jq '[.[] | select(.merged_at != null)] | first | .head.sha // empty')" || return 1
  [[ -n "$pull_request_commit" ]] \
    && check_passed_on "$repository" "$pull_request_commit" "Self-review"
}

check_repository() {
  local repository="$1" test_check_name="$2" tag_pattern="$3"
  check "$repository: master takes only checked pull requests, with no way around" \
    master_needs_every_check "$repository" "$test_check_name"
  check "$repository: version tags can't be moved or deleted" version_tags_are_locked "$repository"
  check "$repository: prod secrets open only for $tag_pattern tags" \
    prod_opens_only_for_version_tags "$repository" "$tag_pattern"
  check "$repository: Dependabot alerts are on" dependabot_alerts_are_on "$repository"
  check "$repository: Dependabot security updates are on" \
    github_says true "$repository/automated-security-fixes" '.enabled and (.paused | not)'
  check "$repository: secret scanning is on" \
    github_says enabled "$repository" '.security_and_analysis.secret_scanning.status'
  check "$repository: a push holding a secret is refused" \
    github_says enabled "$repository" '.security_and_analysis.secret_scanning_push_protection.status'
  check "$repository: private vulnerability reports are on" \
    github_says true "$repository/private-vulnerability-reporting" '.enabled'
  check "$repository: CodeQL is on" \
    github_says configured "$repository/code-scanning/default-setup" '.state'
  check "$repository: no open CodeQL alert of high severity or above" \
    no_open_alert "$repository/code-scanning/alerts?tool_name=CodeQL"
  check "$repository: no open Dependabot alert of high severity or above" \
    no_open_alert "$repository/dependabot/alerts?sort=created"
  check "$repository: the newest commit on master passed every check" \
    master_passed_its_checks "$repository" "$test_check_name"
}

ask_aws() {
  aws --region "$AWS_REGION_NAME" --cli-connect-timeout 10 --cli-read-timeout 20 --output text "$@"
}

aws_account_summary_is() {
  local summary_key="$1" expected_value="$2" actual_value
  actual_value="$(ask_aws iam get-account-summary --query "SummaryMap.$summary_key")" || return 1
  [[ "$actual_value" == "$expected_value" ]]
}

has_console_password() {
  local user_name="$1" answer
  answer="$(ask_aws iam get-login-profile --user-name "$user_name" --query LoginProfile.UserName 2>&1)" \
    && return 0
  [[ "$answer" == *NoSuchEntity* ]] && return 1
  return 2
}

console_users_have_mfa() {
  local user_names user_name device_count
  user_names="$(ask_aws iam list-users --query 'Users[].UserName')" || return 1
  for user_name in $user_names; do
    has_console_password "$user_name"
    case $? in
      0) device_count="$(ask_aws iam list-mfa-devices --user-name "$user_name" --query 'length(MFADevices)')" || return 1
         [[ "$device_count" -gt 0 ]] || return 1 ;;
      1) ;;
      *) return 1 ;;
    esac
  done
}

a_budget_has_an_alert() {
  local account_id budget_names budget_name alert_count
  account_id="$(ask_aws sts get-caller-identity --query Account)" || return 1
  budget_names="$(ask_aws budgets describe-budgets --account-id "$account_id" --query 'Budgets[].[BudgetName]')" || return 1
  while IFS= read -r budget_name; do
    [[ -n "$budget_name" && "$budget_name" != None ]] || continue
    alert_count="$(ask_aws budgets describe-notifications-for-budget --account-id "$account_id" \
      --budget-name "$budget_name" --query 'length(Notifications)' </dev/null)" || return 1
    [[ "$alert_count" -gt 0 ]] && return 0
  done <<< "$budget_names"
  return 1
}

log_group_is_kept_for() {
  local log_group_name="$1" expected_days="$2" actual_days
  actual_days="$(ask_aws logs describe-log-groups --log-group-name-prefix "$log_group_name" \
    --query "logGroups[?logGroupName=='$log_group_name'].[retentionInDays]")" || return 1
  [[ "$actual_days" == "$expected_days" ]]
}

a_recent_backup_exists() {
  local backup_count
  backup_count="$(ask_aws cloudwatch get-metric-statistics --namespace DaiBX --metric-name BackupMade \
    --statistics Sum --period 3600 --start-time "$(date -u -v"-${OLDEST_BACKUP_HOURS}H" +%Y-%m-%dT%H:%M:%SZ)" \
    --end-time "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --query 'length(Datapoints)')" || return 1
  [[ "$backup_count" -gt 0 ]]
}

every_alarm_is_on() {
  local alarm_name alarms_on
  alarms_on="$(ask_aws cloudwatch describe-alarms --alarm-name-prefix daibx- \
    --query 'MetricAlarms[?ActionsEnabled && length(AlarmActions) > `0`].AlarmName' | tr '\t' '\n')" || return 1
  for alarm_name in $ALARM_NAMES; do
    grep -qx "$alarm_name" <<< "$alarms_on" || return 1
  done
}

alert_email_is_confirmed() {
  local account_id subscription_arns
  account_id="$(ask_aws sts get-caller-identity --query Account)" || return 1
  subscription_arns="$(ask_aws sns list-subscriptions-by-topic \
    --topic-arn "arn:aws:sns:$AWS_REGION_NAME:$account_id:daibx-alerts" \
    --query "Subscriptions[?Protocol=='email'].SubscriptionArn")" || return 1
  [[ "$subscription_arns" == *arn:aws:sns:* ]]
}

check_aws() {
  local function_name
  check "AWS: the root user has no access key" aws_account_summary_is AccountAccessKeysPresent 0
  check "AWS: the root user has a second factor" aws_account_summary_is AccountMFAEnabled 1
  check "AWS: everyone who can sign in to the console has a second factor" console_users_have_mfa
  check "AWS: a budget sends an alert" a_budget_has_an_alert
  for function_name in daibx-api daibx-scheduler accounts-api accounts-scheduler; do
    check "AWS: $function_name-prod logs are kept 90 days" \
      log_group_is_kept_for "/aws/lambda/$function_name-prod" 90
    check "AWS: $function_name-dev logs are kept 30 days" \
      log_group_is_kept_for "/aws/lambda/$function_name-dev" 30
  done
  check "AWS: a backup was made in the last $OLDEST_BACKUP_HOURS hours" a_recent_backup_exists
  check "AWS: every alarm is on" every_alarm_is_on
  check "AWS: the alarms' email address is confirmed" alert_email_is_confirmed
}

ask_site() {
  curl --silent --show-error --max-time 20 "$@"
}

page_header() {
  local page_path="$1" header_name="$2"
  ask_site --head --fail "$SITE_ORIGIN$page_path" | tr -d '\r' | awk -v wanted="$header_name:" '
    tolower($1) == wanted { sub(/^[^:]*: */, ""); print; was_found = 1 }
    END { exit !was_found }'
}

scripts_are_locked() {
  local page_path script_policy
  for page_path in $SITE_PAGES; do
    script_policy="$(page_header "$page_path" content-security-policy | tr ';' '\n' \
      | sed -n 's/^ *script-src //p')" || return 1
    [[ "$script_policy" == *"'self'"* && "$script_policy" != *unsafe-inline* ]] || return 1
  done
}

https_is_remembered() {
  local remembered_seconds
  remembered_seconds="$(page_header / strict-transport-security | sed -n 's/.*max-age=\([0-9]*\).*/\1/p')" || return 1
  [[ -n "$remembered_seconds" && "$remembered_seconds" -ge "$SHORTEST_HSTS_SECONDS" ]]
}

content_types_are_fixed() {
  [[ "$(page_header / x-content-type-options)" == nosniff ]]
}

http_moves_to_https() {
  local answer
  answer="$(ask_site --output /dev/null --write-out '%{http_code} %{redirect_url}' "http://${SITE_ORIGIN#https://}/")" || return 1
  [[ "$answer" == "308 $SITE_ORIGIN/" || "$answer" == "301 $SITE_ORIGIN/" ]]
}

direct_calls_are_refused() {
  local status_code
  status_code="$(ask_site --output /dev/null --write-out '%{http_code}' "${PROD_FUNCTION_URL}auth/session")" || return 1
  [[ "$status_code" == 403 ]]
}

security_txt_is_current() {
  local security_text expiry_time expiry_seconds
  security_text="$(ask_site --fail "$SITE_ORIGIN/.well-known/security.txt" | tr -d '\r')" || return 1
  grep -q '^Contact: https://' <<< "$security_text" || return 1
  expiry_time="$(sed -n 's/^Expires: //p' <<< "$security_text")"
  expiry_seconds="$(date -j -u -f %Y-%m-%dT%H:%M:%SZ "$expiry_time" +%s)" || return 1
  ((expiry_seconds - $(date +%s) > FEWEST_SECURITY_TXT_DAYS * 86400))
}

check_site() {
  check "Site: pages run only the scripts they were built with" scripts_are_locked
  check "Site: browsers remember to use HTTPS for a year or more" https_is_remembered
  check "Site: browsers don't guess content types" content_types_are_fixed
  check "Site: plain HTTP moves to HTTPS" http_moves_to_https
  check "Site: the API refuses calls that skip the website" direct_calls_are_refused
  check "Site: security.txt is valid for $FEWEST_SECURITY_TXT_DAYS more days" security_txt_is_current
}

disk_is_encrypted() {
  [[ "$(fdesetup status)" == "FileVault is On."* ]]
}

firewall_is_on() {
  /usr/libexec/ApplicationFirewall/socketfilterfw --getglobalstate | grep -qE 'State = [12]'
}

seconds_until_screen_turns_off() {
  local screen_saver_seconds display_sleep_minutes
  screen_saver_seconds="$(defaults -currentHost read com.apple.screensaver idleTime)" || screen_saver_seconds=0
  display_sleep_minutes="$(pmset -g custom | awk '
    $1 == "displaysleep" { if ($2 == 0) never = 1; if ($2 > longest) longest = $2 }
    END { print never ? 0 : longest + 0 }')" || return 1
  printf '%s\n%s\n' "$screen_saver_seconds" "$((display_sleep_minutes * 60))" \
    | awk '$1 > 0 && (!shortest || $1 < shortest) { shortest = $1 } END { if (!shortest) exit 1; print shortest }'
}

screen_locks_in_time() {
  local lock_answer lock_delay_seconds seconds_until_off
  lock_answer="$(sysadminctl -screenLock status 2>&1)" || return 1
  case "$lock_answer" in
    *"delay is immediate"*) lock_delay_seconds=0 ;;
    *"delay is "*" seconds"*) lock_delay_seconds="$(sed -n 's/.*delay is \([0-9]*\) seconds.*/\1/p' <<< "$lock_answer")" ;;
    *) return 1 ;;
  esac
  seconds_until_off="$(seconds_until_screen_turns_off)" || return 1
  [[ -n "$lock_delay_seconds" ]] && ((seconds_until_off + lock_delay_seconds <= LONGEST_UNLOCKED_SECONDS))
}

macos_is_patched() {
  local macos_version
  macos_version="$(sw_vers -productVersion)" || return 1
  ((${macos_version%%.*} >= OLDEST_PATCHED_MACOS_MAJOR))
}

check_computer() {
  check "This Mac: the disk is encrypted" disk_is_encrypted
  check "This Mac: the firewall is on" firewall_is_on
  check "This Mac: an idle screen asks for a password within 5 minutes" screen_locks_in_time
  check "This Mac: Apple still patches its macOS" macos_is_patched
}

run_every_check() {
  printf 'DaiBX control check, %s\n\n' "$(date '+%Y-%m-%d %H:%M %z')"
  check_repository dai-bx-api "Format, lint and test" 'v1.*'
  check_repository dai-bx-web "Format, lint, test and build" 'v3.*'
  check_aws
  check_site
  check_computer
  printf '\n%s passed, %s failed\n' "$passed_count" "$failed_count"
  ((failed_count == 0))
}

case "${1:-}" in
  "") run_every_check ;;
  --save)
    if [[ $# -ne 2 || ! -d "$2" ]]; then
      echo "--save needs a folder that exists" >&2
      exit 2
    fi
    run_every_check | tee -a "$2/$(date +%Y-%m-%d)-controls.txt" ;;
  *)
    echo "Usage: ops/check-controls.sh [--save <folder>]" >&2
    exit 2 ;;
esac
