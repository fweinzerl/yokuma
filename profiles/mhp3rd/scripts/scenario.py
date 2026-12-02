#!/usr/bin/env python3
"""Record or replay a scenario: a save, the controller reads and the camera per flip.

scenario.py record DIR   plays with a window until it is closed, then replays once to note the overlays
scenario.py replay DIR   replays headless and checks that the same overlays are installed

DIR holds ms0/, pad.json, camera.json, overlays.json; its parent holds settings.ini. Recording copies ms0/ from
GAME_DIR. Replays run in emulated time with a fixed clock, so they repeat exactly. The environment is passed on,
so switches such as MHP3RD_AUDIO_DUMP work on a replay too.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time

RTC_US = "1767225600000000"
# Seconds without a controller read before a replay counts as hung.
STALL = 10


def die(message):
    print(f"ERROR: scenario: {message}", file=sys.stderr)
    sys.exit(1)


def run(bin_path, game_dir, scenario, record):
    game = tempfile.mkdtemp(prefix="scenario-")
    try:
        for f in ("EBOOT.ELF", "disc.iso"):
            os.symlink(os.path.realpath(f"{game_dir}/{f}"), f"{game}/{f}")
        shutil.copytree(f"{scenario}/ms0", f"{game}/ms0")
        shutil.copy(f"{scenario}/../settings.ini", f"{game}/settings.ini")
        env = dict(os.environ, MHP3RD_RTC_US=RTC_US, MHP3RD_INSTANT_CPU="1")
        tapes = {"PAD": f"{scenario}/pad.json", "CAMERA": f"{scenario}/camera.json"}
        if record:
            env.update({f"MHP3RD_{k}_RECORD": os.path.abspath(v) for k, v in tapes.items()})
        else:
            env.update({f"MHP3RD_{k}_REPLAY": os.path.abspath(v) for k, v in tapes.items()})
            env.update(MHP3RD_UNTHROTTLED="1", MHP3RD_TRACE_PAD_READS="1", MHP3RD_NO_RENDER="1", MHP3RD_NO_AUDIO="1")
        p = subprocess.Popen([bin_path, game], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                             errors="replace")
        lines, last = [], [time.monotonic()]

        def read():
            for line in p.stdout:
                if line.startswith("[pad-read]"):
                    last[0] = time.monotonic()
                else:
                    lines.append(line)
                    sys.stdout.write(line)

        reader = threading.Thread(target=read)
        reader.start()
        while p.poll() is None:
            time.sleep(1)
            if not record and time.monotonic() - last[0] > STALL:
                p.kill()
                p.wait()
                reader.join()
                die(f"no controller read for {STALL} s")
        reader.join()
        if p.returncode != 0:
            die(f"yokuma exited with {p.returncode}")
        return [line.split()[2] for line in lines if line.startswith("[overlay] installed")]
    finally:
        shutil.rmtree(game)


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("record", "replay"):
        die("usage: scenario.py record|replay DIR")
    mode, scenario = sys.argv[1:]
    bin_path, game_dir = os.environ["BIN"], os.environ["GAME_DIR"]
    if mode == "record":
        if os.path.exists(scenario):
            die(f"{scenario} exists already")
        os.makedirs(scenario)
        shutil.copytree(f"{game_dir}/ms0", f"{scenario}/ms0")
        run(bin_path, game_dir, scenario, True)
        overlays = run(bin_path, game_dir, scenario, False)
        json.dump(overlays, open(f"{scenario}/overlays.json", "w"), indent=0)
        print(f"scenario: recorded {scenario}, {len(overlays)} overlays")
        return
    overlays = run(bin_path, game_dir, scenario, False)
    expected = json.load(open(f"{scenario}/overlays.json"))
    if overlays != expected:
        die(f"overlays differ: {overlays} instead of {expected}")
    print(f"scenario: {scenario} replayed, {len(overlays)} overlays as recorded")


main()
