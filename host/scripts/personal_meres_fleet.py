"""Run the resident's personal Mere acceptance test on two physical machines.

Build the mere-resident library tests with test-fixtures on each host or copy
the same test executable to the compatible peer. Set the two private IPv4
addresses explicitly. Both host names and endpoint addresses are checked.
Requires a known SSH host key. Never supply an existing persona: enrollment
material is generated afresh in memory and sent only over the child pipes
and SSH. The controller does not transfer home records, files, edits or links.
"""
import argparse
import base64
import ipaddress
import json
import os
import queue
import secrets
import shlex
import socket
import subprocess
import threading
import time
from contextlib import ExitStack

TEST = "sync::domain_graph::tests::lines::home::fleet::physical_personal_meres"
ARGS = ["--ignored", "--nocapture", "--exact", TEST]
TAG = "HISTORY-FLEET "


def address(value):
    ip = ipaddress.IPv4Address(value)
    if not any(ip in ipaddress.ip_network(cidr) for cidr in
               ("10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16")):
        raise ValueError("provide the private IP of the physical network interface")
    return str(ip)


def remote(host, exe, variables, windows, args):
    ssh = ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
           "-o", "ConnectTimeout=10", "--", host]
    if windows:
        command = "$ErrorActionPreference='Stop';" + "".join(
            f"$env:{k}='{v}';" for k, v in variables.items())
        command += "& '" + exe.replace("'", "''") + "' " + " ".join(args)
        command += ";exit $LASTEXITCODE"
        encoded = base64.b64encode(command.encode("utf-16le")).decode("ascii")
        return ssh + ["powershell.exe -NoProfile -NonInteractive -OutputFormat Text -EncodedCommand " + encoded]
    return ssh + [shlex.join(["env", *(f"{k}={v}" for k, v in variables.items()), exe, *args])]


class Peer:
    def __init__(self, host, exe, bind, peer, role, windows, *, args=ARGS, tag=TAG, prefix="MERE_HISTORY_FLEET", desktop=None):
        self.tag = tag
        self.role = role
        self.output = queue.Queue()
        variables = {prefix + "_BIND": bind, prefix + "_PEER": peer, prefix + "_ROLE": role}
        if desktop:
            if windows or not host:
                raise ValueError("a desktop environment is only valid on the Unix peer")
            variables.update(desktop)
        if host:
            cmd, env = remote(host, exe, variables, windows, args), None
        else:
            cmd, env = [exe, *args], {**os.environ, **variables}
        self.proc = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, text=True, encoding="utf-8")
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.proc.stdout:
            if self.tag in line:
                self.output.put(line.partition(self.tag)[2].strip())
        self.output.put(None)

    def expect(self, stage):
        try:
            line = self.output.get(timeout=120)
        except queue.Empty as exc:
            raise TimeoutError(f"{self.role}: timeout waiting for {stage}") from exc
        if not line or not line.startswith(stage + " "):
            raise RuntimeError(f"{self.role}: expected {stage}")
        return json.loads(line.partition(" ")[2])

    def send(self, value):
        self.proc.stdin.write(json.dumps(value) + "\n")
        self.proc.stdin.flush()

    def close(self):
        try:
            self.proc.stdin.close()
        except (BrokenPipeError, OSError):
            pass
        try:
            self.proc.wait(timeout=12)
        except subprocess.TimeoutExpired:
            self.proc.terminate()
            self.proc.wait(timeout=10)


def verify(args):
    if args.bind == args.peer:
        raise ValueError("use two different machines")
    with ExitStack() as resources:
        hosts = [(None, args.local_binary, args.bind, args.peer),
                 (args.host, args.remote_binary, args.peer, args.bind)]
        if args.reverse:
            hosts.reverse()
        peers = []
        roles = ("origin-reader", "sibling-writer") if args.publish_from_sibling else ("origin", "sibling")
        for spec, role in zip(hosts, roles):
            peer = Peer(*spec, role, args.windows)
            resources.callback(peer.close)
            peers.append(peer)
        left, right = peers
        identity = list(secrets.token_bytes(32))
        for peer in peers:
            peer.send(identity)
        for label, source, target in (("wallet", left, right), ("persona", right, left),
                                      ("listing", left, right), ("ticket", left, right)):
            frame = source.expect(label)
            if label == ("listing" if args.reverse else "persona") and args.enrollment_wait:
                # Give the issuing clock time to pass the most recent
                # signed device document. Never alter clocks or signatures.
                time.sleep(args.enrollment_wait)
            target.send(frame)
        nodes = [peer.expect("node") for peer in peers]
        if nodes[0] == nodes[1]:
            raise RuntimeError("same device twice")
        for peer, node in zip(peers, reversed(nodes)):
            peer.send(node)
        for peer, spec in zip(peers, hosts):
            if peer.expect("keyed") != spec[3]:
                raise RuntimeError("unexpected peer path")
        print(socket.gethostname(), args.host, "separate listed devices, keyed direct LAN paths", flush=True)
        print("Original on", hosts[int(args.publish_from_sibling)][0] or socket.gethostname(), flush=True)
        for stage in ("prepared", "verified-file", "restricted", "return-edit", "detached",
                      "offline-choices", "file-after-restart", "narrow-after-restart", "revoked"):
            if stage == "restricted" and left.expect("reference") != right.expect("reference"):
                raise RuntimeError("owner references differ across devices")
            for peer in peers:
                peer.expect(stage)
            for peer in peers:
                peer.send(stage)
            print("both:", stage, flush=True)
        for peer in peers:
            peer.expect("closed")
            if peer.proc.wait(timeout=40):
                raise RuntimeError(f"{peer.role}: unclean shutdown")
        print("both: closed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host", help="SSH destination")
    parser.add_argument("bind", type=address)
    parser.add_argument("peer", type=address)
    parser.add_argument("local_binary")
    parser.add_argument("remote_binary")
    parser.add_argument("--windows", action="store_true", help="Windows peer with PowerShell")
    parser.add_argument("--enrollment-wait", type=int, choices=range(91), default=0, metavar="SECONDS",
                        help="time for the origin clock to catch up with the peer document")
    parser.add_argument("--publish-from-sibling", action="store_true",
                        help="publish from the second device on the same connection")
    parser.add_argument("--reverse", action="store_true", help="let the local machine dial")
    verify(parser.parse_args())
