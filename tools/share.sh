# Part of a suite's sessions, so that several machines do one suite between them: SHARE=2/4 is the second of four shares (tools/checks.sh NAME:2/4);
# without it, all of them. Each session goes to the share with the fewest emulated seconds so far: every share works out the same division, so each
# session is in exactly one. For the suites' scripts:   . ../../tools/share.sh
SHARE=${SHARE:-1/1}
[[ $SHARE =~ ^([1-9][0-9]*)/([1-9][0-9]*)$ ]] && ((BASH_REMATCH[1] <= BASH_REMATCH[2])) || { echo "PROBLEM: SHARE=$SHARE: not a share"; exit 2; }
share_loads=() share_mine=' ' share_others=' '
for ((i = 0; i < ${SHARE#*/}; i++)); do share_loads[i]=0; done

mine() {    # NAME SECONDS: a session of about this length; is it for this share? Not in a subshell: it counts
    local i least=0
    for i in "${!share_loads[@]}"; do ((share_loads[i] >= share_loads[least])) || least=$i; done
    share_loads[least]=$((share_loads[least] + ${2%.*}))
    if [ $((least + 1)) = "${SHARE%/*}" ]; then share_mine+="$1 "; else share_others+="$1 "; return 1; fi
}
ours() {    # NAME: was it for this share? For the verdicts
    [[ $share_mine != *" $1 "* ]] || return 0
    [[ $share_others = *" $1 "* ]] || echo "PROBLEM: $1: no session has this name"
    return 1
}
session() { # NAME LOG COMMAND...: runs it meanwhile if it is for this share; its length is what follows --seconds, with a tenth of what is
            # skipped (--skip). How long each took: times.txt beside the logs
    local name=$1 log=$2 seconds; shift 2
    seconds=$(printf '%s\n' "$@" | awk -F: 'o == "--seconds" { s += $1 } o == "--skip" { s -= .9 * ($2 - $1) } { o = $0 } END { print int(s + 1) }')
    mine "$name" "$seconds" || return 0
    { local from=$SECONDS; "$@" > "$log" 2>&1 < /dev/null || true; echo "$name: $seconds s in $((SECONDS - from)) s" >> "$(dirname "$log")/times.txt"; } &
}
