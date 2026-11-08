#![cfg(all(feature = "net", any(target_os = "linux", target_os = "android")))]
use std::io::{IoSlice, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::Command;

#[test]
fn tcp_vectored_writes_preserve_prefixes_and_return_broken_pipe() {
    let mode = match std::env::var("MIO_SIGPIPE_CASE") {
        Ok(mode) => mode,
        Err(_) => {
            for mode in ["owned", "borrowed"] {
                let output = Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "tcp_vectored_writes_preserve_prefixes_and_return_broken_pipe",
                        "--nocapture",
                    ])
                    .env("MIO_SIGPIPE_CASE", mode)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{mode}: {}\n{}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            return;
        }
    };
    // Only this isolated child changes its disposition. An embedding host may retain SIG_DFL.
    assert_ne!(
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) },
        libc::SIG_ERR
    );
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut peer, _) = listener.accept().unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    socket.set_nonblocking(true).unwrap();
    let mut socket = mio::net::TcpStream::from_std(socket);
    let buffers = vec![IoSlice::new(b"x"); libc::UIO_MAXIOV as usize + 1];
    let sent = if mode == "owned" {
        socket.write_vectored(&buffers)
    } else {
        (&socket).write_vectored(&buffers)
    }
    .unwrap();
    assert_eq!(sent, libc::UIO_MAXIOV as usize);
    let mut received = vec![0; sent];
    peer.read_exact(&mut received).unwrap();
    assert!(received.iter().all(|byte| *byte == b'x'));
    socket.shutdown(Shutdown::Write).unwrap();
    for empty in [&[][..], &[IoSlice::new(b""), IoSlice::new(b"")][..]] {
        let sent = if mode == "owned" {
            socket.write_vectored(empty)
        } else {
            (&socket).write_vectored(empty)
        }
        .unwrap();
        assert_eq!(sent, 0);
    }
    let buffers = [IoSlice::new(b"left"), IoSlice::new(b"right")];
    let error = if mode == "owned" {
        socket.write_vectored(&buffers)
    } else {
        (&socket).write_vectored(&buffers)
    }
    .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::BrokenPipe);
}
