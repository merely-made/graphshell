"""Build and run the same ephemeral E3 corpus on all four P6 paths."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

import psutil

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
P7 = HERE.parent / "guest-runtime-p7"
TARGET = Path(os.environ["CARGO_TARGET_DIR"]).resolve() / "release"
HOST = ROOT / "host" / "Cargo.toml"
SUFFIX = ".exe" if os.name == "nt" else ""


def check(condition, message):
    if not condition:
        raise ValueError(message)


def cargo(manifest, *args, command="build"):
    cmd = ["cargo", command, "--manifest-path", manifest, "--release",
           "--message-format=json", *args]
    result = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, encoding="utf-8")
    binaries = []
    for line in result.stdout.splitlines():
        obj = json.loads(line)
        if obj.get("executable"):
            binaries.append(Path(obj["executable"]))
        if obj.get("reason") == "compiler-message" and obj["message"]["level"] == "error":
            print(obj["message"]["rendered"])
    result.check_returncode()
    return binaries


def run(label, *args, env=None, timeout=None):
    # The output is text only. Sample the largest observed process RSS, not
    # a sum over children (shared pages would count more than once).
    start = time.monotonic()
    peak = 0
    with tempfile.TemporaryFile() as log:
        with subprocess.Popen(args, cwd=ROOT, env=env, stdout=log,
                              stderr=subprocess.STDOUT) as child:
            proc = psutil.Process(child.pid)
            while child.poll() is None:
                if timeout and time.monotonic() - start > timeout:
                    child.kill()
                    raise TimeoutError(f"{label} exceeded {timeout} seconds")
                try:
                    for p in [proc, *proc.children(recursive=True)]:
                        peak = max(peak, p.memory_info().rss)
                except (psutil.NoSuchProcess, psutil.AccessDenied):
                    pass
                time.sleep(0.05)
        log.seek(0)
        text = log.read().decode("utf-8", errors="replace").replace("\r\n", "\n")
    print(text.strip(), flush=True)
    print(f"{label} seconds={time.monotonic()-start:.3f} max_sampled_process_rss={peak}", flush=True)
    check(child.returncode == 0, f"{label} exited {child.returncode}")
    return text


def verify(rows, size, digest):
    rows = [json.loads(row)["report"] for row in rows.splitlines() if row.startswith("{")]
    expected = ["late refusal", "published", "published", "published", "digest", "revoked", "cancelled"]
    check([r["outcome"] for r in rows] == expected, "missing case or unexpected outcome")
    check([r["eager"] for r in rows if r["outcome"] == "published"] == [True, True, False],
          "missing cold, warm or incremental decode")
    for row in rows:
        published = digest if row["outcome"] == "published" else None
        staged = row["progress"] if row["outcome"] == "cancelled" else size
        check(row["published"] == published, "publication mismatch")
        check(row["bytes"] == row["reserved"] == size and row["privateStage"] == 0, "immutable source budget")
        check(0 < row["progress"] <= row["chunk"] <= 16384, "no progress while paused")
        check(row["staged"] == staged, "early exit at wrong point")
        check(0 < row["fuel"] < 2_000_000_000, "fuel budget")
        check(0 < row["guestPeak"] <= 8 * 1024**2, "guest memory")
    return [{k: v for k, v in r.items() if k not in {"hostMemory", "beforeVerify", "hostAllocations"}} for r in rows]


def outcomes(rows):
    # Native code and Pulley meter differently. Compare all externally
    # visible results and guest memory; report fuel on each backend.
    return [{k: v for k, v in row.items() if k != "fuel"} for row in rows]


def verify_admission(log):
    cases = {"Valid", "Revoked", "Refused", "Corrupt"}
    expected = {
        ("Plain", "false"): cases,
        ("Yamux", "false"): cases | {"Cancel"},
        ("Yamux", "true"): cases | {"Cancel", "WrongSession"},
    }
    found = re.findall(r"^E3 (\w+) relay=(\w+) (\w+) passed$", log, re.MULTILINE)
    required = [(mode, relay, case) for (mode, relay), tests in expected.items() for case in tests]
    check("1 passed" in log and sorted(found) == sorted(required), "incomplete native/relay run")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--browser", required=True)
    parser.add_argument("--playwright-root", type=Path)
    parser.add_argument("--deadline", type=int, default=300)
    parser.add_argument("--nodes", type=int, nargs="+", default=[1000, 10000, 100000])
    opts = parser.parse_args()
    check(opts.deadline > 0 and min(opts.nodes) > 0, "positive deadline and node counts required")
    out = opts.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    for project, args in [
        ("transfer-guest", ["--target", "wasm32-wasip2"]),
        ("wasm-host", ["--target", "wasm32-unknown-unknown"]),
        ("tool", []),
    ]:
        cargo(P7 / project / "Cargo.toml", *args)
    package = ["-p", "service-carrier-qualification"]
    cargo(HOST, *package, "--features", "large-graph", "--example", "e3-keyframe")
    (admission,) = cargo(HOST, *package, "--features", "wrpc", "--test", "admission",
                         "--no-run", command="test")
    tool = TARGET / ("guest-runtime-p7-tool" + SUFFIX)
    receiver = TARGET.parent / "wasm32-wasip2/release/p6_transfer_guest.wasm"
    host = TARGET.parent / "wasm32-unknown-unknown/release/guest_runtime_p7_wasm_host.wasm"
    builder = TARGET / "examples" / ("e3-keyframe" + SUFFIX)
    peaks = set()
    with tempfile.TemporaryDirectory(prefix="p6-", dir=out) as scratch:
        guest = Path(scratch) / "receiver.wasm"
        guest.write_bytes(receiver.read_bytes())
        print("receiver SHA-256", hashlib.sha256(guest.read_bytes()).hexdigest())
        compiled = Path(scratch) / "receiver.cwasm"
        run("precompile", tool, "precompile", "transfer", guest, compiled, "pulley32")
        for n in opts.nodes:
            path = Path(scratch) / f"{n}.cbor"
            produced = run("producer", builder, str(n), path)
            digest = re.search(r"blake3=([0-9a-f]{64})", produced)[1]
            size = path.stat().st_size
            check(size > 16384, "workload must span multiple chunks")
            if n >= 10000:
                check(size > 1024**2, "large graph did not cross the inline boundary")
            env = dict(os.environ, P6_KEYFRAME=str(path), P6_DIGEST=digest,
                       P6_DEADLINE_SECS=str(opts.deadline))
            native = run("admission", admission, "--ignored", "--exact",
                         "large::e3_admitted_keyframe", "--nocapture", env=env)
            verify_admission(native)
            controls = {}
            for engine in ("compiler", "pulley64"):
                rows = run(engine, tool, "transfer", guest, path, str(n), engine,
                           timeout=opts.deadline)
                controls[engine] = verify(rows, size, digest)
            rows = run("page", "node", HERE / "browser.mjs", opts.playwright_root or out,
                       opts.browser, path, compiled, host, str(n), str(opts.deadline))
            page = verify(rows, size, digest)
            check(page == controls["pulley64"], "Pulley transcripts differ")
            check(outcomes(page) == outcomes(controls["compiler"]),
                  "compiled guest differs from interpreted guest")
            if n == max(opts.nodes):
                cold = run("incremental-page", "node", HERE / "browser.mjs",
                           opts.playwright_root or out, opts.browser, path, compiled,
                           host, str(n), str(opts.deadline), "incremental")
                cold = [json.loads(line)["report"] for line in cold.splitlines()
                        if line.startswith("{")]
                for row in cold:
                    for k in ("hostMemory", "beforeVerify", "hostAllocations"):
                        row.pop(k, None)
                check(cold == [page[0], page[3]], "cold incremental transcript differs")
            peaks.update(row["guestPeak"] for row in page)
            print(f"VERIFIED nodes={n} bytes={size} digest={digest}", flush=True)
            path.unlink()
    print("guest linear memory peaks:", sorted(peaks))


if __name__ == "__main__":
    main()
