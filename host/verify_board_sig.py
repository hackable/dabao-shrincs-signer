#!/usr/bin/env python3
"""Verify a signature printed by the Dabao `shrincs` command with the official SHRINCS reference.

Usage:
  verify_board_sig.py <console capture file> <message hex> [ctx]
  verify_board_sig.py --hex <pubkey hex> <message hex> <signature hex> [ctx]
ctx defaults to "bitcoin/tapscript"; pass "none" for the empty context.

The capture must contain a `SHRINCS PUBKEY <hex>` line (run `shrincs status`) and the
`SHRINCS SIGLEN n` / `SHRINCS SIG <i> <hex>` lines that `shrincs sign` prints.
Verification uses host/shrincs_ref.py, the unmodified reference, not the Rust code on the board.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import shrincs_ref as S


def parse_capture(text):
    pk = re.findall(r"SHRINCS PUBKEY ([0-9a-f]{96})", text)
    siglen = re.findall(r"SHRINCS SIGLEN (\d+)", text)
    chunks = {}
    for i, h in re.findall(r"SHRINCS SIG (\d+) ([0-9a-f]+)", text):
        chunks[int(i)] = h
    if not pk or not siglen or not chunks:
        sys.exit("capture is missing the PUBKEY, SIGLEN or SIG lines")
    n = int(siglen[-1])
    sig = bytes.fromhex("".join(chunks[i] for i in sorted(chunks)))
    if sorted(chunks) != list(range(len(chunks))) or len(sig) != n:
        sys.exit(f"signature incomplete: got {len(sig)} of {n} bytes from lines {sorted(chunks)}")
    return bytes.fromhex(pk[-1]), sig


def ctx_arg(a):
    return b"" if a == "none" else a.encode()


if sys.argv[1] == "--hex":
    pk, msg, sig = (bytes.fromhex(a) for a in sys.argv[2:5])
    ctx = ctx_arg(sys.argv[5]) if len(sys.argv) > 5 else b"bitcoin/tapscript"
else:
    pk, sig = parse_capture(open(sys.argv[1], encoding="utf-8", errors="replace").read())
    msg = bytes.fromhex(sys.argv[2])
    ctx = ctx_arg(sys.argv[3]) if len(sys.argv) > 3 else b"bitcoin/tapscript"

ok = S.shrincs_verify(msg, sig, ctx, pk)
kind = "stateless" if sig[0] == 255 else f"stateful (leaf depth {255 - sig[0]})"
print(f"pubkey {pk.hex()[:16]}..., {len(sig)}-byte {kind} signature, ctx {ctx!r}: "
      f"{'VALID' if ok else 'INVALID'} under the reference shrincs_verify")
sys.exit(0 if ok else 1)
