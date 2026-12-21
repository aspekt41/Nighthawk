//! The `nighthawk-server` program itself, started and stopped as you would.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

/// The program, saving in `saves`. Cargo tells tests where it built it.
fn server(saves: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nighthawk-server"));
    command.env("NIGHTHAWK_SAVE_DIR", saves).args(args);
    command
}

/// Runs the program to its end, for when it should stop by itself.
fn output(saves: &Path, args: &[&str]) -> Output {
    server(saves, args).output().unwrap()
}

/// A running server, and the port the system chose for it.
struct Running {
    child: Child,
    port: u16,
    says: BufReader<std::process::ChildStdout>,
}

/// `Drop` runs however a test ends, so a failed one leaves nothing running.
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(saves: &Path) -> Running {
    let mut command = server(saves, &["--port", "0", "--seed", "42"]);
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    let mut says = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    says.read_line(&mut first).unwrap();
    let port = first.trim().rsplit(':').next().unwrap().parse().unwrap();
    Running { child, port, says }
}

/// Sends a request by hand and returns the whole answer.
fn ask(port: u16, first_line: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "{first_line} HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn help_and_mistakes_show_the_options() {
    let saves = tempfile::tempdir().unwrap();
    let help = output(saves.path(), &["--help"]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--listen"));
    let mistake = output(saves.path(), &["--wings"]);
    assert_eq!(mistake.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&mistake.stderr).contains("unknown option"));
}

#[test]
fn a_ship_that_is_not_there_stops_it() {
    let saves = tempfile::tempdir().unwrap();
    let stopped = output(saves.path(), &["--ship", "no_such_ship"]);
    assert_eq!(stopped.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&stopped.stderr).contains("no_such_ship"));
}

#[test]
fn only_one_server_may_use_a_save_folder_or_a_port() {
    let saves = tempfile::tempdir().unwrap();
    let running = start(saves.path());
    let second = output(saves.path(), &["--port", "0"]);
    assert_eq!(second.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&second.stderr).contains("already using the saves"));

    let elsewhere = tempfile::tempdir().unwrap();
    let same_port = output(elsewhere.path(), &["--port", &running.port.to_string()]);
    assert_eq!(same_port.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&same_port.stderr).contains("can't listen on"));
}

// Asking a program to stop is different on Windows, so only on Unix.
#[cfg(unix)]
#[test]
fn a_game_is_saved_when_the_server_is_told_to_stop() {
    let saves = tempfile::tempdir().unwrap();
    let mut running = start(saves.path());
    let new_game = r#"{ "revision": 0, "act": { "new_game": { "replace": false } } }"#;
    let answer = ask(running.port, "POST /api/request", new_game);
    assert!(answer.contains(r#""is":"playing""#), "{answer}");

    let pid = running.child.id().to_string();
    assert!(Command::new("kill").arg(&pid).status().unwrap().success());
    assert!(running.child.wait().unwrap().success());
    let mut rest = String::new();
    running.says.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("Saved. Goodbye."), "{rest}");
    assert!(saves.path().join("save.json").exists());

    let again = start(saves.path());
    let title = ask(again.port, "GET /api/scene", "");
    assert!(title.contains(r#""can_continue":true"#), "{title}");
}
