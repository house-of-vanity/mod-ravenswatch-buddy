#!/usr/bin/env bash
set -euo pipefail
bin=${1:?pass the path to ravenswatch-buddy}
tmp=$(mktemp -d)
trap 'rm -f "$tmp/state" "$tmp/run" "$tmp/replay"; rmdir "$tmp"' EXIT
state="$tmp/state"
run="$tmp/run"
"$bin" inspect --state "$state" | grep -q '"status":"missing"'
printf 's\toverlay.rows\t[{"hp":42}]\ns\toverlay.meta\t{"heartbeat":%s}\n' "$(date +%s)" >"$state"
"$bin" record "$run" --state "$state" --seconds 2 &
pid=$!
for _ in {1..50}; do
    if [[ -s "$run" ]]; then break; fi
    sleep 0.02
done
sleep 0.4
: >"$state"
wait "$pid"
[[ $(wc -l <"$run") -eq 2 ]]
grep -q '"hp":42' "$run"
grep -q '"status":"inactive"' "$run"
"$bin" replay "$run" --instant >"$tmp/replay"
cmp "$run" "$tmp/replay"
if "$bin" record "$run" --state "$state" --seconds 1 2>/dev/null; then exit 1; fi
cmp "$run" "$tmp/replay"
echo "Record and replay passed"

printf 's\toverlay.rows\t[{"choice_1_event":"skill_proposed","choice_1_skill_name":"Sniper","choice_2_event":"object_proposed","choice_2_object_name":"Test"}]\ns\toverlay.meta\t{"heartbeat":%s}\n' "$(date +%s)" >"$state"
"$bin" inspect --state "$state" >"$tmp/replay"
grep -q '"choice_1_skill_name":"Sniper"' "$tmp/replay"
grep -q '"choice_2_object_name":"Test"' "$tmp/replay"

"$bin" rank-items tests/chest.json 'Adder Stone' 'Flaming Pearl' 'Ace of Spades Card' >"$tmp/replay"
grep -q '^Ace of Spades Card' <(head -1 "$tmp/replay")
if "$bin" rank-items tests/chest.json 'Adder Stone' '?' >/dev/null 2>&1; then exit 1; fi
