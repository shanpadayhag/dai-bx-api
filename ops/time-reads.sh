#!/usr/bin/env bash
# Calls every read the pages make 50 times, then moves one card 50 times, each move ticking
# 10 tasks, as the throwaway account from seed-search-year.sql. Delete that account afterwards.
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
  curl --silent --show-error --connect-timeout 5 --retry 4 --retry-all-errors --retry-delay 1 \
    --config "$work_folder/headers" "$@"
}

pick() {
  python3 -c 'import json, sys; answer = json.load(sys.stdin); print(eval(sys.argv[1], {"answer": answer}))' "$1"
}

time_calls() {
  local label="$1" address="$2" call_number refused_call
  local requests=()
  for ((call_number = 1; call_number <= CALL_COUNT; call_number++)); do
    requests+=(--output /dev/null "$address")
  done
  call_api --write-out '%{http_code} %{time_total}\n' "${requests[@]}" > "$work_folder/answers"
  refused_call="$(awk '$1 != 200 { print $1; exit }' "$work_folder/answers")"
  if [[ -n "$refused_call" ]]; then
    echo "$label answered $refused_call" >&2
    exit 1
  fi
  awk '{ print $2 }' "$work_folder/answers" | sort -n | awk -v label="$label" '
    { seconds[NR] = $1 }
    END { printf "%-42s round trip p50 %5.0f ms, p95 %5.0f ms\n", label,
      seconds[int(NR * 0.50 + 0.5)] * 1000, seconds[int(NR * 0.95 + 0.5)] * 1000 }'
}

time_read() {
  time_calls "GET $1" "$READS_API_URL$2"
}

send_json() {
  local method="$1" path="$2" body="$3"
  call_api --fail --request "$method" --header 'Content-Type: application/json' --data "$body" \
    "$READS_API_URL$path"
}

time_card_moves() {
  local tasks move_id call_number answer
  tasks="$(python3 -c 'import json, sys
print(json.dumps({"name": "Card move timing", "tasks": [
    {"name": f"Timed task {number}", "card": sys.argv[1], "tasks": []} for number in range(1, 11)]}))' "$card_id")"
  send_json POST /task-groups/import "$tasks" > /dev/null
  send_json PATCH "/lists/$second_list_id" '{"onEnter":"completeTasks"}' > /dev/null
  for ((call_number = 1; call_number <= CALL_COUNT; call_number++)); do
    answer="$(send_json POST "/cards/$card_id/move" "{\"listId\":\"$second_list_id\",\"position\":0}")"
    if [[ "$(pick 'answer["moveEffects"]["completedTaskCount"]' <<< "$answer")" != 10 ]]; then
      echo "a card move didn't tick 10 tasks" >&2
      exit 1
    fi
    move_id="$(pick 'answer["moveEffects"]["moveId"]' <<< "$answer")"
    send_json POST "/cards/$card_id/moves/$move_id/undo" '{}' > /dev/null
  done
  echo "POST /cards/{card_id}/move: $CALL_COUNT moves made, each ticking 10 tasks and then undone"
}

board_id="$(call_api "$READS_API_URL/boards" | pick 'answer[0]["id"]')"
call_api "$READS_API_URL/boards/$board_id" > "$work_folder/board"
first_list_id="$(pick 'answer["lists"][0]["id"]' < "$work_folder/board")"
second_list_id="$(pick 'answer["lists"][1]["id"]' < "$work_folder/board")"
card_id="$(pick 'next(card["id"] for card in answer["cards"] if card["listId"] == answer["lists"][0]["id"])' < "$work_folder/board")"
task_group_id="$(call_api "$READS_API_URL/task-groups" | pick 'answer[0]["id"]')"
week_start="$(date -u +%Y-%m-%d)"

started_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
if [[ "${1:-}" != moves ]]; then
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
fi
time_card_moves
finished_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

cat <<QUERY

From $started_at to $finished_at. The function's own times, in CloudWatch Logs Insights:

filter ispresent(route) | stats count() as calls, pct(duration_ms, 95) as p95_ms by method, route | sort p95_ms desc
QUERY
