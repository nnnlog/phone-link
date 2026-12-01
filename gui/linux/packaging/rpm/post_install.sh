# An upgrade: a running copy quits and starts the new program (src/restart.rs).
if [ "$1" -ge 2 ]; then
    pkill -USR1 -x phonelink-linux || true
fi
