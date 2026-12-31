//! Every library is something to trust and maintain. This fails when one gets
//! in unnoticed; if it is worth it, raise the number.
use std::collections::BTreeSet;
use std::process::Command;

fn libraries(target: &str) -> BTreeSet<String> {
    let out = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "--edges", "normal", "--prefix", "none", "--format", "{p}", "--target", target])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let all = String::from_utf8(out.stdout).unwrap();
    all.lines().filter(|l| !l.starts_with("guion ")).map(|l| l.trim_end_matches(" (*)").to_string()).collect()
}

#[test]
fn lean() {
    let linux = libraries("x86_64-unknown-linux-gnu");
    assert!(linux.len() <= LINUX, "{} libraries on Linux: {linux:#?}", linux.len());
    let apple = |l: &&String| ["objc", "block2", "muda", "guion-mac"].iter().any(|a| l.starts_with(a));
    assert_eq!(linux.iter().find(apple), None);
    let mac = libraries("aarch64-apple-darwin");
    assert!(mac.len() <= MAC, "{} libraries on the Mac: {mac:#?}", mac.len());
}

const LINUX: usize = 106;
const MAC: usize = 82;
