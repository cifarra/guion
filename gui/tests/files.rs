use scribe::file::*;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};

#[test]
fn saving() {
    let d = std::env::temp_dir().join(format!("scribe-test-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    let f = d.join("a.fountain");
    assert!(load(&f).unwrap().stamp.is_none());
    save(&f, "hé", false).unwrap();
    assert_eq!(fs::read_to_string(&f).unwrap(), "hé\n");

    // keeps permissions, symlinks and Windows line ends; leaves nothing behind
    fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap();
    let link = d.join("link.fountain");
    symlink(&f, &link).unwrap();
    fs::write(&f, "a\r\nb\r\n").unwrap();
    let l = load(&link).unwrap();
    assert_eq!((l.text.as_str(), l.crlf), ("a\nb\n", true));
    let s = save(&link, "a\nc\n", l.crlf).unwrap();
    assert_eq!(s, stamp(&f));
    assert_eq!(fs::read_to_string(&f).unwrap(), "a\r\nc\r\n");
    assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o640);
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_dir(&d).unwrap().count(), 2);

    // refuses what it cannot edit safely
    fs::write(d.join("bin"), [0xff, 0xfe, 0]).unwrap();
    assert!(load(&d.join("bin")).is_err());
    assert!(load(&d).is_err());
    fs::set_permissions(&f, fs::Permissions::from_mode(0o440)).unwrap();
    assert!(save(&f, "x", false).is_err());

    // recovery files are private
    let r = d.join("state/r.fountain");
    write_recovery(&r, "secret").unwrap();
    write_recovery(&r, "secret 2").unwrap();
    assert_eq!(fs::metadata(&r).unwrap().permissions().mode() & 0o777, 0o600);
    assert_ne!(recovery(None), recovery(Some(&f)));

    assert_eq!(resolve("k", &d), d.join("k.fountain"));
    assert_eq!(resolve("/x/k.txt", &d), std::path::Path::new("/x/k.txt"));
    assert_eq!(complete("a", &d).unwrap(), "a.fountain");
    assert_eq!(complete("st", &d).unwrap(), "state/");
    assert!(complete("zz", &d).is_none());
    fs::remove_dir_all(&d).unwrap();
}
