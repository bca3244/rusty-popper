//! Turns a PIN2DMD `.pac` colorization into the plain `.pal` (+ `.vni`)
//! files that VPX 10.9's VNI plugin (libvni) loads. Follows dmdext's
//! LibDmd/Converter/Vni/VniLoader.cs:
//!
//! "PAC " + version byte, then chunks of: type (u16 BE: 1 = pal, 2 = vni or
//! fsq), length (i32 BE), data. PAC v2 bit-reverses every 4-byte word of the
//! data first. Data is AES-128-CBC (IV = key, zero padding) over gzip.
//!
//! The key is the published `vni.key` from the user's own DmdDevice.ini; it is
//! read at run time and never stored, logged or shipped.

use aes::cipher::{BlockCipherDecrypt, KeyInit};
use anyhow::{bail, Context, Result};
use std::io::Read;
use std::path::Path;

pub struct Unpacked {
    #[allow(dead_code)] // shown by the real_pac test
    pub version: u8,
    pub pal: Option<Vec<u8>>,
    /// The animation chunk when it is a VNI file ("VPIN" header).
    pub vni: Option<Vec<u8>>,
    /// An animation chunk that isn't VNI (FSQ): libvni can't use it.
    pub other_animation: bool,
}

/// `vni.key` from DmdDevice.ini, wherever it sits in the file.
pub fn key_from_dmddevice(path: &Path) -> Option<[u8; 16]> {
    let text = crate::scan::latin1(&std::fs::read(path).ok()?);
    let line = text.lines().find(|l| {
        l.split_once('=').map(|(k, _)| k.trim().eq_ignore_ascii_case("vni.key")).unwrap_or(false)
    })?;
    parse_key(line.split_once('=')?.1.trim())
}

pub fn parse_key(hex: &str) -> Option<[u8; 16]> {
    let hex = hex.trim();
    if hex.len() != 32 {
        return None;
    }
    let mut k = [0u8; 16];
    for (i, b) in k.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(k)
}

fn reverse_words(d: &mut [u8]) -> Result<()> {
    if !d.len().is_multiple_of(4) {
        bail!("PAC v2 chunk length is not a multiple of 4");
    }
    for w in d.as_chunks_mut::<4>().0 {
        let r = [w[3].reverse_bits(), w[2].reverse_bits(), w[1].reverse_bits(), w[0].reverse_bits()];
        w.copy_from_slice(&r);
    }
    Ok(())
}

fn decrypt(data: &[u8], key: &[u8; 16]) -> Result<Vec<u8>> {
    if !data.len().is_multiple_of(16) {
        bail!("encrypted chunk length {} is not a multiple of 16", data.len());
    }
    let aes = aes::Aes128::new(key.into());
    let mut prev = *key;
    let mut out = Vec::with_capacity(data.len());
    for block in data.as_chunks::<16>().0 {
        let mut b = aes::Block::try_from(&block[..]).expect("16 bytes");
        aes.decrypt_block(&mut b);
        for (o, p) in b.iter_mut().zip(prev.iter()) {
            *o ^= p;
        }
        out.extend_from_slice(&b);
        prev.copy_from_slice(block);
    }
    Ok(out)
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    // Zero padding after the gzip stream is ignored by the decoder.
    flate2::read::GzDecoder::new(data).read_to_end(&mut out).context("not gzip after decrypting (wrong key?)")?;
    Ok(out)
}

pub fn unpack(bytes: &[u8], key: &[u8; 16]) -> Result<Unpacked> {
    if bytes.len() < 5 || &bytes[..4] != b"PAC " {
        bail!("not a PAC file");
    }
    let version = bytes[4];
    if version > 2 {
        bail!("PAC v{version} is not supported");
    }
    let mut u = Unpacked { version, pal: None, vni: None, other_animation: false };
    let mut pos = 5;
    while pos < bytes.len() {
        let hdr = bytes.get(pos..pos + 6).context("truncated chunk header")?;
        let ty = u16::from_be_bytes([hdr[0], hdr[1]]);
        let len = i32::from_be_bytes([hdr[2], hdr[3], hdr[4], hdr[5]]);
        let len = usize::try_from(len).context("negative chunk length")?;
        pos += 6;
        let mut data = bytes.get(pos..pos + len).context("truncated chunk")?.to_vec();
        pos += len;
        if version == 2 {
            reverse_words(&mut data)?;
        }
        let plain = gunzip(&decrypt(&data, key)?)?;
        match ty {
            1 => u.pal = Some(plain),
            2 if plain.starts_with(b"VPIN") => u.vni = Some(plain),
            2 => u.other_animation = true,
            _ => bail!("unknown PAC chunk type {ty}"),
        }
    }
    if u.pal.is_none() {
        bail!("the PAC has no palette chunk");
    }
    Ok(u)
}

pub enum FolderOutcome {
    /// Wrote pin2dmd.pal (and pin2dmd.vni) from this .pac.
    Converted { pac: String, vni: bool },
    /// The folder already has a .pal, so the VNI plugin has what it needs.
    HasPal,
    NoPac,
}

/// Converts the .pac in a colorization folder to pin2dmd.pal/.vni next to it
/// (the .pac is kept). With several .pac files the newest wins, as in dmdext.
pub fn convert_folder(dir: &Path, key: &[u8; 16]) -> Result<FolderOutcome> {
    let files: Vec<_> = std::fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    let is = |p: &Path, e: &str| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    if files.iter().any(|p| is(p, "pal")) {
        return Ok(FolderOutcome::HasPal);
    }
    let Some(pac) = files
        .iter()
        .filter(|p| is(p, "pac"))
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
    else {
        return Ok(FolderOutcome::NoPac);
    };
    let u = unpack(&std::fs::read(pac)?, key).with_context(|| format!("decoding {}", pac.display()))?;
    if u.other_animation {
        bail!("{} holds FSQ animations, which 10.9's VNI plugin can't load", pac.display());
    }
    let write = |name: &str, data: &[u8]| -> Result<()> {
        let tmp = dir.join(format!("{name}.tmp"));
        std::fs::write(&tmp, data)?;
        std::fs::rename(&tmp, dir.join(name))?;
        Ok(())
    };
    if let Some(v) = &u.vni {
        write("pin2dmd.vni", v)?;
    }
    write("pin2dmd.pal", u.pal.as_deref().unwrap_or_default())?;
    Ok(FolderOutcome::Converted { pac: pac.file_name().unwrap_or_default().to_string_lossy().into_owned(), vni: u.vni.is_some() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::BlockCipherEncrypt;
    use std::io::Write;

    fn encrypt(plain: &[u8], key: &[u8; 16]) -> Vec<u8> {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(plain).unwrap();
        let mut d = gz.finish().unwrap();
        while !d.len().is_multiple_of(16) {
            d.push(0);
        }
        let aes = aes::Aes128::new(key.into());
        let mut prev = *key;
        for block in d.as_chunks_mut::<16>().0 {
            for (b, p) in block.iter_mut().zip(prev.iter()) {
                *b ^= p;
            }
            let mut b = aes::Block::try_from(&block[..]).unwrap();
            aes.encrypt_block(&mut b);
            block.copy_from_slice(&b);
            prev.copy_from_slice(block);
        }
        d
    }

    fn pac(version: u8, chunks: &[(u16, &[u8])], key: &[u8; 16]) -> Vec<u8> {
        let mut out = b"PAC ".to_vec();
        out.push(version);
        for (ty, plain) in chunks {
            let mut enc = encrypt(plain, key);
            if version == 2 {
                reverse_words(&mut enc).unwrap();
            }
            out.extend_from_slice(&ty.to_be_bytes());
            out.extend_from_slice(&(enc.len() as i32).to_be_bytes());
            out.extend_from_slice(&enc);
        }
        out
    }

    #[test]
    fn round_trip_v1_and_v2() {
        // A made-up test key, not the real one.
        let key = parse_key("000102030405060708090a0b0c0d0e0f").unwrap();
        for v in [1, 2] {
            let f = pac(v, &[(1, b"palette bytes"), (2, b"VPIN animations")], &key);
            let u = unpack(&f, &key).unwrap();
            assert_eq!(u.pal.as_deref(), Some(&b"palette bytes"[..]));
            assert_eq!(u.vni.as_deref(), Some(&b"VPIN animations"[..]));
            assert!(!u.other_animation);
        }
        let d = std::env::temp_dir().join(format!("vpxmig-pac-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("pin2dmd.pac"), pac(1, &[(1, b"pal"), (2, b"VPIN vni")], &key)).unwrap();
        assert!(matches!(convert_folder(&d, &key).unwrap(), FolderOutcome::Converted { vni: true, .. }));
        assert_eq!(std::fs::read(d.join("pin2dmd.pal")).unwrap(), b"pal");
        assert_eq!(std::fs::read(d.join("pin2dmd.vni")).unwrap(), b"VPIN vni");
        assert!(d.join("pin2dmd.pac").exists());
        assert!(matches!(convert_folder(&d, &key).unwrap(), FolderOutcome::HasPal));
        let _ = std::fs::remove_dir_all(&d);
        let wrong = parse_key("ff0102030405060708090a0b0c0d0e0f").unwrap();
        assert!(unpack(&pac(1, &[(1, b"x")], &key), &wrong).is_err());
    }

    /// Decodes the cabinet's real .pac files with the key from DmdDevice.ini.
    /// Prints only sizes and headers. `cargo test -- --ignored real_pac`
    #[test]
    #[ignore]
    fn real_pac() {
        let vpm = Path::new(r"C:\vPinball\visualpinball\VPinMAME");
        let key = key_from_dmddevice(&vpm.join("DmdDevice.ini")).expect("vni.key in DmdDevice.ini");
        for e in std::fs::read_dir(vpm.join("altcolor")).unwrap().flatten() {
            for f in std::fs::read_dir(e.path()).unwrap().flatten() {
                if f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("pac")) {
                    match unpack(&std::fs::read(f.path()).unwrap(), &key) {
                        Ok(u) => println!(
                            "{}: v{} pal {} bytes (pal v{}), vni {:?}, fsq {}",
                            f.path().display(),
                            u.version,
                            u.pal.as_ref().map(|p| p.len()).unwrap_or(0),
                            u.pal.as_ref().and_then(|p| p.first()).copied().unwrap_or(0),
                            u.vni.as_ref().map(|v| v.len()),
                            u.other_animation
                        ),
                        Err(e) => println!("{}: ERROR {e:#}", f.path().display()),
                    }
                }
            }
        }
    }
}
