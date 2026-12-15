# First board-signed SHRINCSnet transaction (2026-12-15, ~21:45 IST)

- Network: SHRINCSnet (prototype signet enforcing Hashcover `OP_CHECKSHRINCS` and the 0xC2 design).
- Funding (faucet): `78387c317119ee84df931600c76732b764a3d02ba3c7f6d3b3f3b2bd36f8cb08:0`, 10,000,000 sat to the
  board's key #0 address `tb1zm4rpepef3qsfmhvzemyzyjvnk0cglj7t30t7mhxfxcudetgqu03qawp8m9`.
- Spend: **`ef861e61df2599a32adeaf2b68f7e12c57c4e5ad04f299112389ef2afa02bc58`**, 9,999,263 sat to key #1's address
  `tb1zdvghj2rmlrlk6ltr36dqwz4204ecj8wev03vfssye33t2gq3znyq69fst5`, fee 737 sat, 781 bytes, vsize 266.
- Accepted by the SHRINCSnet node (Esplora `POST /tx` returned the txid). Explorer:
  https://mempool.shrincsnet.com/tx/ef861e61df2599a32adeaf2b68f7e12c57c4e5ad04f299112389ef2afa02bc58
- Signature hash (BIP 341/342 script path, key_version 0x03, SIGHASH_DEFAULT):
  `5b7a39e893d3289b97bd3e53927de4e8f97e61fcdd872760c2bcbf5473bde725`
- Signed on the Dabao: key #0, stateful leaf 5 of 32, counter 8 -> 9 (advanced before signing), 628 bytes,
  411 ms; ctx "bitcoin/tapscript". Checked with the reference `shrincs_verify` before broadcast: VALID.
- Witness: [628-byte SHRINCS signature, 50-byte leaf `30 <pk> d2`, control block `c1`].
- Raw transaction: `shrincsnet_tx_ef861e61df2599a3.hex`. Built with `host/shrincsnet_spend.py`
  (Bitcoin Core functional-test framework for sighash/serialization).
