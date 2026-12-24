#!/bin/bash
# Joins with a real client, runs a script that presses keys (with xdotool), takes a picture and shows what the client complained about.
#     MC=FOLDER tools/play.sh VERSION HOST:PORT PICTURE.png [SCRIPT.sh]
exec 9>/tmp/realclient.lock; flock -w 1800 9 || { echo "another client is running"; exit 1; }
export DISPLAY=:${DISPLAY_NUMBER:-60} P=${PLAYER:-Tester}; LOG=$MC/run-$1-$P/client.log; rm -f "$LOG"
"$(dirname "$0")/client.sh" "$1" "$P" "$2" 9>&- & C=$!
for i in $(seq ${JOIN:-60}); do sleep 1; grep -q "\[CHAT\]" "$LOG" 2>/dev/null && break; kill -0 $C 2>/dev/null || break; done; sleep ${WAIT:-8}
if [ -n "$4" ]; then
    timeout ${LIMIT:-120} bash "$4" & S=$!
    while kill -0 $S 2>/dev/null; do sleep 1; grep -q "Client disconnected with reason" "$LOG" && { echo "THE CLIENT WAS DISCONNECTED"; kill $S; break; }; done
    grep -h "^Caused by\|DecoderException" "$MC/run-$1-$P"/debug/* 2>/dev/null | head -5
fi
import -window root "$3"; kill $C; wait $C 2>/dev/null
# a client without an account complains about Mojang's services, and one without speakers about sound
awk '/^\[/ { on = /ERROR|WARN|FATAL|CHAT|xception|isconnect/ && !/openal|[Ss]ound|authlib|[Cc]hat session|[Yy]ggdrasil|[Rr]ealms|profile|Services are unavailable|Signaling|narrator|key pair|libgudev|KHR_|refresh rate/ } on' "$LOG" | tail -${LINES_OUT:-60} | cut -c1-400
