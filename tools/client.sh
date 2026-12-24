#!/bin/bash
# Starts a real Minecraft client that joins a server in offline mode, without a screen of its own (Xvfb).
#     MC=FOLDER tools/client.sh VERSION PLAYER HOST:PORT
# FOLDER is that of `tools/fetch.py FOLDER VERSION --assets`. What the client says goes to FOLDER/run-VERSION-PLAYER/client.log.
V=$1; N=$2; T=$3; D=$MC/$V; R=$MC/run-$V-$N; export DISPLAY=:${DISPLAY_NUMBER:-60}
mkdir -p "$R"; rm -f "$R/client.log"
[ -e "/tmp/.X11-unix/X${DISPLAY#:}" ] || { Xvfb "$DISPLAY" -screen 0 1280x720x24 +extension GLX >/dev/null 2>&1 & sleep 1; }
cat > "$R/options.txt" <<O
renderDistance:6
simulationDistance:5
maxFps:20
onboardAccessibility:false
skipMultiplayerWarning:true
joinedFirstServer:true
tutorialStep:none
pauseOnLostFocus:false
narrator:0
graphicsMode:0
graphicsPreset:"fast"
enableVsync:false
soundDevice:""
O
read -r JAVA ASSETS <<< "$(python3 -c 'import json,sys;v=json.load(open(sys.argv[1]));print(v["javaVersion"]["majorVersion"],v["assetIndex"]["id"])' "$D/version.json")"
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
export SDL_VIDEO_X11_FORCE_EGL=1 SDL_VIDEO_FORCE_EGL=1 XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-/tmp/xdg} LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
ACCESS=(); [ "$JAVA" -ge 25 ] && ACCESS=(--enable-native-access=ALL-UNNAMED --add-exports java.base/jdk.internal.misc=ALL-UNNAMED)
exec "/usr/lib/jvm/java-$JAVA-openjdk-amd64/bin/java" -Xmx2g "${ACCESS[@]}" -Dorg.lwjgl.system.SharedLibraryExtractPath="$R/natives" \
    -cp "$(cat "$D/cp.txt"):$D/client.jar" net.minecraft.client.main.Main --username "$N" --version "$V" --gameDir "$R" \
    --assetsDir "$MC/assets" --assetIndex "$ASSETS" --uuid 00000000000000000000000000000000 --accessToken 0 --versionType release \
    --width 1280 --height 720 ${T:+--quickPlayMultiplayer "$T"} > "$R/client.log" 2>&1
