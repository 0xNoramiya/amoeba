#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""A measurement that needs two quiet servers at once: e2e/quiet.py runs on each, and this ties the two together.
  on the one:    python3 e2e/quiet.py 0.96 python3 e2e/both.py listen ADDRESS
  on the other:  python3 e2e/quiet.py 0.96 python3 e2e/both.py with ADDRESS COMMAND...
ADDRESS is one of the first server's own. COMMAND starts once both were found quiet, and is stopped as soon as either turns
busy. It exits as the command does, or with 75 when the other server was or turned busy."""

import os, select, signal, socket, subprocess, sys, time

PORT = 4791
if sys.argv[1] == 'listen':
    with socket.create_server((sys.argv[2], PORT)) as here:
        here.settimeout(180)
        other, _ = here.accept()
        other.settimeout(None)
        other.sendall(b'quiet\n')
        other.recv(1)
        sys.exit(0)
for _ in range(180):
    try:
        other = socket.create_connection((sys.argv[2], PORT), 5)
        break
    except OSError:
        time.sleep(1)
else:
    print('# the other server is busy')
    sys.exit(75)
other.settimeout(10)
other.recv(6)
it = subprocess.Popen(sys.argv[3:], start_new_session=True)


def stop(*_):
    os.killpg(it.pid, signal.SIGTERM)
    it.wait(80)
    sys.exit(75)  # a test removes its machines then


signal.signal(signal.SIGTERM, stop)
while it.poll() is None:
    if select.select([other], [], [], 0.5)[0]:
        print('# the other server turned busy. This run does not count', flush=True)
        stop()
sys.exit(it.returncode)
