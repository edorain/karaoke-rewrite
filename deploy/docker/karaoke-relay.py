#!/usr/bin/env python3
"""Run a relay for the lifetime of its upstream listener."""

import signal
import socket
import subprocess
import sys
from threading import Event


def upstream_available(address):
    try:
        if address.startswith("/"):
            with socket.socket(socket.AF_UNIX) as connection:
                connection.settimeout(1)
                connection.connect(address)
        else:
            host, port = address.rsplit(":", 1)
            with socket.create_connection((host, int(port)), timeout=1):
                pass
        return True
    except OSError:
        return False


def supervise(address, command):
    stopping = Event()
    signal.signal(signal.SIGTERM, lambda *_: stopping.set())
    signal.signal(signal.SIGINT, lambda *_: stopping.set())
    with subprocess.Popen(command) as relay:
        failures = 0
        while not stopping.is_set():
            try:
                return relay.wait(timeout=1)
            except subprocess.TimeoutExpired:
                if upstream_available(address):
                    failures = 0
                else:
                    failures += 1
                    if failures == 2:
                        print("Upstream closed; stopping guest relay", flush=True)
                        break
        relay.terminate()
        try:
            relay.wait(timeout=2)
        except subprocess.TimeoutExpired:
            relay.kill()
            relay.wait()
    return 0


if __name__ == "__main__":
    sys.exit(supervise(sys.argv[1], sys.argv[2:]))
