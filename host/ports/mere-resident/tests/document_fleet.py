# Copyright 2026 Mark Alan Boykin
# SPDX-License-Identifier: MPL-2.0
"""Operate the two-machine Graphshell review fixture without sharing review records."""

import argparse
import json
import os
from pathlib import Path, PurePosixPath
from ipaddress import IPv4Address
from queue import Empty, Queue
import secrets
import shlex
import shutil
import subprocess
import threading
from uuid import uuid4

TEST = "sync::document_review::tests::fleet::paired_review_physical_peer"
PREFIX = "REVIEW-FLEET "
ARGS = [TEST, "--ignored", "--exact", "--nocapture"]


class PairSide:
    def __init__(self, label, command, environment=None):
        self.label = label
        self.queue = Queue()
        self.proc = subprocess.Popen(
            command, env=environment, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace",
            bufsize=1, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
        self.tail = []
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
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

    def receive(self, label, timeout=85):
        try:
            got, body = self.queue.get(timeout=timeout)
        except Empty as error:
            raise RuntimeError(f"{self.label}: waiting for {label}\n" + "\n".join(self.tail)) from error
        if got != label:
            raise RuntimeError(f"{self.label}: expected {label}, got {got}\n" + "\n".join(self.tail))
        print(f"{self.label}: {label}", flush=True)
        return body

    def exit(self):
        code = self.proc.wait(timeout=30)
        assert code == 0, "\n".join(self.tail)

    def stop(self):
        if self.proc.poll() is None:
            self.proc.stdin.close()
            try:
                self.proc.wait(timeout=6)
            except subprocess.TimeoutExpired:
                self.proc.terminate()
                try:
                    self.proc.wait(timeout=6)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait(timeout=6)


def ssh(args, arguments):
    return ["ssh", "-T", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
            "-o", "ConnectTimeout=8", args.host, arguments]


def fresh_key():
    return list(secrets.token_bytes(32))


def run(args):
    graph = fresh_key()
    persona = fresh_key()
    reader_key = fresh_key()
    owner_key = fresh_key()
    stamp = uuid4().hex
    evidence = args.scratch.resolve(strict=True)
    local_root = evidence / ("reader-" + stamp)
    remote_root = str(args.remote_scratch / ("owner-" + stamp))
    remote_parent = remote_root.rsplit("/", 1)[0]
    subprocess.run(ssh(args, "mkdir -p -- " + shlex.quote(remote_parent)), check=True, timeout=15)
    sides = []

    def local(role):
        env = dict(os.environ, MERE_REVIEW_FLEET_ROOT=str(local_root),
                   MERE_REVIEW_FLEET_BIND=args.local_bind, MERE_REVIEW_FLEET_ROLE=role,
                   MERE_REVIEW_FLEET_PEER=args.remote_bind)
        side = PairSide(f"local {role}", [str(args.local_exe.resolve()), *ARGS], env)
        sides.append(side)
        side.send(dict(graph=graph, persona_seed=persona, wallet_key=reader_key))
        return side

    try:
        cmd = [
            "timeout", "--kill-after=5s", "240s", "env", "MERE_REVIEW_FLEET_ROLE=owner",
            "MERE_REVIEW_FLEET_ROOT=" + remote_root, "MERE_REVIEW_FLEET_BIND=" + args.remote_bind,
            "MERE_REVIEW_FLEET_PEER=" + args.local_bind,
            args.remote_exe, *ARGS,
        ]
        owner = PairSide("remote owner", ssh(args, "umask 077; exec " + shlex.join(cmd)))
        sides.append(owner)
        owner.send(dict(graph=graph, persona_seed=persona, wallet_key=owner_key))
        reader = local("reader")
        owner.receive("persona")
        owner.send(reader.receive("persona"))
        reader.send(owner.receive("listing"))
        owner_node = owner.receive("node")
        reader.send(owner.receive("ticket"))
        reader_node = reader.receive("node")
        assert reader_node != owner_node
        owner.send(reader_node)
        reader.send(owner_node)
        owner_path = owner.receive("keyed")
        reader_path = reader.receive("keyed")
        print(f"Live direct path: remote to {owner_path}; local to {reader_path}", flush=True)
        owner.receive("held")
        reader.receive("decided")
        reader.receive("non-owner-refused")
        owner.send("acknowledge")
        expected = owner.receive("acknowledged")
        assert reader.receive("read-receipt") == expected
        reader.receive("closed")
        reader.exit()
        owner.send("close")
        owner.receive("closed")
        owner.exit()
        assert owner.proc.poll() == 0 and reader.proc.poll() == 0
        print("Both original processes exited before starting the offline reader.", flush=True)
        reopened = local("reopen")
        assert reopened.receive("reopened-offline") == expected
        reopened.receive("closed")
        reopened.exit()
        print(f"Receipt operation: {expected}", flush=True)
    finally:
        for side in reversed(sides):
            side.stop()
        if local_root.exists() and local_root.resolve().parent == evidence:
            shutil.rmtree(local_root)
        cleanup = "import pathlib,shutil,sys; p=pathlib.Path(sys.argv[1]); " + (
            "assert p.resolve().parent == pathlib.Path(sys.argv[2]).resolve() "
            "and p.name.startswith('owner-'); "
            "shutil.rmtree(p) if p.exists() else None"
        )
        subprocess.run(ssh(args, shlex.join(["python3", "-c", cleanup, remote_root, remote_parent])),
                       check=True, timeout=15)

def collection(args):
    """Send the browser's returned public rows, never through the SSH controller."""
    test = "sync::document_review::tests::fleet::collection::portable_collection_peer"
    flags = [test, "--ignored", "--exact", "--nocapture"]
    path = str(args.remote_scratch / ("public-" + uuid4().hex))
    fixture = args.collection.resolve(strict=True)
    if fixture.stat().st_size > 128 * 1024:
        raise ValueError("wrong collection fixture size")
    expected = json.loads(fixture.read_bytes())[0]
    subprocess.run(ssh(args, "mkdir -p -- " + shlex.quote(str(args.remote_scratch))),
                   check=True, timeout=15)
    sides = []

    def start(role):
        cmd = ["timeout", "150s", "env", "MERE_REVIEW_FLEET_ROLE=" + role,
               "MERE_REVIEW_FLEET_BIND=" + args.remote_bind,
               "MERE_REVIEW_FLEET_PEER=" + args.local_bind,
               "MERE_REVIEW_FLEET_ROOT=" + path, args.remote_exe, *flags]
        side = PairSide(role, ssh(args, "umask 077; exec " + shlex.join(cmd)))
        sides.append(side)
        return side

    try:
        reader = start("receive")
        sender = PairSide("sender", [str(args.local_exe.resolve()), *flags],
                          dict(os.environ, MERE_REVIEW_FLEET_ROLE="send",
                               MERE_REVIEW_FLEET_BIND=args.local_bind,
                               MERE_REVIEW_FLEET_PEER=args.remote_bind,
                               MERE_REVIEW_FLEET_ROOT=str(fixture)))
        sides.append(sender)
        first, second = sender.receive("ticket"), reader.receive("ticket")
        reader.send(first)
        sender.send(second)
        digest = sender.receive("digest")
        reader.send(digest)
        root = reader.receive("verified")
        assert root == expected
        assert sender.receive("delivered") == digest
        sender.exit()
        reader.send("stop")
        reader.exit()
        reopened = start("reopen")
        reopened.send(root)
        assert reopened.receive("verified") == root
        reopened.exit()
        print("Direct public collection reopened offline:", digest, path)
    finally:
        for side in sides:
            side.stop()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--host", required=True, help="known Linux SSH host")
    parser.add_argument("--scratch", type=Path, required=True, help="existing local test directory")
    parser.add_argument("--remote-scratch", type=PurePosixPath, required=True)
    parser.add_argument("--local-exe", type=Path, required=True)
    parser.add_argument("--remote-exe", required=True)
    parser.add_argument("--local-bind", required=True)
    parser.add_argument("--remote-bind", required=True)
    parser.add_argument("--collection", type=Path, help="instead send the reviewed public test fixture")
    args = parser.parse_args()
    if not __debug__:
        parser.error("assertions are required")
    if not args.host or args.host.startswith("-") or not args.remote_scratch.is_absolute():
        parser.error("specify a host and an absolute remote test directory")
    if IPv4Address(args.local_bind) == IPv4Address(args.remote_bind):
        parser.error("two different LAN addresses are required")
    if args.collection:
        collection(args)
    else:
        run(args)


if __name__ == "__main__":
    main()
