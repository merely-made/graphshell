"""Two physical Co-op viewers over direct LAN. Run with two graphshell-host
coop_viewers test executables built with coop,test-signer. Only contacts, invitations, endpoint tickets
and stage barriers travel on the control channel. Check the live path on
both peers; never inject the other party's position or edits from SSH.
"""
import argparse
import socket
from contextlib import ExitStack

from personal_meres_fleet import Peer, address


def verify(args):
    if args.bind == args.peer:
        raise ValueError("use different machines")
    left = (None, args.local_binary, args.bind, args.peer)
    right = (args.host, args.remote_binary, args.peer, args.bind)
    if args.reverse:
        left, right = right, left
    with ExitStack() as stack:
        def start(spec, role):
            desktop = {}
            if spec[0]:
                if args.wayland:
                    desktop.update(XDG_RUNTIME_DIR=args.wayland[0], WAYLAND_DISPLAY=args.wayland[1])
                if args.vulkan_icd:
                    desktop.update(VK_DRIVER_FILES=args.vulkan_icd)
                if args.software_gl:
                    desktop.update(LIBGL_ALWAYS_SOFTWARE="true", GALLIUM_DRIVER="llvmpipe")
                if args.remote_capture:
                    desktop.update(COOP_FLEET_CAPTURE=args.remote_capture)
            p = Peer(*spec, role, args.windows,
                     args=["--live"], desktop=desktop,
                     tag="COOP-FLEET ", prefix="COOP_FLEET")
            stack.callback(p.close)
            return p
        owner = start(left, "owner")
        guest = start(right, "guest")
        owner.send(guest.expect("contact"))
        guest.send(owner.expect("invite"))
        print(socket.gethostname(), args.host, "invited items", flush=True)
        for stage in ("scoped", "hidden", "private", "cursor", "following", "selection",
                      "suggestion", "confirmed", "withdrawn", "reconnected",
                      "pending", "restarted", "retired", "revoked", "whole"):
            if stage == "restarted":
                guest.send(owner.expect("resumed"))
            if stage == "whole":
                guest.send(owner.expect("session"))
            for p, spec in ((owner, left), (guest, right)):
                if p.expect(stage) != spec[3]:
                    raise RuntimeError(f"{p.role}: unexpected path at {stage}")
            for p in (owner, guest):
                p.send(stage)
            print("both:", stage, flush=True)
        for p in (owner, guest):
            p.expect("closed")
            if p.proc.wait(timeout=45):
                raise RuntimeError(f"{p.role} failed after close")
        print("both: closed", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host")
    parser.add_argument("bind", type=address)
    parser.add_argument("peer", type=address)
    parser.add_argument("local_binary")
    parser.add_argument("remote_binary")
    parser.add_argument("--windows", action="store_true")
    parser.add_argument("--reverse", action="store_true", help="host on the SSH peer")
    parser.add_argument("--wayland", nargs=2, metavar=("RUNTIME_DIR", "DISPLAY"),
                        help="open the remote viewer in the designated Wayland session")
    parser.add_argument("--vulkan-icd", help="optional Vulkan driver manifest for the Unix viewer only")
    parser.add_argument("--software-gl", action="store_true", help="use Mesa software GL for the Unix viewer only")
    parser.add_argument("--remote-capture", help="new PNG path on the Unix peer")
    verify(parser.parse_args())
