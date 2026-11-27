//! PDF standard security handler — RC4, revisions 2 and 3.
//!
//! Implements ISO 32000-1 §7.6.3 (Algorithms 2, 3, 4, 5, 6, 7 and the
//! per-object key derivation) from scratch. `lopdf` is used for parsing and
//! serialising only.
//!
//! Why not `Document::encrypt` / `Document::decrypt`: the writer path produces a
//! `/P` value that disagrees with the one used to derive `/U`, so its own output
//! cannot be reopened, and its reader path refuses to materialise the objects of
//! an encrypted document. Doing the arithmetic here keeps files internally
//! consistent and readable by Acrobat, Preview, pdf.js and qpdf.

use lopdf::{Dictionary, Document, Object, ObjectId};
use md5::{Digest, Md5};

/// Password padding string (ISO 32000-1, Table 21).
const PAD: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

/// Reserved permission bits: 7 and 8 set, 13–32 set (ISO 32000-1, Table 22).
const PERMISSION_BASE: u32 = 0xFFFF_F0C0;

/// Which operations the document permits.
#[derive(Clone, Copy, Debug)]
pub struct Allow {
    pub printing: bool,
    pub copying: bool,
}

/// The parameters read back out of an `/Encrypt` dictionary.
#[derive(Clone, Debug)]
pub struct Params {
    pub owner_value: Vec<u8>,
    pub user_value: Vec<u8>,
    pub permissions: i32,
    pub revision: i64,
    pub key_len: usize,
}

impl Params {
    pub fn from_dict(dict: &Dictionary) -> Option<Params> {
        let owner_value = dict.get(b"O").ok()?.as_str().ok()?.to_vec();
        let user_value = dict.get(b"U").ok()?.as_str().ok()?.to_vec();
        let permissions = dict.get(b"P").ok()?.as_i64().ok()? as i32;
        let revision = dict.get(b"R").ok()?.as_i64().ok()?;

        // Revision 2 is fixed at 40 bits; revision 3 stores the length in bits.
        let key_len = if revision <= 2 {
            5
        } else {
            let bits = dict
                .get(b"Length")
                .ok()
                .and_then(|object| object.as_i64().ok())
                .unwrap_or(128);
            ((bits / 8).clamp(5, 16)) as usize
        };

        Some(Params {
            owner_value,
            user_value,
            permissions,
            revision,
            key_len,
        })
    }
}

/// RC4 stream cipher.
fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return data.to_vec();
    }

    let mut state = [0u8; 256];
    for (index, slot) in state.iter_mut().enumerate() {
        *slot = index as u8;
    }

    let mut j = 0usize;
    for i in 0..256 {
        j = (j + state[i] as usize + key[i % key.len()] as usize) & 0xff;
        state.swap(i, j);
    }

    let mut out = Vec::with_capacity(data.len());
    let (mut i, mut j) = (0usize, 0usize);
    for &byte in data {
        i = (i + 1) & 0xff;
        j = (j + state[i] as usize) & 0xff;
        state.swap(i, j);
        let k = state[(state[i] as usize + state[j] as usize) & 0xff];
        out.push(byte ^ k);
    }
    out
}

fn md5(parts: &[&[u8]]) -> [u8; 16] {
    let mut hasher = Md5::new();
    for part in parts {
        hasher.update(part);
    }
    let digest = hasher.finalize();
    let mut out = [0u8; 16];
    out.copy_from_slice(&digest);
    out
}

/// Pad or truncate a password to exactly 32 bytes.
fn pad_password(password: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let len = password.len().min(32);
    out[..len].copy_from_slice(&password[..len]);
    out[len..].copy_from_slice(&PAD[..32 - len]);
    out
}

fn key_xor(key: &[u8], round: u8) -> Vec<u8> {
    key.iter().map(|byte| byte ^ round).collect()
}

/// Algorithm 2 — the `/O` entry.
fn owner_value(owner_padded: &[u8; 32], user_padded: &[u8; 32], key_len: usize, revision: i64) -> Vec<u8> {
    let mut digest = md5(&[owner_padded]);
    if revision >= 3 {
        for _ in 0..50 {
            let slice = digest;
            digest = md5(&[&slice[..key_len]]);
        }
    }

    let owner_key = &digest[..key_len];
    let mut value = rc4(owner_key, user_padded);

    if revision >= 3 {
        for round in 1u8..=19 {
            value = rc4(&key_xor(owner_key, round), &value);
        }
    }
    value
}

/// Algorithm 3 — the file encryption key.
fn file_key(
    user_padded: &[u8; 32],
    owner: &[u8],
    permissions: i32,
    file_id: &[u8],
    key_len: usize,
    revision: i64,
) -> Vec<u8> {
    let p_bytes = permissions.to_le_bytes();
    let mut digest = md5(&[user_padded, owner, &p_bytes, file_id]);

    if revision >= 3 {
        for _ in 0..50 {
            let slice = digest;
            digest = md5(&[&slice[..key_len]]);
        }
    }
    digest[..key_len].to_vec()
}

/// Algorithm 4 (revision 3+) / Algorithm 5 (revision 2) — the `/U` entry.
fn user_value(key: &[u8], file_id: &[u8], revision: i64) -> Vec<u8> {
    if revision <= 2 {
        return rc4(key, &PAD);
    }

    let digest = md5(&[&PAD, file_id]);
    let mut value = rc4(key, &digest);
    for round in 1u8..=19 {
        value = rc4(&key_xor(key, round), &value);
    }

    let mut out = value[..value.len().min(16)].to_vec();
    // The trailing 16 bytes are arbitrary; keep them stable so the same input
    // always encrypts to the same bytes.
    for index in 0..16usize {
        out.push(0xA5u8.wrapping_add(index as u8).wrapping_mul(0x1D));
    }
    out
}

/// Algorithm 7 — recover the padded user password from the owner password.
fn user_password_from_owner(params: &Params, owner_password: &str) -> Vec<u8> {
    let owner_padded = pad_password(owner_password.as_bytes());
    let mut digest = md5(&[&owner_padded]);
    if params.revision >= 3 {
        for _ in 0..50 {
            let slice = digest;
            digest = md5(&[&slice[..params.key_len]]);
        }
    }
    let owner_key = &digest[..params.key_len];

    let mut value = params.owner_value.clone();
    if params.revision >= 3 {
        for round in (1u8..=19).rev() {
            value = rc4(&key_xor(owner_key, round), &value);
        }
    }
    rc4(owner_key, &value)
}

/// Per-object key (ISO 32000-1, 7.6.2).
fn object_key(key: &[u8], id: ObjectId) -> Vec<u8> {
    let number = id.0.to_le_bytes();
    let generation = id.1.to_le_bytes();
    let digest = md5(&[key, &number[..3], &generation[..2]]);
    let take = (key.len() + 5).min(16);
    digest[..take].to_vec()
}

/// RC4 every string and stream inside an object. Symmetric, so the same routine
/// both encrypts and decrypts.
fn transform_object(object: &mut Object, key: &[u8]) {
    match object {
        Object::String(bytes, _) => {
            if !bytes.is_empty() {
                *bytes = rc4(key, bytes);
            }
        }
        Object::Array(items) => {
            for item in items.iter_mut() {
                transform_object(item, key);
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter_mut() {
                transform_object(value, key);
            }
        }
        Object::Stream(stream) => {
            if !stream.content.is_empty() {
                stream.content = rc4(key, &stream.content);
            }
            for (_, value) in stream.dict.iter_mut() {
                transform_object(value, key);
            }
        }
        _ => {}
    }
}

fn apply_to_all(doc: &mut Document, key: &[u8]) {
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in ids {
        let derived = object_key(key, id);
        if let Some(object) = doc.objects.get_mut(&id) {
            transform_object(object, &derived);
        }
    }
}

/// Apply the standard security handler to an unencrypted document.
///
/// The trailer must already carry the `/ID` this file will be saved with.
/// Apply the standard security handler to an unencrypted document.
///
/// `user_password` is what a reader must type to open the file; an empty value
/// means "opens freely, but the permissions below still apply".
/// The trailer must already carry the `/ID` this file will be saved with.
pub fn encrypt(
    doc: &mut Document,
    user_password: &str,
    owner_password: &str,
    permissions: u32,
    revision: i64,
    key_len: usize,
) -> Result<(), String> {
    let file_id: Vec<u8> = doc
        .trailer
        .get(b"ID")
        .ok()
        .and_then(|object| object.as_array().ok())
        .and_then(|array| array.first())
        .and_then(|object| object.as_str().ok())
        .map(|bytes| bytes.to_vec())
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| "This PDF has no file identifier to encrypt against.".to_string())?;

    let user_padded = pad_password(user_password.as_bytes());
    let owner_padded = pad_password(owner_password.as_bytes());

    let owner = owner_value(&owner_padded, &user_padded, key_len, revision);
    let key = file_key(&user_padded, &owner, permissions as i32, &file_id, key_len, revision);
    let user = user_value(&key, &file_id, revision);

    // Encrypt existing objects first, then append the dictionary unencrypted.
    apply_to_all(doc, &key);

    let mut encrypt_dict = Dictionary::new();
    encrypt_dict.set("Filter", "Standard");
    encrypt_dict.set("V", if revision <= 2 { 1i64 } else { 2i64 });
    encrypt_dict.set("R", revision);
    encrypt_dict.set("Length", (key_len * 8) as i64);
    encrypt_dict.set("P", permissions as i32);
    encrypt_dict.set("O", Object::String(owner, lopdf::StringFormat::Literal));
    encrypt_dict.set("U", Object::String(user, lopdf::StringFormat::Literal));

    let encrypt_id = (doc.max_id + 1, 0);
    doc.max_id += 1;
    doc.objects.insert(encrypt_id, Object::Dictionary(encrypt_dict));
    doc.trailer.set("Encrypt", encrypt_id);

    Ok(())
}

/// Decrypt every object of a document that was parsed with its `/Encrypt`
/// reference removed from the trailer.
pub fn decrypt(doc: &mut Document, password: &str, file_id: &[u8], params: &Params) -> Result<(), String> {
    if params.revision > 4 {
        return Err(
            "This PDF uses AES encryption, which PDF Garage does not support yet.".to_string(),
        );
    }

    let user_padded = pad_password(password.as_bytes());
    let mut key = file_key(
        &user_padded,
        &params.owner_value,
        params.permissions,
        file_id,
        params.key_len,
        params.revision,
    );

    // Accept either the user or the owner password.
    if user_value(&key, file_id, params.revision) != params.user_value {
        let recovered = user_password_from_owner(params, password);
        let owner_key = file_key(
            &pad_password(&recovered),
            &params.owner_value,
            params.permissions,
            file_id,
            params.key_len,
            params.revision,
        );
        if user_value(&owner_key, file_id, params.revision) != params.user_value {
            return Err("That password did not work for this PDF.".to_string());
        }
        key = owner_key;
    }

    apply_to_all(doc, &key);
    Ok(())
}

/// Build the permissions value written into the dictionary.
pub fn permissions_value(allow: Allow, revision: i64) -> u32 {
    let mut value = PERMISSION_BASE | (1 << 9); // accessibility is always allowed
    if allow.printing {
        value |= 1 << 2;
        if revision >= 3 {
            value |= 1 << 11; // print at high fidelity
        }
    }
    if allow.copying {
        value |= 1 << 4;
    }
    value
}
