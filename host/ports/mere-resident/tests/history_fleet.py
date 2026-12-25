import argparse
from ipaddress import IPv4Address
import json
from queue import Empty, Queue
import secrets
import shlex
import subprocess
import threading

ABOUT = """Exchange kept document versions between two Linux machines over their private LAN.

Build once with `cargo test -p mere-resident --lib --features test-fixtures --no-run`
and place the test binary on both machines. The driver passes disposable enrolment
data and one ticket; versions travel only through the resident's own lane.
"""
TEST = "sync::document_history::tests::fleet::kept_versions_cross_two_machines"
PREFIX = "HISTORY-FLEET "


class Side:
    def __init__(self, args, role, host, binary, bind, peer):
        self.role, self.queue, self.tail = role, Queue(), []
        remote = ["timeout", "--kill-after=5s", "300s", "env", f"MERE_HISTORY_FLEET_ROLE={role}",
                  f"MERE_HISTORY_FLEET_BIND={bind}", f"MERE_HISTORY_FLEET_PEER={peer}",
                  binary, TEST, "--ignored", "--exact", "--nocapture"]
        self.proc = subprocess.Popen(
            [args.ssh, "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", "--", host,
             "umask 077; exec " + shlex.join(remote)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, encoding="utf-8", errors="replace")
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.proc.stdout:
            if line.startswith(PREFIX):
                label, body = line[len(PREFIX):].rstrip().split(" ", 1)
                self.queue.put((label, json.loads(body)))
            else:
                self.tail = (self.tail + [line.rstrip()])[-30:]
        self.queue.put((None, None))

    def send(self, value):
        self.proc.stdin.write(json.dumps(value) + "\n")
        self.proc.stdin.flush()

    def expect(self, label):
        try:
            got, body = self.queue.get(timeout=100)
        except Empty:
            got, body = "nothing", None
        if got != label:
            raise RuntimeError(f"{self.role}: expected {label}, got {got}\n" + "\n".join(self.tail))
        print(f"{self.role}: {label}", flush=True)
        return body

    def finish(self):
        self.expect("closed")
        if self.proc.wait(timeout=30):
            raise RuntimeError(f"{self.role} failed at exit\n" + "\n".join(self.tail))

    def stop(self):
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait()


def run(args):
    sides = []
    try:
        origin = Side(args, "origin", args.origin, args.origin_exe, args.origin_ip, args.sibling_ip)
        sides.append(origin)
        sibling = Side(args, "sibling", args.sibling, args.sibling_exe, args.sibling_ip, args.origin_ip)
        sides.append(sibling)
        seed = list(secrets.token_bytes(32))
        for side in sides:
            side.send(seed)
        sibling.send(origin.expect("wallet"))
        origin.send(sibling.expect("persona"))
        sibling.send(origin.expect("listing"))
        sibling.send(origin.expect("ticket"))
        nodes = [side.expect("node") for side in sides]
        assert nodes[0] != nodes[1]
        origin.send(nodes[1])
        sibling.send(nodes[0])
        for side in sides:
            side.expect("keyed")
        first, second = offered = origin.expect("offered")
        sibling.send(offered)
        roots = sibling.expect("adopted")
        origin.send("release")
        assert origin.expect("released") == first
        sibling.send("released")
        assert sibling.expect("saw-release") == first
        origin.send("stop")
        origin.finish()
        sibling.send("origin-gone")
        assert sibling.expect("reopened-without-origin") == second
        sibling.finish()
        print("Kept versions:", *roots)
    finally:
        for side in sides:
            side.stop()


def main():
    parser = argparse.ArgumentParser(description=ABOUT, formatter_class=argparse.RawTextHelpFormatter)
    for side in ("origin", "sibling"):
        parser.add_argument(f"--{side}", required=True, help="known Linux SSH host")
        parser.add_argument(f"--{side}-exe", required=True, help="absolute path to the test binary there")
        parser.add_argument(f"--{side}-ip", required=True, type=IPv4Address, help="its private address")
    parser.add_argument("--ssh", default="ssh", help="SSH client to use")
    args = parser.parse_args()
    if args.origin == args.sibling or args.origin_ip == args.sibling_ip:
        parser.error("two different machines are required")
    run(args)


if __name__ == "__main__":
    main()
