#!/usr/bin/env bash
set -euo pipefail
bin=${1:?pass the path to ravenswatch-buddy}
tmp=$(mktemp -d)
trap 'rm -f "$tmp/state" "$tmp/run" "$tmp/replay"; rmdir "$tmp"' EXIT
state="$tmp/state"
run="$tmp/run"
"$bin" inspect --state "$state" | grep -q '"status":"missing"'
if interpreter=$(command -v lua5.4 || command -v lua); then
    "$interpreter" tests/protocol.lua --emit >"$state"
    "$bin" inspect --state "$state" >"$tmp/replay"
    grep -q '"choice_12_event":"ui:open"' "$tmp/replay"
fi
printf 's\toverlay.rows\t[{"hp":42,"damage":101,"combat_run":1,"dealt_power":100,"enemy_damage_power":100,"enemy_hits_power":4,"dealt_other":1,"scenery_damage":1}]\ns\toverlay.meta\t{"heartbeat":%s}\n' "$(date +%s)" >"$state"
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
report=$("$bin" damage "$run")
grep -q 'Recorded 101 · Game total 101' <<<"$report"
grep -q 'power .*100.0%' <<<"$report"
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

printf '%s\n' '{"status":"fresh","data":{"level":3,"talent_count":1,"rerolls":3}}' >"$state"
"$bin" rank-items "$state" Power_Up_Astral_Relearn_Talents_High Power_Up_Astral_Upgrade_Talents_High Power_Up_Astral_Reroll_High >"$tmp/replay"
head -1 "$tmp/replay" | grep -q '^Vision of Fate.*+4 Stars of Fate'

printf '%s\n' '{"version":1,"elapsed_ms":500,"snapshot":{"status":"fresh","data":{"selection_serial":1,"selection_kind":"item_or_reward","stock_probe":"Power_Up_Grimoire_Damage_Low|Power_Up_Grimoire_Reroll_Low|Power_Up_Grimoire_Armor_Low","choice_1_event":"gameplay:CROWS_MAP_REVEAL","choice_1_serial":1}}}' >"$tmp/replay"
"$bin" choices "$tmp/replay" | grep -q 'Chapter on War (+6 DMG).*+2 Stars of Fate.*+16 Armor'
"$bin" history "$tmp/replay" | grep -q 'Map reveal events  1'
echo "Reward amounts and map history passed"

printf '%s\n' '{"version":1,"elapsed_ms":500,"snapshot":{"status":"fresh","data":{"shop":1,"choice_1_event":"ui:open","choice_1_class":"SandmanMenu","choice_1_serial":1,"reduce_all_dream_shard_prices":0.9,"reduce_sandman_dream_shard_prices":1,"dream_shard_costs_modifier":0}}}' '{"version":1,"elapsed_ms":1000,"snapshot":{"status":"fresh","data":{"choice_1_event":"sandman_buy","choice_1_serial":2,"choice_1_article_name":"Power_Up_Sandman_Minor_Reroll","choice_1_article_price":45}}}' >"$tmp/replay"
"$bin" choices "$tmp/replay" --advice | grep -q '#1 shop.*current advice  none'
"$bin" audit "$tmp/replay" | grep -Fq 'paid 45  base 50  estimated 45  [price match]'
echo "Legacy advice and shop price audit passed"

# Neither client can identify the buyer from the open menu serial alone.
for role in host guest; do
    is_host=0
    if [[ $role == host ]]; then is_host=1; fi
    printf '%s\n' \
        '{"version":1,"elapsed_ms":10,"snapshot":{"status":"fresh","data":{"combat_run":2,"game_session_size":2,"hero_count":2,"is_session_host":'"$is_host"',"local_confirmed":true,"recorder_name":"Private","party_1_label":"Private","party_1_enemy_hits":1,"choice_1_event":"ui:open","choice_1_serial":1,"choice_1_class":"SandmanMenu"}}}' \
        '{"version":1,"elapsed_ms":500,"snapshot":{"status":"fresh","data":{"combat_run":2,"game_session_size":1,"hero_count":1,"choice_1_event":"sandman_buy","choice_1_serial":2,"choice_1_screen_serial":1,"choice_1_article_name":"Damage_Attack","choice_1_article_price":100}}}' >"$tmp/replay"
    report=$("$bin" party "$tmp/replay")
    [[ $report == *"$role · 2 players"* && $report == *"party size unknown"* && $report != *Private* ]]
    [[ -z $("$bin" audit "$tmp/replay") ]]
    "$bin" history "$tmp/replay" | grep -q 'Party · Sandman.*100 shards'
done
echo "Co-op host and guest attribution passed"

printf 's\toverlay.rows\t[{"hero_controllers":"Skill Controller Attack Controller Burst|Skill_Defense_Reload|Skill Controller Passive More Ammo|Skill Controller Passive Bonus Object|Skill Controller Power Quest Explode|Skill Controller Special Quest Dream Shard|Skill Controller Attack Rose AOE|Skill Controller Special Projectile"}]\ns\toverlay.meta\t{"heartbeat":%s}\n' "$(date +%s)" >"$state"
"$bin" inspect --state "$state" >"$tmp/replay"
grep -q '"hero_name":"Juliet"' "$tmp/replay"
if grep -q 'hero_controllers' "$tmp/replay"; then exit 1; fi
printf '%s\n' '{"version":1,"elapsed_ms":500,"snapshot":{"status":"fresh","data":{"selection_serial":1,"selection_kind":"talent","skill_menu":1,"talent_stage":"level_up","held_talents":"Skill Controller Attack Controller Burst","offer_count":2,"offer_1":"Skill Controller Passive More Ammo","offer_tier_1":0,"offer_2":"Skill Controller Defense Reload","offer_tier_2":1}}}' >"$tmp/replay"
"$bin" choices "$tmp/replay" --advice | grep -q 'Juliet.*Large Chambers (Common).*Defensive Reload (Rare).*Suggested · Defensive Reload'
echo "Hero recognition and advice passed"
printf '%s\n' '{"version":1,"elapsed_ms":500,"snapshot":{"status":"fresh","data":{"selection_serial":2,"selection_kind":"item_or_reward","selection_screen":"SelectionMenu","item_menu":1,"stock_probe":"Temp_Dmg_Per_Health_Globe","stock_sources":"owner_resource"}}}' >"$tmp/replay"
"$bin" coverage "$tmp/replay" | grep -q 'single offer.*Hungry Grass'
"$bin" choices "$tmp/replay" --advice | grep -q 'Take · Hungry Grass'
echo "Single reward coverage passed"

printf 's\toverlay.rows\t[{"grant_history":"first_chapter","grant_observer":true,"grant_totals":"Damage_Attack=2|Damage_Power=1|Power_Up_Sandman_Minor_Reroll=1","item_registrations":4}]\ns\toverlay.meta\t{"heartbeat":%s}\n' "$(date +%s)" >"$state"
"$bin" inspect --state "$state" >"$tmp/replay"
grep -q '"active_items":"Damage_Attack|Damage_Power"' "$tmp/replay"
grep -q '"item_stacks":{"Damage_Attack":2,"Damage_Power":1}' "$tmp/replay"
"$bin" rank-items "$tmp/replay" 'Golden Egg' 'Joker Card' >"$state"
grep -q '^Joker Card' <(head -1 "$state")
"$bin" item-coverage >"$state"
grep -q '^Cursed: 14/14 rules' "$state"
echo "Inventory and item scoring passed"

printf '%s\n' '{"status":"fresh","data":{"combat_run":1,"hero_name":"Juliet","held_talents":"AttackBurst","dealt_power":5700,"enemy_damage_power":5700,"enemy_hits_power":57,"recent_damage_power":5700,"recent_hits_power":57,"recent_burst_power":300,"dealt_attack":4300,"enemy_damage_attack":4300,"enemy_hits_attack":43,"recent_damage_attack":4300,"recent_hits_attack":43,"recent_burst_attack":200}}' >"$state"
"$bin" rank-items "$state" Damage_Attack Damage_Power >"$tmp/replay"
head -1 "$tmp/replay" | grep -q '^King of Clubs Card.*57% of recent enemy damage'
printf '%s\n' '{"status":"fresh","data":{"completed_melodies":"Lucky_Hans_Melody","grant_history":"first_chapter","grant_observer":true,"grant_totals":"Reduce_Dash_CD=1","item_registrations":1}}' >"$state"
"$bin" rank-items "$state" Reduce_Dash_CD Reduce_All_DS_Price >"$tmp/replay"
head -1 "$tmp/replay" | grep -Fq 'Set 2/2 · +15% move speed'
echo "Playstyle and melody advice passed"
