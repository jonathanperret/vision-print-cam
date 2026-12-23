# Sourced by the run_emu_checks.sh of photo-print, devices and pd1000 once they have defined run(): from then on `run ...` starts the case in
# the background, JOBS at a time (default 3, the processors of GitHub's Mac runners), and runs_done waits for all of them and prints what
# each said, in the order they were started. The emulator counts its own time, so a case gives the same result however busy the machine is.
eval "$(declare -f run | sed '1s/^run /run_one /')"
RUN_PIDS=(); RUN_OUT=$(mktemp -d)
run() {
    while [ "$(jobs -rp | wc -l)" -ge "${JOBS:-3}" ]; do sleep 0.1; done
    run_one "$@" > "$RUN_OUT/${#RUN_PIDS[@]}" 2>&1 &
    RUN_PIDS+=($!)
}
runs_done() {
    local i bad=0
    for i in "${!RUN_PIDS[@]}"; do
        wait "${RUN_PIDS[$i]}" || { echo "PROBLEMS: case $((i + 1)) of this script failed"; bad=1; }
        cat "$RUN_OUT/$i"
    done
    rm -r "$RUN_OUT"
    return $bad
}
