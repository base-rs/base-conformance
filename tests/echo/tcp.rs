// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A real echo server and client over loopback, as an implementation under test, for the wire driver's self-tests.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::thread;

/// How a server behaves on its one connection.
#[derive(Clone, Copy, Debug, Default)]
pub struct Behaviour {
    /// Reads one byte of the first request and closes with the rest unread, which resets the connection.
    pub resets: bool,
    /// Sends `partial` without a newline and closes.
    pub truncates: bool,
    /// Reads everything and answers nothing.
    pub silent: bool,
    /// Declines upper case, as a server without it does.
    pub declines_upper: bool,
    /// Holds the connection open without reading or writing.
    pub stalls: bool,
    /// Closes its sending direction after its welcome, and holds the connection open without reading.
    pub half_closes: bool,
    /// Sends without end after its welcome, and never reads.
    pub floods: bool,
}

/// Serves one connection on loopback, returning the server's address.
pub fn serve(behaviour: Behaviour) -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        if behaviour.resets {
            let _ = stream.read(&mut [0]);
        } else if behaviour.floods {
            let _ = stream.write_all(b"WELCOME\n");
            let chunk = vec![b'x'; 1024 * 1024];
            while stream.write_all(&chunk).is_ok() {}
        } else if behaviour.stalls || behaviour.half_closes {
            let _ = stream.write_all(b"WELCOME\n");
            if behaviour.half_closes {
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
            thread::sleep(std::time::Duration::from_secs(5));
        } else if behaviour.truncates {
            let _ = stream.write_all(b"partial");
        } else {
            converse(&mut stream, behaviour);
        }
    });
    address
}

/// Answers as the echo protocol does, until `QUIT` or the end of the stream.
pub fn converse(stream: &mut (impl Read + Write), behaviour: Behaviour) {
    let mut upper = false;
    let mut pending = Vec::new();
    let mut chunk = [0; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(size) => pending.extend_from_slice(&chunk[..size]),
        }
        while let Some(end) = pending.iter().position(|&byte| byte == b'\n') {
            let line = String::from_utf8_lossy(&pending[..end]).into_owned();
            pending.drain(..=end);
            let reply = match line.as_str() {
                "HELLO" => "WELCOME".to_owned(),
                "HELLO upper" if behaviour.declines_upper => "WELCOME".to_owned(),
                "HELLO upper" => {
                    upper = true;
                    "WELCOME upper".to_owned()
                }
                "SIZE?" => "SIZE 5".to_owned(),
                "QUIT" => return,
                line if upper => line.to_uppercase(),
                line => line.to_owned(),
            };
            if !behaviour.silent && stream.write_all(format!("{reply}\n").as_bytes()).is_err() {
                return;
            }
        }
    }
}

/// A client under test: greets the peer at `url`, pings, and reports the reply.
pub fn client(url: &str) -> String {
    let address = url
        .strip_prefix("echo://")
        .and_then(|rest| rest.split('/').next())
        .unwrap();
    ping(&mut TcpStream::connect(address).unwrap())
}

/// Greets, pings, and returns the reply.
pub fn ping(stream: &mut (impl Read + Write)) -> String {
    stream.write_all(b"HELLO\n").unwrap();
    assert_eq!(line(stream), "WELCOME");
    stream.write_all(b"ping\n").unwrap();
    line(stream)
}

fn line(stream: &mut impl Read) -> String {
    let mut line = Vec::new();
    let mut byte = [0];
    while stream.read(&mut byte).unwrap() == 1 && byte[0] != b'\n' {
        line.push(byte[0]);
    }
    String::from_utf8(line).unwrap()
}

/// Serves every connection on loopback, each on a thread of its own, returning the server's address.
#[cfg(feature = "runner")]
pub fn serve_each(behaviour: Behaviour) -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            thread::spawn(move || {
                if behaviour.truncates {
                    let _ = stream.write_all(b"partial");
                } else {
                    converse(&mut stream, behaviour);
                }
            });
        }
    });
    address
}
