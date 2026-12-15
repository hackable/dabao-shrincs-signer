message (hex): cf2212edcb246ac02b9a3060f7fb0150944ee5e1b1795a53f5c1fca984bbe91e  (= sha256("third board signature"))
verify: python3 host/verify_board_sig.py evidence/2026-12-15_board_sign_leaf2_console.txt cf2212edcb246ac02b9a3060f7fb0150944ee5e1b1795a53f5c1fca984bbe91e
result: VALID under the reference shrincs_verify (changed message and empty ctx: INVALID)
firmware: xous-core 96ea0219 + shrincs.patch, simulated counter mode
