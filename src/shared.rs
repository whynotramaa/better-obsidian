use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use blake2::Blake2bMac;
use blake2::digest::Mac;
use blake2::digest::consts::U24;
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use crate::lang::{tr, trf};
use crate::sync::{read, walk, write};

const KEY: &str = "mike-sync.key";
const MAGIC: &[u8] = b"MIKES1";
const SALT: usize = 16;
const NONCE: usize = 24;

struct Key {
    cipher: XChaCha20Poly1305,
    mac: Zeroizing<[u8; 32]>,
}

pub struct Shared {
    dir: PathBuf,
    key: Option<Key>,
}

fn fail(why: &str) -> io::Error {
    io::Error::other(why.to_string())
}

fn derive(pass: &str, salt: &[u8]) -> io::Result<Key> {
    let mac = crate::lock::derive(pass, salt).ok_or_else(|| fail(tr("Could not encrypt")))?;
    let cipher = XChaCha20Poly1305::new((&*mac).into());
    Ok(Key { cipher, mac })
}

impl Key {
    fn wrap(&self, plain: &[u8], aad: &[u8]) -> io::Result<Vec<u8>> {
        let mut out = vec![0; NONCE];
        getrandom::fill(&mut out).map_err(|_| fail(tr("Could not encrypt")))?;
        let body = self.cipher.encrypt(XNonce::from_slice(&out), Payload { msg: plain, aad }).map_err(|_| fail(tr("Could not encrypt")))?;
        out.extend(body);
        Ok(out)
    }

    fn unwrap(&self, data: &[u8], aad: &[u8]) -> Option<Vec<u8>> {
        let (nonce, body) = data.split_at_checked(NONCE)?;
        self.cipher.decrypt(XNonce::from_slice(nonce), Payload { msg: body, aad }).ok()
    }

    fn name(&self, rel: &str) -> io::Result<String> {
        let mut mac = <Blake2bMac<U24> as Mac>::new_from_slice(&*self.mac).map_err(|_| fail(tr("Could not encrypt")))?;
        mac.update(rel.as_bytes());
        Ok(mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>() + ".mike")
    }

    fn path_of(&self, file: &Path, name: &str) -> Option<String> {
        let mut f = fs::File::open(file).ok()?;
        let mut len = [0u8; 2];
        f.read_exact(&mut len).ok()?;
        let mut head = vec![0; u16::from_le_bytes(len).into()];
        f.read_exact(&mut head).ok()?;
        let rel = String::from_utf8(self.unwrap(&head, name.as_bytes())?).ok()?;
        rel.split('/').all(|c| !c.is_empty() && !c.starts_with('.') && !c.contains('\\')).then_some(rel)
    }
}

impl Shared {
    pub fn open(dir: &Path, pass: Option<&str>) -> io::Result<Self> {
        let key = match (pass, read(&dir.join(KEY))?) {
            (None, None) => None,
            (None, Some(_)) => return Err(fail(tr("This shared folder is encrypted. Set its password first"))),
            (Some(pass), Some(mark)) => {
                let (salt, check) = mark.strip_prefix(MAGIC).and_then(|m| m.split_at_checked(SALT)).ok_or_else(|| fail(tr("Wrong password for the shared folder")))?;
                let key = derive(pass, salt)?;
                key.unwrap(check, MAGIC).ok_or_else(|| fail(tr("Wrong password for the shared folder")))?;
                Some(key)
            }
            (Some(pass), None) => {
                let mut there = BTreeSet::new();
                walk(dir, "", &mut there)?;
                if !there.is_empty() {
                    return Err(fail(tr("Pick an empty folder for an encrypted sync")));
                }
                let mut salt = [0; SALT];
                getrandom::fill(&mut salt).map_err(|_| fail(tr("Could not encrypt")))?;
                let key = derive(pass, &salt)?;
                write(&dir.join(KEY), &[MAGIC, &salt, &key.wrap(b"", MAGIC)?].concat())?;
                Some(key)
            }
        };
        Ok(Self { dir: dir.into(), key })
    }

    pub fn list(&self, out: &mut BTreeSet<String>) -> io::Result<()> {
        let Some(key) = &self.key else { return walk(&self.dir, "", out) };
        for e in fs::read_dir(&self.dir)? {
            let e = e?;
            let Ok(name) = e.file_name().into_string() else { continue };
            if name.strip_suffix(".mike").is_some_and(|n| n.len() == 2 * NONCE && n.bytes().all(|b| b.is_ascii_hexdigit())) {
                out.insert(key.path_of(&e.path(), &name).ok_or_else(|| fail(&trf("A file in the shared folder is damaged: {}", &[&name])))?);
            }
        }
        Ok(())
    }

    fn file(&self, rel: &str) -> io::Result<PathBuf> {
        Ok(match &self.key {
            Some(key) => self.dir.join(key.name(rel)?),
            None => self.dir.join(rel),
        })
    }

    pub fn read(&self, rel: &str) -> io::Result<Option<Vec<u8>>> {
        let file = self.file(rel)?;
        let (Some(data), Some(key)) = (read(&file)?, &self.key) else { return read(&file) };
        let name = key.name(rel)?;
        data.split_at_checked(2)
            .and_then(|(len, rest)| rest.split_at_checked(u16::from_le_bytes([len[0], len[1]]).into()))
            .and_then(|(head, body)| key.unwrap(body, head))
            .map(Some)
            .ok_or_else(|| fail(&trf("A file in the shared folder is damaged: {}", &[&name])))
    }

    pub fn write(&self, rel: &str, plain: &[u8]) -> io::Result<()> {
        let file = self.file(rel)?;
        let Some(key) = &self.key else { return write(&file, plain) };
        let head = key.wrap(rel.as_bytes(), key.name(rel)?.as_bytes())?;
        let len = u16::try_from(head.len()).map_err(|_| fail(tr("Could not encrypt")))?;
        write(&file, &[&len.to_le_bytes()[..], &head, &key.wrap(plain, &head)?].concat())
    }

    pub fn delete(&self, rel: &str) -> io::Result<()> {
        trash::delete(self.file(rel)?).map_err(io::Error::other)
    }
}
