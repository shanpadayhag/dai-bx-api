#!/usr/bin/env bash
# Calls every read the pages make 50 times, then moves one card 50 times, as the throwaway
# account from seed-search-year.sql. Delete that account afterwards.
# It ends with a query for the function's own times, which are the ones the target is about.
set -euo pipefail

: "${READS_API_URL:?Set READS_API_URL to the API address, for example http://localhost:9000}"
: "${READS_ACCESS_TOKEN:?Set READS_ACCESS_TOKEN to the access token the seed was given}"
: "${READS_SITE_ORIGIN:?Set READS_SITE_ORIGIN to the web address the API accepts, as in its APP_ORIGINS}"

readonly CALL_COUNT=50

work_folder="$(mktemp -d)"
trap 'rm -rf "${work_folder:?}"' EXIT
(
  umask 077
  printf 'header = "Cookie: __Host-daibx_access=%s"\nheader = "x-daibx-origin-secret: %s"\nheader = "Origin: %s"\n' \
    "$READS_ACCESS_TOKEN" "${READS_ORIGIN_SECRET:-}" "$READS_SITE_ORIGIN" > "$work_folder/headers"
)

call_api() {
  curl --silent --show-error --config "$work_folder/headers" "$@"
}

pick() {
  python3 -c 'import json, sys; answer = json.load(sys.stdin); print(eval(sys.argv[1], {"answer": answer}))' "$1"
}

time_calls() {
  local label="$1" call_number answer
  shift
  : > "$work_folder/times"
  for ((call_number = 1; call_number <= CALL_COUNT; call_number++)); do
    answer="$(call_api --output /dev/null --write-out '%{http_code} %{time_total}' "$@")"
    if [[ "${answer%% *}" != 200 ]]; then
      echo "$label answered ${answer%% *}" >&2
      exit 1
    fi
    echo "${answer#* }" >> "$work_folder/times"
  done
  sort -n "$work_folder/times" | awk -v label="$label" '
    { seconds[NR] = $1 }
    END { printf "%-42s round trip p50 %5.0f ms, p95 %5.0f ms\n", label,
      seconds[int(NR * 0.50 + 0.5)] * 1000, seconds[int(NR * 0.95 + 0.5)] * 1000 }'
}

time_read() {
  time_calls "GET $1" "$READS_API_URL$2"
}

time_card_moves() {
  local call_number list_id status_code
  for ((call_number = 1; call_number <= CALL_COUNT; call_number++)); do
    list_id="$first_list_id"
    ((call_number % 2)) && list_id="$second_list_id"
    status_code="$(call_api --output /dev/null --write-out '%{http_code}' \
      --header 'Content-Type: application/json' \
      --data "{\"listId\":\"$list_id\",\"position\":0}" "$READS_API_URL/cards/$card_id/move")"
    if [[ "$status_code" != 200 ]]; then
      echo "POST /cards/{card_id}/move answered $status_code" >&2
      exit 1
    fi
  done
  echo "POST /cards/{card_id}/move: $CALL_COUNT moves made"
}

board_id="$(call_api "$READS_API_URL/boards" | pick 'answer[0]["id"]')"
call_api "$READS_API_URL/boards/$board_id" > "$work_folder/board"
first_list_id="$(pick 'answer["lists"][0]["id"]' < "$work_folder/board")"
second_list_id="$(pick 'answer["lists"][1]["id"]' < "$work_folder/board")"
card_id="$(pick 'answer["lists"][0]["cards"][0]["id"]' < "$work_folder/board")"
task_group_id="$(call_api "$READS_API_URL/task-groups" | pick 'answer[0]["id"]')"
week_start="$(date -u +%Y-%m-%d)"

started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
time_read /auth/session /auth/session
time_read /account /account
time_read /account/time-tracking /account/time-tracking
time_read /account/notifications /account/notifications
time_read /categories /categories
time_read /task-groups /task-groups
time_read '/task-groups/{id}/tasks' "/task-groups/$task_group_id/tasks"
time_read /boards /boards
time_read '/boards/{id}' "/boards/$board_id"
time_read '/boards/{id}/archived-cards' "/boards/$board_id/archived-cards"
time_read '/cards/{id}' "/cards/$card_id"
time_read '/cards/{id}/history' "/cards/$card_id/history"
time_read '/lists/{id}/export' "/lists/$first_list_id/export"
time_read '/calendar/events, a week' "/calendar/events?start=$week_start&days=7&timeZone=Asia/Manila"
time_read /today/up-next /today/up-next
time_read /activity /activity
time_read /tracking/running /tracking/running
time_read '/search?q=plan' '/search?q=plan'
time_card_moves
finished_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

cat <<QUERY

From $started_at to $finished_at. The function's own times, in CloudWatch Logs Insights:

filter ispresent(route) | stats count() as calls, pct(duration_ms, 95) as p95_ms by method, route | sort p95_ms desc
QUERY
