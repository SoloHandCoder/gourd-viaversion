#!/bin/bash
# Joins with a real client, runs a script that presses keys (with xdotool), takes a picture and shows what the client complained about.
#     MC=FOLDER tools/play.sh VERSION HOST:PORT PICTURE.png [SCRIPT.sh]
exec 9>/tmp/realclient.lock; flock -w 1800 9 || { echo "another client is running"; exit 1; }
export DISPLAY=:${DISPLAY_NUMBER:-60} P=${PLAYER:-Tester}; LOG=$MC/run-$1-$P/client.log; rm -f "$LOG"
"$(dirname "$0")/client.sh" "$1" "$P" "$2" 9>&- & C=$!
for i in $(seq ${JOIN:-60}); do sleep 1; grep -q "\[CHAT\]" "$LOG" 2>/dev/null && break; kill -0 $C 2>/dev/null || break; done; sleep ${WAIT:-8}
[ -n "$4" ] && timeout ${LIMIT:-120} bash "$4"
import -window root "$3"; kill $C; wait $C 2>/dev/null
grep -E "ERROR|WARN|CHAT|xception|isconnect|^\s+at net.minecraft|Caused" "$LOG" | grep -vi "openal\|sound\|authlib\|chat session\|yggdrasil\|realms\|profile" | tail -${LINES_OUT:-30} | cut -c1-400
