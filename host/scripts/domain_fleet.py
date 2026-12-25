import json
import os
import queue
import shlex
import subprocess
import sys
import threading

USAGE_TEXT = """Drive the ignored Unix M4/M5 test on two hosts with the same test binary.

    cargo test -p mere-resident --lib --no-run
    python domain_fleet.py HOST_A HOST_B path/to/first/test-binary path/to/second/test-binary [projects] [owner-dials]

Binary paths are absolute or relative to each remote home directory. The
driver exchanges only public bootstrap material, barriers and the final
revision. Each process creates its own disposable profile and custodian.

With `projects`, a private draft of a Git checkout is recovered on the second
host instead. A HOST may be `name=address` where its SSH entry is out of date.

The second host dials the first. A Mac with its firewall on drops calls to an
unsigned test binary, so a Mac that is first needs `owner-dials`.
"""

TESTS = {
    "domain": ("paired_domain_peer", ("paired", "keyed", "attached", "edit", "branched")),
    "projects": ("paired_projects_peer", ("paired", "keyed", "attached", "recovered", "branched")),
}


class Peer:
    def __init__(self, host, path, role, test):
        self.host = host
        self.output = queue.Queue()
        command = f"MERE_FLEET_ROLE={role} {shlex.quote(path)} --exact sync::domain_graph::tests::fleet::{test} --ignored --nocapture"
        name, _, address = host.partition("=")
        moved = ["-o", f"HostName={address}"] if address else []
        self.proc = subprocess.Popen(
            [os.environ.get("SSH", "ssh"), "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes", *moved, "--", name, command],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
        )
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.proc.stdout:
            if line.startswith("MERE-FLEET "):
                self.output.put(line)
        self.output.put(None)

    def expect(self, name):
        try:
            line = self.output.get(timeout=150)
        except queue.Empty as exc:
            raise TimeoutError(f"{self.host} did not reach {name}") from exc
        if not line or not line.startswith(f"MERE-FLEET {name} "):
            raise RuntimeError(f"{self.host} did not report {name}")
        return json.loads(line.split(" ", 2)[2])

    def send(self, data):
        self.proc.stdin.write(json.dumps(data) + "\n")
        self.proc.stdin.flush()

    def close(self):
        try:
            self.proc.stdin.close()
        except BrokenPipeError:
            pass
        try:
            self.proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            self.proc.terminate()
            self.proc.wait()


def run(host_a, host_b, path_a, path_b, kind="domain", owner_dials=False):
    test, stages = TESTS[kind]
    if host_a == host_b:
        raise ValueError("two distinct hosts are required")
    peers = []
    try:
        peers.append(Peer(host_a, path_a, "owner", test))
        peers.append(Peer(host_b, path_b, "reader", test))
        owner, reader = peers
        a, b = [peer.expect("root") for peer in peers]
        graph = list(os.urandom(32))
        called, caller = (reader, owner) if owner_dials else (owner, reader)
        other = {owner: b, reader: a}
        called.send([graph, other[called], []])
        node, ticket = called.expect("ticket")
        caller.send([graph, other[caller], [ticket]])
        nodes = {called: node, caller: caller.expect("ticket")[0]}
        owner.send(nodes[reader])
        reader.send(nodes[owner])
        for stage in stages:
            for peer in peers:
                peer.expect(stage)
            print(host_a, host_b, stage, flush=True)
            for peer in peers:
                peer.send(stage)
        left, right = [peer.expect("resolved") for peer in peers]
        if left != right:
            raise RuntimeError("different resolved heads")
        for peer in peers:
            peer.send(left)
        for peer in peers:
            if peer.proc.wait(timeout=60):
                raise RuntimeError(f"{peer.host} failed at shutdown")
        print(host_a, host_b, "same resolution; both peers closed", flush=True)
    finally:
        for peer in peers:
            peer.close()


if __name__ == "__main__":
    chosen = set(sys.argv[5:])
    if len(sys.argv) < 5 or chosen - {"projects", "owner-dials"}:
        sys.exit(USAGE_TEXT)
    run(*sys.argv[1:5], "projects" if "projects" in chosen else "domain", "owner-dials" in chosen)
