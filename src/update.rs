use ring::{
    digest::{self, Context},
    signature::{ED25519, UnparsedPublicKey},
};
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    path::Path,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
const SOURCE: &str = "http://47.108.134.79/updates/version.json";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub fn build() -> u64 {
    option_env!("LANTERN_BUILD")
        .unwrap_or("1")
        .parse()
        .unwrap_or(1)
}
pub fn badge() -> String {
    format!(
        "v{}  #{}  {}",
        VERSION,
        build(),
        option_env!("LANTERN_COMMIT").unwrap_or("dev")
    )
}
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|v| format!("{v:02x}")).collect()
}
fn public() -> Option<Vec<u8>> {
    let s = option_env!("LANTERN_PUBLIC_KEY")?;
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: String,
    pub build: u64,
    pub protocol_version: u16,
    pub notes: String,
    pub download_url: String,
    pub sha256: String,
}
pub fn version(v: &str) -> Option<[u32; 3]> {
    v.split('.')
        .map(|n| {
            if n.is_empty()
                || n.len() > 1 && n.starts_with('0')
                || !n.bytes().all(|b| b.is_ascii_digit())
            {
                None
            } else {
                n.parse().ok()
            }
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}
fn url(u: &str) -> Option<(SocketAddr, &str)> {
    let (host, path) = u.strip_prefix("http://")?.split_once('/')?;
    if path.is_empty()
        || path.len() > 256
        || path.contains("..")
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
    {
        return None;
    }
    let a: SocketAddr = host
        .parse()
        .or_else(|_| format!("{host}:80").parse())
        .ok()?;
    if !a.is_ipv4() || a.ip().is_multicast() || a.ip().is_unspecified() || a.port() == 0 {
        return None;
    }
    Some((a, path))
}
fn get(
    u: &str,
    max: usize,
    end: Instant,
    mut sink: impl FnMut(&[u8], usize) -> io::Result<()>,
) -> Option<()> {
    let (a, p) = url(u)?;
    let mut s = TcpStream::connect_timeout(
        &a,
        end.checked_duration_since(Instant::now())?
            .min(Duration::from_secs(4)),
    )
    .ok()?;
    s.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(format!("GET /{p} HTTP/1.0\r\nHost: {a}\r\nConnection: close\r\n\r\n").as_bytes())
        .ok()?;
    let mut header = Vec::new();
    let mut buf = [0; 32768];
    let mut len = None;
    let mut done = 0;
    loop {
        s.set_read_timeout(Some(
            end.checked_duration_since(Instant::now())?
                .min(Duration::from_secs(5)),
        ))
        .ok()?;
        let n = s.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        let mut body = &buf[..n];
        if len.is_none() {
            header.extend_from_slice(body);
            let Some(i) = header.windows(4).position(|w| w == b"\r\n\r\n") else {
                if header.len() > 8192 {
                    return None;
                }
                continue;
            };
            if i > 8192 {
                return None;
            }
            let mut lines = std::str::from_utf8(&header[..i]).ok()?.lines();
            if lines.next()?.split_whitespace().nth(1) != Some("200") {
                return None;
            }
            for l in lines {
                let (k, v) = l.split_once(':')?;
                if k.eq_ignore_ascii_case("Transfer-Encoding") {
                    return None;
                }
                if k.eq_ignore_ascii_case("Content-Length") {
                    if len.is_some() {
                        return None;
                    }
                    len = Some(v.trim().parse::<usize>().ok()?);
                }
            }
            body = &header[i + 4..];
        }
        let total = len?;
        done += body.len();
        if total == 0 || total > max || done > total {
            return None;
        }
        sink(body, total).ok()?;
        if done == total {
            return Some(());
        }
    }
}
fn verified(source: &str, key: &[u8]) -> Option<Manifest> {
    let end = Instant::now() + Duration::from_secs(5);
    let mut bytes = Vec::new();
    let mut sig = Vec::new();
    get(source, 16384, end, |b, _| bytes.write_all(b))?;
    get(&format!("{source}.sig"), 64, end, |b, _| sig.write_all(b))?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&bytes, &sig)
        .ok()?;
    let m: Manifest = serde_json::from_slice(&bytes).ok()?;
    if url(&m.download_url)?.0 != url(source)?.0
        || !m.download_url.ends_with(".exe")
        || m.sha256.len() != 64
        || !m.sha256.bytes().all(|c| c.is_ascii_hexdigit())
        || m.notes.chars().count() > 2048
    {
        return None;
    }
    ((version(&m.version)?, m.build) > (version(VERSION)?, build())).then_some(m)
}
pub fn check() -> Option<Manifest> {
    let source = std::env::var("LANTERN_UPDATE_URL").unwrap_or_else(|_| SOURCE.to_owned());
    verified(&source, &public().unwrap_or_default())
}
fn download(m: &Manifest, path: &Path, progress: &AtomicUsize) -> io::Result<()> {
    let mut f = fs::File::create_new(path)?;
    let mut h = Context::new(&digest::SHA256);
    let mut n = 0;
    let ok = get(
        &m.download_url,
        256 * 1024 * 1024,
        Instant::now() + Duration::from_secs(300),
        |b, total| {
            f.write_all(b)?;
            h.update(b);
            n += b.len();
            progress.store(n * 100 / total, Ordering::Relaxed);
            Ok(())
        },
    )
    .is_some()
        && f.sync_all().is_ok()
        && hex(h.finish().as_ref()) == m.sha256;
    drop(f);
    if !ok {
        let _ = fs::remove_file(path);
        return Err(io::Error::other("下载或校验失败"));
    }
    Ok(())
}
fn swap(exe: &Path, launch: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let old = exe.with_extension("exe.old");
    let new = exe.with_extension("exe.new");
    if old.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(exe, &old)?;
    if let Err(e) = fs::rename(&new, exe) {
        fs::rename(&old, exe)?;
        return Err(e);
    }
    if let Err(e) = launch() {
        fs::rename(exe, &new)?;
        fs::rename(old, exe)?;
        return Err(e);
    }
    Ok(())
}
pub(crate) fn install(m: Manifest, progress: &AtomicUsize) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    if exe.file_name() != Some("lantern-below.exe".as_ref()) {
        return Err(io::Error::other("请手动更新"));
    }
    let new = exe.with_extension("exe.new");
    download(&m, &new, progress)?;
    let result = swap(&exe, || {
        let mut nonce = [0; 16];
        use ring::rand::SecureRandom;
        ring::rand::SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| io::ErrorKind::Other)?;
        let token = hex(&nonce);
        let ready = exe.with_extension(format!("ready-{token}"));
        let mut child = Command::new(&exe).env("LANTERN_ACK", &token).spawn()?;
        for _ in 0..300 {
            std::thread::sleep(Duration::from_millis(100));
            if child.try_wait()?.is_some() {
                break;
            }
            if ready.is_file() {
                let _ = fs::remove_file(ready);
                let _ = fs::write(exe.with_extension(format!("clean-{token}")), b"");
                return Ok(());
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        Err(io::Error::other("新版启动失败"))
    });
    if result.is_err() {
        let _ = fs::remove_file(new);
    }
    result
}
pub fn ready() {
    if let Ok(token) = std::env::var("LANTERN_ACK")
        && token.len() == 32
        && token.bytes().all(|c| c.is_ascii_hexdigit())
        && let Ok(exe) = std::env::current_exe()
    {
        if fs::File::create_new(exe.with_extension(format!("ready-{token}"))).is_ok() {
            std::thread::spawn(move || {
                let clean = exe.with_extension(format!("clean-{token}"));
                for _ in 0..100 {
                    std::thread::sleep(Duration::from_millis(150));
                    if clean.is_file() && fs::remove_file(exe.with_extension("exe.old")).is_ok() {
                        let _ = fs::remove_file(clean);
                        break;
                    }
                }
            });
        }
    }
}
pub fn open(m: &Manifest) {
    #[cfg(windows)]
    if url(&m.download_url).is_some() {
        let _ = Command::new("explorer.exe").arg(&m.download_url).spawn();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_and_rollback() {
        assert!(version("0.10.0") > version("0.2.0"));
        assert!(version("01.0.0").is_none());
        assert!(url("http://127.0.0.1/a/../x.exe").is_none());
        let d = std::env::temp_dir().join(format!("lantern-swap-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        let e = d.join("lantern-below.exe");
        fs::write(&e, b"old").unwrap();
        fs::write(e.with_extension("exe.new"), b"new").unwrap();
        assert!(swap(&e, || Err(io::ErrorKind::Other.into())).is_err());
        assert_eq!(fs::read(&e).unwrap(), b"old");
        swap(&e, || Ok(())).unwrap();
        assert_eq!(fs::read(&e).unwrap(), b"new");
        fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn balance_signed_http_fixture() {
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    let key = Ed25519KeyPair::from_pkcs8(
        Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .unwrap()
            .as_ref(),
    )
    .unwrap();
    let s = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", s.local_addr().unwrap());
    let data = b"harmless stub bytes";
    let m = Manifest {
        version: "999.0.0".into(),
        build: 2,
        protocol_version: 9,
        notes: "test".into(),
        download_url: format!("{origin}/stub.exe"),
        sha256: hex(digest::digest(&digest::SHA256, data).as_ref()),
    };
    let bytes = serde_json::to_vec(&m).unwrap();
    let sig = key.sign(&bytes).as_ref().to_vec();
    let mut changed = bytes.clone();
    changed.push(32);
    let worker = std::thread::spawn(move || {
        for body in [
            bytes,
            sig.clone(),
            data.to_vec(),
            b"corrupt".to_vec(),
            changed,
            sig,
        ] {
            let (mut sock, _) = s.accept().unwrap();
            let mut b = [0; 1024];
            let mut used = 0;
            while !b[..used].ends_with(b"\r\n\r\n") {
                let n = sock.read(&mut b[used..]).unwrap();
                assert!(n > 0);
                used += n;
            }
            write!(
                sock,
                "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            sock.write_all(&body).unwrap();
        }
    });
    let source = format!("{origin}/version.json");
    let m = verified(&source, key.public_key().as_ref()).unwrap();
    let dir = std::env::temp_dir().join(format!("lb-http-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("stub.new");
    let progress = AtomicUsize::new(0);
    download(&m, &file, &progress).unwrap();
    assert_eq!(fs::read(&file).unwrap(), data);
    assert_eq!(progress.load(Ordering::Relaxed), 100);
    fs::remove_file(&file).unwrap();
    assert!(download(&m, &file, &progress).is_err());
    assert!(!file.exists());
    assert!(verified(&source, key.public_key().as_ref()).is_none());
    worker.join().unwrap();
    fs::remove_dir(dir).unwrap();
}
