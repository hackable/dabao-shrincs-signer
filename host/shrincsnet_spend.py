#!/usr/bin/env python3
"""SHRINCSnet demo: lock coins to a Dabao SHRINCS key and spend them with a signature made on the board.

Hashcover OP_CHECKSHRINCS (0xd2) in a tapscript leaf (0xc0), inside a P2MR (BIP 360) output:
  leaf script = PUSH48 <SHRINCS pubkey> OP_CHECKSHRINCS
  signature message = TapSighash(0x00 || SigMsg(hash_type=0, ext_flag=1) || ext), key_version 0x03
  the board signs it with SHRINCS (BIP 363) and ctx "bitcoin/tapscript"; witness = [sig, script, c1]

Subcommands:
  address <pubkey>                         P2MR address for a SHRINCS public key
  fund <address>                           claim test coins from the SHRINCSnet faucet (proof of work)
  utxos <address>                          list coins at an address
  spend --to <address> [--port P] [--feerate 2] [--broadcast]
                                           spend the active board key's coins to <address>

The secret key never leaves the board. Only public data goes to the faucet and explorer.
Transaction maths: Bitcoin Core's functional-test framework (vendor/test_framework, MIT).
Signature check before broadcast: the unmodified SHRINCS reference (shrincs_ref.py).
"""
import argparse
import hashlib
import itertools
import json
import os
import select
import sys
import termios
import time
import tty
import urllib.error
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "vendor"))
sys.path.insert(0, HERE)

from test_framework.messages import COutPoint, CTransaction, CTxIn, CTxInWitness, CTxOut  # noqa: E402
from test_framework.p2mr import p2mr_construct, p2mr_control_block, p2mr_sighash  # noqa: E402
from test_framework.script import CScript  # noqa: E402
from test_framework.segwit_addr import decode_segwit_address, encode_segwit_address  # noqa: E402
import shrincs_ref  # noqa: E402

EXPLORER = "https://mempool.shrincsnet.com/api"
FAUCET = "https://faucet.shrincsnet.com"
HRP = "tb"
LEAF_VERSION_TAPSCRIPT = 0xC0
OP_CHECKSHRINCS = 0xD2
KEY_VERSION_SHRINCS = 0x03
CTX = b"bitcoin/tapscript"
USER_AGENT = "dabao-shrincs-demo/0.1"


# ---------- P2MR ----------

def leaf_script(pubkey: bytes) -> CScript:
    assert len(pubkey) == 48
    return CScript(bytes([48]) + pubkey + bytes([OP_CHECKSHRINCS]))


def p2mr_for(pubkey: bytes):
    return p2mr_construct([("shrincs", leaf_script(pubkey), LEAF_VERSION_TAPSCRIPT)])


def address_for(pubkey: bytes) -> str:
    return encode_segwit_address(HRP, 2, p2mr_for(pubkey).merkle_root)


def spk_for_address(address: str) -> bytes:
    ver, prog = decode_segwit_address(HRP, address)
    if ver is None:
        raise SystemExit(f"not a {HRP} address: {address}")
    return bytes([0x50 + ver if ver else 0, len(prog)]) + bytes(prog)


# ---------- HTTP ----------

def http(url, body=None, raw=False):
    data = None
    headers = {"User-Agent": USER_AGENT}
    if body is not None:
        data = body.encode() if raw else json.dumps(body).encode()
        headers["Content-Type"] = "text/plain" if raw else "application/json"
    req = urllib.request.Request(url, data=data, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            text = r.read().decode()
    except urllib.error.HTTPError as e:
        raise SystemExit(f"HTTP {e.code} from {url}: {e.read().decode(errors='replace')}")
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        return text


def utxos(address):
    return http(f"{EXPLORER}/address/{address}/utxo")


def faucet_claim(address):
    ch = http(f"{FAUCET}/api/challenge")
    bits = int(ch["bits"])
    for n in itertools.count():
        h = int.from_bytes(hashlib.sha256(f"{ch['challenge']}:{n}".encode()).digest(), "big")
        if h >> (256 - bits) == 0:
            nonce = str(n)
            break
    return http(f"{FAUCET}/api/claim", {"address": address, "challenge": ch["challenge"], "nonce": nonce})


# ---------- the board ----------

def board(port, cmd, timeout=60):
    """Sends one console command; returns the reply (ends at the second `[console]` prompt)."""
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    try:
        tty.setraw(fd)
        attrs = termios.tcgetattr(fd)
        attrs[3] &= ~termios.ECHO
        termios.tcsetattr(fd, termios.TCSANOW, attrs)
        end = time.time() + 0.2
        while time.time() < end:  # drain
            if select.select([fd], [], [], 0.05)[0]:
                os.read(fd, 4096)
        os.write(fd, (cmd + "\r\n").encode())
        out = b""
        end = time.time() + timeout
        while time.time() < end and out.count(b"[console]") < 2:
            if select.select([fd], [], [], 0.1)[0]:
                out += os.read(fd, 4096)
        settle = time.time() + 0.1
        while time.time() < settle:
            if select.select([fd], [], [], 0.05)[0]:
                out += os.read(fd, 4096)
        return out.decode(errors="replace")
    finally:
        os.close(fd)


def board_pubkey(port):
    out = board(port, "shrincs status", 60)
    for line in out.splitlines():
        if "SHRINCS PUBKEY " in line:
            return bytes.fromhex(line.split("SHRINCS PUBKEY ")[1].strip()[:96]), out
    raise SystemExit("the board has no key: " + out)


def board_sign(port, msg: bytes):
    out = board(port, f"shrincs sign {msg.hex()}", 120)
    if "SHRINCS ERROR" in out:
        raise SystemExit("board refused: " + out)
    n = None
    parts = {}
    for line in out.splitlines():
        if "SHRINCS SIGLEN " in line:
            n = int(line.split("SHRINCS SIGLEN ")[1].split()[0])
        elif "SHRINCS SIG " in line:
            i, h = line.split("SHRINCS SIG ")[1].split()[:2]
            parts[int(i)] = "".join(c for c in h if c in "0123456789abcdef")
    sig = bytes.fromhex("".join(parts[i] for i in sorted(parts)))
    if n is None or len(sig) != n:
        raise SystemExit(f"signature incomplete ({len(sig)} of {n} bytes)")
    info = next((l.strip() for l in out.splitlines() if "stateful leaf" in l), "")
    return sig, info


def find_port():
    for name in sorted(os.listdir("/dev")):
        if name.startswith("cu.usbmodem"):
            return "/dev/" + name
    raise SystemExit("no Dabao serial port found")


# ---------- commands ----------

def cmd_spend(a):
    port = a.port or find_port()
    pubkey, _ = board_pubkey(port)
    p2mr = p2mr_for(pubkey)
    leaf = p2mr.leaves["shrincs"]
    from_addr = address_for(pubkey)
    coins = [u for u in utxos(from_addr) if u["value"] > 2000]
    if not coins:
        raise SystemExit(f"no coins at {from_addr} yet")
    u = max(coins, key=lambda c: (c["status"].get("confirmed", False), c["value"]))
    print(f"spending {u['value']} sat from {from_addr} ({u['txid']}:{u['vout']}, confirmed={u['status'].get('confirmed')})")

    tx = CTransaction()
    tx.version = 2
    tx.vin = [CTxIn(COutPoint(int(u["txid"], 16), u["vout"]), nSequence=0xFFFFFFFD)]
    spent = [CTxOut(u["value"], bytes(p2mr.scriptPubKey))]
    to_spk = spk_for_address(a.to)
    # Size estimate: witness = [sig (up to 1031 B for this tree), 50-byte script, 1-byte control block].
    est_vsize = 94 + 1 + (3 + 1031 + 1 + 50 + 1 + 1 + 2) // 4 + 1
    fee = int(est_vsize * a.feerate) + 1
    tx.vout = [CTxOut(u["value"] - fee, to_spk)]
    tx.wit.vtxinwit = [CTxInWitness()]

    sighash = p2mr_sighash(tx, spent, 0x00, 0, leaf, key_version=KEY_VERSION_SHRINCS)
    print(f"signature hash (key_version 0x03, SIGHASH_DEFAULT): {sighash.hex()}")
    print("signing on the Dabao (counter is advanced before signing)...")
    sig, info = board_sign(port, sighash)
    print(f"board: {info}")
    ok = shrincs_ref.shrincs_verify(sighash, sig, CTX, pubkey)
    print(f"reference shrincs_verify: {'VALID' if ok else 'INVALID'}")
    if not ok:
        raise SystemExit("refusing to broadcast an invalid signature")

    tx.wit.vtxinwit[0].scriptWitness.stack = [sig, bytes(leaf.script), p2mr_control_block(leaf)]
    raw = tx.serialize_with_witness().hex()
    txid = tx.txid_hex if isinstance(tx.txid_hex, str) else tx.txid_hex()
    print(f"txid {txid}, {len(raw) // 2} bytes, vsize {tx.get_vsize()}, fee {fee} sat")
    out_path = os.path.join(HERE, "..", "evidence", f"shrincsnet_tx_{txid[:16]}.hex")
    with open(out_path, "w") as f:
        f.write(raw + "\n")
    if a.broadcast:
        res = http(f"{EXPLORER}/tx", raw, raw=True)
        print(f"broadcast: {res}")
        print(f"explorer: https://mempool.shrincsnet.com/tx/{txid}")
    else:
        print("not broadcast (pass --broadcast)")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("address"); s.add_argument("pubkey")
    s = sub.add_parser("fund"); s.add_argument("address")
    s = sub.add_parser("utxos"); s.add_argument("address")
    s = sub.add_parser("spend"); s.add_argument("--to", required=True); s.add_argument("--port")
    s.add_argument("--feerate", type=float, default=2.0); s.add_argument("--broadcast", action="store_true")
    a = ap.parse_args()
    if a.cmd == "address":
        print(address_for(bytes.fromhex(a.pubkey)))
    elif a.cmd == "fund":
        print(json.dumps(faucet_claim(a.address), indent=2))
    elif a.cmd == "utxos":
        print(json.dumps(utxos(a.address), indent=2))
    elif a.cmd == "spend":
        cmd_spend(a)


if __name__ == "__main__":
    main()
