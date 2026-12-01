if [ "$1" -ge 2 ]; then
    pkill -TERM -x phonelink-linux || true
fi
