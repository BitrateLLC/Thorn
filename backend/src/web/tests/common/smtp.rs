//! A mail server for tests.

use base64::Engine;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

/// A local SMTP server that keeps every mail it gets. It refuses addresses that start with
/// "bad".
pub async fn sink() -> (u16, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mails: Arc<Mutex<Vec<String>>> = Arc::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let store = mails.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let store = store.clone();
            tokio::spawn(async move {
                let (read, mut write) = stream.into_split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"220 sink\r\n").await.unwrap();
                let (mut data, mut body) = (false, String::new());
                while let Ok(Some(line)) = lines.next_line().await {
                    if data {
                        if line == "." {
                            data = false;
                            store.lock().unwrap().push(std::mem::take(&mut body));
                            write.write_all(b"250 ok\r\n").await.unwrap();
                        } else {
                            body.push_str(&line);
                            body.push('\n');
                        }
                        continue;
                    }
                    let verb = line.get(..4).unwrap_or("").to_ascii_uppercase();
                    let reply: &[u8] = match verb.as_str() {
                        "EHLO" | "HELO" => b"250-sink\r\n250 8BITMIME\r\n",
                        "DATA" => {
                            data = true;
                            b"354 go\r\n"
                        }
                        "QUIT" => break,
                        "RCPT" if line.contains("<bad") => b"550 no such mailbox\r\n",
                        _ => b"250 ok\r\n",
                    };
                    write.write_all(reply).await.unwrap();
                }
            });
        }
    });
    (port, mails)
}

/// Waits until `n` mails arrived: codes for an account are sent after the answer.
pub async fn arrived(mails: &Mutex<Vec<String>>, n: usize) {
    for _ in 0..500 {
        if mails.lock().unwrap().len() >= n {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("{n} mails expected, got {}", mails.lock().unwrap().len());
}

/// The readable text of a raw mail: its first encoded part.
pub fn text(raw: &str) -> String {
    let mut blocks = raw.split("\n\n");
    let encoding = blocks
        .by_ref()
        .find_map(|b| b.split("Content-Transfer-Encoding: ").nth(1))
        .and_then(|rest| rest.lines().next())
        .unwrap_or_else(|| panic!("no encoded part: {raw}"));
    let encoded: Vec<&str> = blocks
        .next()
        .unwrap_or_default()
        .lines()
        .take_while(|l| !l.starts_with("--"))
        .collect();
    let bytes = match encoding.trim() {
        "base64" => base64::engine::general_purpose::STANDARD
            .decode(encoded.concat())
            .unwrap(),
        "quoted-printable" => unquote(&encoded.join("\n").replace("=\n", "")),
        _ => encoded.join("\n").into_bytes(),
    };
    String::from_utf8(bytes).unwrap()
}

fn unquote(s: &str) -> Vec<u8> {
    let mut parts = s.split('=');
    let mut out = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        out.push(u8::from_str_radix(&part[..2], 16).unwrap());
        out.extend(part[2..].bytes());
    }
    out
}
