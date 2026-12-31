#!/usr/bin/env bash
# Creates DaiBX's alarms, the log filters that feed them and the email they ring, in Singapore.
# Running it again changes nothing that is already right. docs/runbook.md explains each alarm.
# Usage: ALERT_EMAIL=<address> ops/set-up-alarms.sh
set -euo pipefail

: "${ALERT_EMAIL:?Set ALERT_EMAIL to the address the alarms write to}"

readonly AWS_REGION_NAME="ap-southeast-1"
readonly TOPIC_NAME="daibx-alerts"
readonly METRIC_NAMESPACE="DaiBX"
readonly FIVE_MINUTES=300
readonly FIFTEEN_MINUTES=900
readonly ONE_HOUR=3600
readonly ONE_DAY=86400
readonly LOG_GROUPS_WITH_FAULTS="daibx-api-prod daibx-scheduler-prod accounts-api-prod accounts-scheduler-prod"

ask_aws() {
  aws --region "$AWS_REGION_NAME" --output text "$@"
}

send_alerts_to_the_owner() {
  local subscribed_addresses
  topic_arn="$(ask_aws sns create-topic --name "$TOPIC_NAME" --query TopicArn)"
  subscribed_addresses="$(ask_aws sns list-subscriptions-by-topic --topic-arn "$topic_arn" \
    --query 'Subscriptions[].Endpoint')"
  if [[ $'\t'"$subscribed_addresses"$'\t' != *$'\t'"$ALERT_EMAIL"$'\t'* ]]; then
    ask_aws sns subscribe --topic-arn "$topic_arn" --protocol email \
      --notification-endpoint "$ALERT_EMAIL" >/dev/null
    echo "AWS has sent a confirmation email. No alarm arrives until its link is opened."
  fi
}

count_log_lines() {
  local function_name="$1" filter_name="$2" metric_name="$3" filter_pattern="$4"
  ask_aws logs put-metric-filter \
    --log-group-name "/aws/lambda/$function_name" \
    --filter-name "$filter_name" \
    --filter-pattern "$filter_pattern" \
    --metric-transformations "metricName=$metric_name,metricNamespace=$METRIC_NAMESPACE,metricValue=1"
}

create_alarm() {
  local alarm_name="$1" description="$2"
  shift 2
  ask_aws cloudwatch put-metric-alarm \
    --alarm-name "$alarm_name" \
    --alarm-description "$description See docs/runbook.md, $alarm_name." \
    --alarm-actions "$topic_arn" \
    --statistic Sum \
    "$@"
  echo "Ready: $alarm_name"
}

create_function_alarm() {
  local alarm_name="$1" description="$2" function_name="$3" metric_name="$4"
  create_alarm "$alarm_name" "$description" \
    --namespace AWS/Lambda --metric-name "$metric_name" \
    --dimensions "Name=FunctionName,Value=$function_name" \
    --period "$FIVE_MINUTES" --evaluation-periods 1 \
    --comparison-operator GreaterThanOrEqualToThreshold --threshold 1 \
    --treat-missing-data notBreaching
}

send_alerts_to_the_owner

for function_name in $LOG_GROUPS_WITH_FAULTS; do
  count_log_lines "$function_name" daibx-faults Faults '{ $.level = "ERROR" }'
done
count_log_lines daibx-api-prod daibx-browser-errors BrowserErrors '{ $.message = "browser error" }'
count_log_lines daibx-scheduler-prod daibx-page-down PagesDown '{ $.message = "page down" }'

create_alarm daibx-faults "Something failed inside DaiBX or Accounts." \
  --namespace "$METRIC_NAMESPACE" --metric-name Faults \
  --period "$FIVE_MINUTES" --evaluation-periods 1 \
  --comparison-operator GreaterThanOrEqualToThreshold --threshold 1 \
  --treat-missing-data notBreaching

create_alarm daibx-page-down "The site, the API or the sign-in page doesn't open." \
  --namespace "$METRIC_NAMESPACE" --metric-name PagesDown \
  --period "$FIVE_MINUTES" --evaluation-periods 1 \
  --comparison-operator GreaterThanOrEqualToThreshold --threshold 1 \
  --treat-missing-data notBreaching

create_alarm daibx-browser-errors "Pages are breaking in people's browsers." \
  --namespace "$METRIC_NAMESPACE" --metric-name BrowserErrors \
  --period "$ONE_HOUR" --evaluation-periods 1 \
  --comparison-operator GreaterThanOrEqualToThreshold --threshold 5 \
  --treat-missing-data notBreaching

create_function_alarm daibx-api-crashes "The DaiBX API crashed or timed out." daibx-api-prod Errors
create_function_alarm daibx-api-refused "AWS turned calls to the DaiBX API away." daibx-api-prod Throttles
create_function_alarm daibx-scheduler-failed "A run of the scheduler failed." daibx-scheduler-prod Errors
create_function_alarm daibx-accounts-crashes "Accounts crashed or timed out." accounts-api-prod Errors

create_alarm daibx-scheduler-silent "The scheduler has stopped running." \
  --namespace AWS/Lambda --metric-name Invocations \
  --dimensions Name=FunctionName,Value=daibx-scheduler-prod \
  --period "$FIFTEEN_MINUTES" --evaluation-periods 1 \
  --comparison-operator LessThanThreshold --threshold 1 \
  --treat-missing-data breaching

create_alarm daibx-backup-missing "No backup was made for two days." \
  --namespace "$METRIC_NAMESPACE" --metric-name BackupMade \
  --period "$ONE_DAY" --evaluation-periods 2 \
  --comparison-operator LessThanThreshold --threshold 1 \
  --treat-missing-data breaching
