//! Whether an update is ours. GitHub's SHA256 only says that the file arrived whole: somebody with our GitHub login could put a file of their own there.
//! So each release has a signature made with a key that is on no server (scripts/release/sign.py). It is ssh-keygen's format, "SSHSIG", as
//! https://github.com/openssh/openssh-portable/blob/master/PROTOCOL.sshsig describes it, with an Ed25519 key.
//! fix_zakuro.py puts this file into the port's copy of Zakuro

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256, Sha512};

/// the public keys, each line as in ssh-keygen's .pub file; an update signed with any of them is ours
const KEYS: &str = include_str!("update_keys.txt");
/// what the signature is for, so that one made with the same key for something else is worth nothing here
const PURPOSE: &[u8] = b"dbfusions-update";
const MAGIC: &[u8] = b"SSHSIG";

/// what is signed. With the program, so that a file of one can't be offered as the other, and with the version, so that an old release can't be offered again as a new one
pub fn message(program: &str, version: &str, sha256: &str) -> String {
    format!("{program} {version} {sha256}\n")
}

/// a program built without a key can't tell, and takes updates by their SHA256 alone
pub fn has_keys() -> bool {
    !keys(KEYS).is_empty()
}

pub fn is_ours(program: &str, version: &str, sha256: &str, signature: &str) -> bool {
    check(&keys(KEYS), message(program, version, sha256).as_bytes(), signature).is_some()
}

fn keys(text: &str) -> Vec<VerifyingKey> {
    let lines = text.lines().filter(|line| !line.trim_start().starts_with('#'));
    lines.filter_map(|line| key(&base64(line.split_whitespace().skip_while(|word| *word != "ssh-ed25519").nth(1)?)?)).collect()
}

/// a key as SSH writes it: its kind and 32 bytes
fn key(data: &[u8]) -> Option<VerifyingKey> {
    let mut rest = data;
    (part(&mut rest)? == b"ssh-ed25519").then_some(())?;
    let key = part(&mut rest)?.try_into().ok()?;
    rest.is_empty().then(|| VerifyingKey::from_bytes(key).ok())?
}

/// None for anything but a right signature of one of the keys
fn check(keys: &[VerifyingKey], message: &[u8], text: &str) -> Option<()> {
    let inside = text.trim().strip_prefix("-----BEGIN SSH SIGNATURE-----")?.strip_suffix("-----END SSH SIGNATURE-----")?;
    let data = base64(&inside.split_whitespace().collect::<String>())?;
    let mut rest = data.strip_prefix(MAGIC)?.strip_prefix(&1u32.to_be_bytes())?;
    let signer = key(part(&mut rest)?)?;
    let (purpose, reserved, hash) = (part(&mut rest)?, part(&mut rest)?, part(&mut rest)?);
    let mut signature = part(&mut rest)?;
    if !rest.is_empty() || purpose != PURPOSE || !keys.contains(&signer) || part(&mut signature)? != b"ssh-ed25519" {
        return None;
    }
    let hashed = match hash {
        b"sha512" => Sha512::digest(message).to_vec(),
        b"sha256" => Sha256::digest(message).to_vec(),
        _ => return None,
    };
    let mut signed = MAGIC.to_vec();
    for piece in [purpose, reserved, hash, &hashed] {
        signed.extend((piece.len() as u32).to_be_bytes());
        signed.extend(piece);
    }
    signer.verify_strict(&signed, &Signature::from_slice(part(&mut signature)?).ok()?).ok()
}

/// a length and that many bytes
fn part<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, after) = rest.split_first_chunk::<4>()?;
    let (piece, after) = after.split_at_checked(u32::from_be_bytes(*length) as usize)?;
    *rest = after;
    Some(piece)
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for letter in text.trim_end_matches('=').bytes() {
        let value = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|&one| one == letter)?;
        bits = bits << 6 | value as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // made with Windows' ssh-keygen 9.5 and a key made for this test, deleted since
    const KEY: &str = include_str!("update_signature_test/key.pub");
    const SIGNATURE: &str = include_str!("update_signature_test/message.txt.sig");
    const OTHER_PURPOSE: &str = include_str!("update_signature_test/other_purpose.sig");
    const SHA: &str = "ab1d5cbb4c4a7ec1b0c6b4a9e2f5d40cf29a5e5d3b1f8a4e7c6d9b2a10f3e8c7";

    #[test]
    fn only_our_signature_of_this_file_and_version_counts() {
        let ours = keys(&format!("# a comment\n{KEY}\n"));
        assert_eq!(ours.len(), 1);
        let ok = |keys: &[VerifyingKey], version: &str, sha: &str, signature: &str| check(keys, message("DragonBallFusions", version, sha).as_bytes(), signature).is_some();
        assert!(ok(&ours, "1.2.3", SHA, SIGNATURE));
        assert!(ok(&ours, "1.2.3", SHA, &SIGNATURE.replace('\n', "\r\n")));
        assert!(!ok(&ours, "1.2.4", SHA, SIGNATURE), "another version");
        assert!(check(&ours, message("DBFusions-Studio", "1.2.3", SHA).as_bytes(), SIGNATURE).is_none(), "another program");
        assert!(!ok(&ours, "1.2.3", &SHA.replace('a', "b"), SIGNATURE), "another file");
        assert!(!ok(&ours, "1.2.3", SHA, OTHER_PURPOSE), "made for something else");
        assert!(!ok(&[], "1.2.3", SHA, SIGNATURE), "no key");
        let mut point = [0x66; 32];
        point[0] = 0x58; // the curve's base point, a key as good as any
        let other = VerifyingKey::from_bytes(&point).unwrap();
        assert!(!ok(&[other], "1.2.3", SHA, SIGNATURE), "somebody else's key");
    }

    #[test]
    fn a_damaged_signature_is_none_and_nothing_crashes() {
        let ours = keys(KEY);
        for text in ["", "not a signature", "-----BEGIN SSH SIGNATURE-----", "-----BEGIN SSH SIGNATURE----------END SSH SIGNATURE-----", "-----BEGIN SSH SIGNATURE-----\nU1NIU0lH/////w==\n-----END SSH SIGNATURE-----"] {
            assert!(check(&ours, message("DragonBallFusions", "1.2.3", SHA).as_bytes(), text).is_none());
        }
        // each letter changed once, and cut off at each place
        let lines = SIGNATURE.trim().strip_prefix("-----BEGIN SSH SIGNATURE-----").unwrap().strip_suffix("-----END SSH SIGNATURE-----").unwrap();
        let body: String = lines.split_whitespace().collect();
        let frame = |body: &str| format!("-----BEGIN SSH SIGNATURE-----\n{body}\n-----END SSH SIGNATURE-----");
        assert!(check(&ours, message("DragonBallFusions", "1.2.3", SHA).as_bytes(), &frame(&body)).is_some());
        let last = body.trim_end_matches('=').len();
        for at in 0..last {
            let other = if body.as_bytes()[at] == b'A' { "B" } else { "A" };
            let changed = format!("{}{other}{}", &body[..at], &body[at + 1..]);
            // the last letter can have bits that mean nothing
            assert!(at == last - 1 || check(&ours, message("DragonBallFusions", "1.2.3", SHA).as_bytes(), &frame(&changed)).is_none(), "letter {at}");
            assert!(check(&ours, message("DragonBallFusions", "1.2.3", SHA).as_bytes(), &frame(&body[..at])).is_none(), "cut at {at}");
        }
    }

    #[test]
    fn every_line_of_our_keys_is_a_key() {
        let lines = KEYS.lines().filter(|line| !line.trim().is_empty() && !line.starts_with('#')).count();
        assert_eq!(keys(KEYS).len(), lines);
    }
}
