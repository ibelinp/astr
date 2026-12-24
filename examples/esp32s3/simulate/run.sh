#!/bin/bash
# Checks the beacon without hardware: main.cpp, a simulated Si5351, then the real receiver. usage: run.sh RECEIVER
set -e
cd "$(dirname "$0")"; D=$(mktemp -d); trap 'rm -rf "$D"' EXIT; bad=0
for f in astr si5351; do cc -std=c99 -O2 -Wall -Wextra -Wpedantic -c ../../../c/$f.c -o "$D/$f.o"; done
# name, seconds, true crystal frequency, what must be heard, then the settings
try() {
    local name=$1 s=$2 ref=$3 want=$4; shift 4
    c++ -std=c++17 -O2 -Wall -Wextra -I. -I../../../c "$@" ../src/main.cpp simulate.cpp "$D"/*.o -o "$D/$name"
    "$D/$name" "$s" "$D/$name.wav" $ref 2> "$D/$name.log" || { cat "$D/$name.log"; return 1; }
    "$RX" "$D/$name.wav" | sed -E 's/^.* dB (x[0-9]) */\1 /' > "$D/$name.txt"
    if [ "$(cat "$D/$name.txt")" == "$want" ]; then echo "ok    $name"; else echo "FAIL  $name"; cat "$D/$name.log" "$D/$name.txt"; return 1; fi
}
RX=$1; P="51.5000,-0.1201, altitude 30 m"; T="temperature 31 C"; at="-DLATITUDE=51.5 -DLONGITUDE=-0.12 -DALTITUDE_M=30"; pids=()
try 20m 60 "" "x1 N4IP-0 beacon $P, $T" '-DCALLSIGN="N4IP"' -DDIAL_HZ=14095600 $at & pids+=($!)
try 40m_long_callsign 100 "" "$(printf 'x1 PJ4/N4IP-4 name PJ4/N4IP, beacon\nx1 PJ4/N4IP-4 beacon %s, mountain, power 10 dBm, antenna dipole, %s, battery 3.725 V\nx1 PJ4/N4IP-4 sensor page 0; 1 temperature 31.4 C; 2 hours 0 h' "$P" "$T")" '-DCALLSIGN="PJ4/N4IP"' -DNODE=4 -DDIAL_HZ=7038600 -DPIN_BATTERY=1 -DWHAT=ASTR_MOUNTAIN -DPOWER_DBM=10 -DANTENNA=ASTR_DIPOLE -DSEND_SENSORS=1 $at & pids+=($!)
try 10m_27MHz_crystal 60 27000300 "x1 N4IP-0 beacon $P, $T" '-DCALLSIGN="N4IP"' -DDIAL_HZ=28124600 -DREFERENCE_HZ=27000000 $at & pids+=($!)
try four_copies 90 "" "$(for i in 1 2 3 4; do echo "x1 N4IP-0 beacon $P, $T"; done)" '-DCALLSIGN="N4IP"' -DDIAL_HZ=10138700 -DREPEATS=4 $at & pids+=($!)
try no_callsign 30 "" "" -DDIAL_HZ=14095600 & pids+=($!)
try no_frequency 30 "" "" '-DCALLSIGN="N4IP"' & pids+=($!)
for p in "${pids[@]}"; do wait $p || bad=1; done
[ $bad == 0 ] && echo "all good" || { echo FAILED; exit 1; }
