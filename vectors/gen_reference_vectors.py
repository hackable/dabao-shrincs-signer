# Generate SHRINCS vectors for our exact use case with the official reference (v0.2.0).
import sys, time, hashlib
sys.path.insert(0, sys.argv[1])
import shrincs_ref as S
seed = hashlib.sha256(b"dabao-shrincs test seed - NOT A REAL KEY").digest() + bytes(range(16))
structure = bytes([0, 31])                       # unbalanced, depth 31 -> 32 stateful signatures
t = time.time(); r = S.shrincs_keygen(seed, structure)
sk, pk = r if isinstance(r, tuple) else r.value
print(f"# keygen {time.time()-t:.1f}s", file=sys.stderr)
print("seed,structure,seckey,pubkey")
print(f"{seed.hex()},{structure.hex()},{sk.hex()},{pk.hex()}")
msg = hashlib.sha256(b"example sighash").digest()   # stands in for a 32-byte TapSighash
ctx = b"bitcoin/tapscript"
rows = []
for ctr in (0, 1, 30, 31):
    t = time.time(); sig = S.shrincs_sign(msg, ctx, sk, ctr, None)
    sig = sig if isinstance(sig, (bytes, bytearray)) else sig.value
    assert S.shrincs_verify(msg, sig, ctx, pk)
    print(f"# sign ctr {ctr}: {len(sig)} B, {time.time()-t:.1f}s", file=sys.stderr)
    rows.append(f"{sk.hex()},{pk.hex()},{msg.hex()},{ctx.hex()},,{ctr},{sig.hex()}")
with open(sys.argv[2], "w") as f:
    f.write("seckey,pubkey,message,ctx,opt_rand,state_ctr,signature\n" + "\n".join(rows) + "\n")
