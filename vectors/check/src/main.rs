// Checks the yuvadm/shrincs crate against SHRINCS v0.2.0 reference vectors (CSV, hex fields).
use shrincs::{keygen, sign, verify, TreeStructure};
use std::{env, fs};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
fn rows(path: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let text = fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    let head: Vec<String> = lines.next().unwrap().split(',').map(String::from).collect();
    let body = lines.filter(|l| !l.is_empty()).map(|l| l.split(',').map(String::from).collect()).collect();
    (head, body)
}
fn col<'a>(head: &[String], row: &'a [String], name: &str) -> &'a str {
    &row[head.iter().position(|h| h == name).unwrap()]
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let (mut pass, mut fail) = (0, 0);
    // keygen vectors
    let (h, rs) = rows(&args[1]);
    for r in &rs {
        let seed: [u8; 48] = hex(col(&h, r, "seed")).try_into().unwrap();
        let st: [u8; 2] = hex(col(&h, r, "structure")).try_into().unwrap();
        let ok = match keygen(&seed, TreeStructure::from_bytes(st).unwrap()) {
            Ok(kp) => kp.secret.as_slice() == hex(col(&h, r, "seckey")).as_slice()
                && kp.public.as_slice() == hex(col(&h, r, "pubkey")).as_slice(),
            Err(e) => { println!("  keygen error {:?}", e); false }
        };
        println!("keygen structure {:02x?}: {}", st, if ok { "MATCH" } else { "DIFFERENT" });
        if ok { pass += 1 } else { fail += 1 }
    }
    // signature vectors
    let (h, rs) = rows(&args[2]);
    for r in &rs {
        let sk: [u8; 82] = hex(col(&h, r, "seckey")).try_into().unwrap();
        let pk = hex(col(&h, r, "pubkey"));
        let msg = hex(col(&h, r, "message"));
        let ctx = hex(col(&h, r, "ctx"));
        let orand = col(&h, r, "opt_rand");
        let orand: Option<[u8; 16]> = if orand.is_empty() { None } else { Some(hex(orand).try_into().unwrap()) };
        let ctr = col(&h, r, "state_ctr");
        let ctr: Option<u64> = if ctr.is_empty() { None } else { Some(ctr.parse().unwrap()) };
        let want = hex(col(&h, r, "signature"));
        let verifies = verify(&msg, &want, &ctx, &pk);
        let ok = match sign(&msg, &ctx, &sk, ctr, orand.as_ref()) {
            Ok(sig) => sig.as_bytes() == want.as_slice(),
            Err(e) => { println!("  sign error {:?}", e); false }
        };
        println!("sign ctr {:?} ({} B): sign {}, verify-reference-sig {}", ctr, want.len(),
                 if ok { "MATCH" } else { "DIFFERENT" }, verifies);
        if ok && verifies { pass += 1 } else { fail += 1 }
    }
    println!("RESULT: {} passed, {} failed", pass, fail);
}
