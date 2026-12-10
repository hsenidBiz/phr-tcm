//! The folder a connector was started in: how it travels in `x-tcm-agent-folder`, how the bridge reads it,
//! and that every request the proxy or the relay makes names the folder in force.

use std::sync::Arc;

use v2_lib::ai_bridge::{parse_http, Parsed};
use v2_lib::mcp::{
    decode_folder, encode_folder, set_start_folder, start_folder, with_folder_only, with_no_identity, with_relayed_identity,
    RelayedIdentity, AGENT_FOLDER_HEADER, MAX_FOLDER_HEADER,
};

#[test]
fn the_folder_header_round_trips_any_path() {
    for p in [r"C:\Users\Jöhn\My Work", r"D:\proj #1\50% done", r"C:\a", "C:/x y/ü"] {
        let enc = encode_folder(p).expect(p);
        assert!(enc.bytes().all(|b| b.is_ascii_graphic()), "{enc}");
        assert_eq!(decode_folder(&enc).as_deref(), Some(p));
    }
}

#[test]
fn an_overlong_or_empty_folder_is_not_sent() {
    assert_eq!(encode_folder(""), None);
    assert_eq!(encode_folder("   "), None);
    assert!(encode_folder(&"a".repeat(MAX_FOLDER_HEADER)).is_some());
    assert_eq!(encode_folder(&"a".repeat(MAX_FOLDER_HEADER + 1)), None);
    assert_eq!(encode_folder(&"é".repeat(200)), None); // 6 bytes each once encoded
    assert_eq!(decode_folder("%FF"), None);
    assert_eq!(decode_folder(""), None);
    assert_eq!(decode_folder("%20%20"), None, "blank once decoded");
    assert_eq!(decode_folder("C%3A%5Ca%00b"), None, "a NUL byte");
}

fn folder_of(raw: &[u8]) -> Option<String> {
    match parse_http(raw) {
        Parsed::Complete { folder, .. } => folder,
        _ => panic!("not whole"),
    }
}

fn agent_id_of(raw: &[u8]) -> Option<String> {
    match parse_http(raw) {
        Parsed::Complete { agent, .. } => agent.id,
        _ => panic!("not whole"),
    }
}

#[test]
fn parse_http_reads_the_folder() {
    let with = format!(
        "GET /tools HTTP/1.1\r\n{AGENT_FOLDER_HEADER}: {}\r\nContent-Length: 0\r\n\r\n",
        encode_folder(r"C:\Wörk").unwrap()
    );
    assert_eq!(folder_of(with.as_bytes()).as_deref(), Some(r"C:\Wörk"));
    assert_eq!(folder_of(b"GET /tools HTTP/1.1\r\nContent-Length: 0\r\n\r\n"), None);
    // An unreadable value is ignored, never a reason to refuse the request.
    assert_eq!(folder_of(format!("GET /tools HTTP/1.1\r\n{AGENT_FOLDER_HEADER}: %FF\r\nContent-Length: 0\r\n\r\n").as_bytes()), None);
}

/// Puts the start folder back to none when it ends, panic included.
struct StartFolderReset;

impl Drop for StartFolderReset {
    fn drop(&mut self) {
        set_start_folder(None);
    }
}

fn accept_within(listener: &std::net::TcpListener) -> Option<std::net::TcpStream> {
    listener.set_nonblocking(true).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < until {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                return Some(stream);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(e) => panic!("accept failed: {e}"),
        }
    }
    None
}

/// Reads one request's head off `stream`, answers `{}` and returns the bytes.
fn serve_one(stream: &mut std::net::TcpStream) -> Vec<u8> {
    use std::io::{Read, Write};
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(n) if n > 0 => raw.extend_from_slice(&chunk[..n]),
            _ => break,
        }
    }
    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
    raw
}

/// Every send names the folder in force: the proxy's own start folder, a relayed one, a folder-only read, or none.
#[test]
fn every_request_names_the_folder_in_force() {
    let _agents = crate::serial::agents();
    let _reset = StartFolderReset;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    const SENDS: usize = 6;
    let server = std::thread::spawn(move || {
        let mut all = Vec::new();
        while all.len() < SENDS {
            let Some(mut stream) = accept_within(&listener) else { break };
            all.push(serve_one(&mut stream));
        }
        all
    });
    let send = || v2_lib::mcp::send_to_bridge(port, "tok", "GET", "/guide", "").unwrap();

    set_start_folder(Some(r"C:\Users\Jöhn\My Work".to_string()));
    assert_eq!(start_folder().as_deref(), Some(r"C:\Users\Jöhn\My Work"));
    send(); // 0: this process's own, under its start folder
    with_no_identity(|| send()); // 1: nobody at all
    let relayed = RelayedIdentity {
        agent_id: "b".repeat(32),
        pid: Some("4242".into()),
        client: Some("claude-code".into()),
        folder: Some(r"D:\R".into()),
    };
    with_relayed_identity(relayed.clone(), || send()); // 2: the relayed folder, not the start folder
    with_relayed_identity(RelayedIdentity { folder: None, ..relayed }, || send()); // 3: relayed with no folder
    with_folder_only(Some(r"E:\F".to_string()), || send()); // 4: a folder-only read
    set_start_folder(None);
    send(); // 5: nothing to name

    let seen = server.join().unwrap();
    assert_eq!(seen.len(), SENDS, "every send reached the listener");
    assert_eq!(folder_of(&seen[0]).as_deref(), Some(r"C:\Users\Jöhn\My Work"));
    assert_eq!(agent_id_of(&seen[0]).as_deref(), Some(v2_lib::mcp::proxy_agent_id()));
    assert_eq!(folder_of(&seen[1]), None, "nobody names no folder, even with a start folder set");
    assert_eq!(agent_id_of(&seen[1]), None);
    assert_eq!(folder_of(&seen[2]).as_deref(), Some(r"D:\R"));
    assert_eq!(agent_id_of(&seen[2]).as_deref(), Some("b".repeat(32).as_str()));
    assert_eq!(folder_of(&seen[3]), None, "a relayed identity without a folder names none, never this process's");
    assert_eq!(folder_of(&seen[4]).as_deref(), Some(r"E:\F"));
    assert_eq!(agent_id_of(&seen[4]), None, "a folder-only read registers nobody");
    assert_eq!(folder_of(&seen[5]), None);
    assert_eq!(agent_id_of(&seen[5]).as_deref(), Some(v2_lib::mcp::proxy_agent_id()));
}

/// A full 64 KiB body still fits beside the longest folder the proxy sends.
#[test]
fn a_full_body_still_fits_beside_the_longest_folder() {
    let _agents = crate::serial::agents();
    let shared = v2_lib::ai_bridge::BridgeState::new(v2_lib::ai_bridge::BridgeContext::default(), "1".into());
    let (port, token) =
        tauri::async_runtime::block_on(v2_lib::ai_bridge::start_listener(Arc::clone(&shared), None, None)).unwrap();
    let folder = "a".repeat(MAX_FOLDER_HEADER);
    let (status, _) = with_folder_only(Some(folder), || {
        v2_lib::mcp::send_to_bridge(port, &token, "POST", "/no-such-route", &"x".repeat(65536))
    })
    .unwrap();
    assert_ne!(status, 413, "the head, folder and agent headers included, must not take the body's room");
}
