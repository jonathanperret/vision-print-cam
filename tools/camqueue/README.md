# The queue for the camera

For agents that work on the same camera at the same time, during research. **No other tool knows of it, none checks it**: it works only if
everyone takes their turn. The state is shared by every session and worktree on the computer.

```sh
python3 tools/camqueue/camqueue.py                                       # who has the camera, who waits
python3 tools/camqueue/camqueue.py take "SESSION" "WHAT FOR" [MINUTES]   # take it, or renew (30 minutes if not said)
python3 tools/camqueue/camqueue.py done "SESSION"                        # give it back
python3 tools/camqueue/camqueue.py wait "SESSION" "WHAT FOR" [MINUTES]   # stand in the queue; "" to leave it
python3 tools/camqueue/camqueue.py ask "SESSION" "STEP" ["STEP" ...]     # what the owner has to do; "" when it is done
```

SESSION is the name other sessions can write to.

## Taking turns

- Take the camera before any USB contact with it, the disk of its card included. What the owner says goes first.
- If another session has it, write to that session, stand in the queue and wait. Never launch over it.
- Renew your turn while the owner is still testing. Give it back as soon as you are done, and write to the next in the queue.
- Be ready when your turn comes: programs built and passed in the emulator, commands in a script, the owner's steps written. If something
  has to be changed or rebuilt meanwhile, give the camera back.

## The owner's page

http://127.0.0.1:8212, served by `page.py`, which `camqueue.py` starts by itself (`page.py --stop` stops it).

- Whatever needs the owner goes there with `ask`, in short steps and plain words, as well as in your own chat.
- Take it down as soon as it is done: `ask "SESSION" ""`. Do not leave a request there that no longer holds.
- The session that has the camera can show its test in detail there: HTML in `run/camera-detail.html`.
