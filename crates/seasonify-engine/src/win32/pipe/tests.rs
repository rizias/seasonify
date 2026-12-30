use super::*;
use seasonify_ipc::{read_frame, write_frame};
use std::fs::{File, OpenOptions};
use std::time::{Duration, Instant};

struct EchoHandler;
impl PipeHandler for EchoHandler {
    fn handle_request(&self, _conn_id: u64, raw_json: &[u8]) -> Vec<u8> {
        raw_json.to_vec()
    }
    fn on_client_disconnected(&self, _conn_id: u64) {}
}

fn open_pipe_with_busy_retry(pipe_name: &str, deadline: Duration) -> File {
    let start = Instant::now();
    loop {
        match OpenOptions::new().read(true).write(true).open(pipe_name) {
            Ok(f) => return f,
            Err(e) if start.elapsed() < deadline && e.raw_os_error() == Some(231) => {
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("failed to open pipe within {deadline:?}: {e}"),
        }
    }
}

#[test]
fn v04_named_pipe_accepts_second_concurrent_client_without_timeout() {
    let pipe_name = format!(r"\\.\pipe\Seasonify.Test.Concurrent.{}", std::process::id());
    let mut server = NamedPipeServer::try_start(pipe_name.clone(), Arc::new(EchoHandler)).unwrap();

    let dup_start = Instant::now();
    let dup_res = NamedPipeServer::try_start(pipe_name.clone(), Arc::new(EchoHandler));
    assert!(dup_res.is_err(), "duplicate pipe bind must return Err");
    assert!(
        dup_start.elapsed() < Duration::from_millis(350),
        "duplicate pipe bind must fail fast, took {:?}",
        dup_start.elapsed()
    );

    let mut c1 = open_pipe_with_busy_retry(&pipe_name, Duration::from_millis(500));
    write_frame(&mut c1, br#"{"c":1}"#).unwrap();
    assert_eq!(read_frame(&mut c1).unwrap(), br#"{"c":1}"#);

    let mut c2 = open_pipe_with_busy_retry(&pipe_name, Duration::from_millis(500));
    write_frame(&mut c2, br#"{"c":2}"#).unwrap();
    assert_eq!(read_frame(&mut c2).unwrap(), br#"{"c":2}"#);

    let shut_start = Instant::now();
    server.shutdown();
    assert!(
        shut_start.elapsed() < Duration::from_secs(1),
        "shutdown must cancel overlapped client reads cleanly in <1s"
    );
    drop(c2);
    drop(c1);
}
