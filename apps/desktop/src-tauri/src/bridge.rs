//! How `narai --mcp` reaches the running app: a named pipe on Windows, a Unix socket on Linux.
//! One line in, one line out. Nothing here listens on the network.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

#[cfg(unix)]
#[path = "bridge_unix.rs"]
mod sys;
#[cfg(windows)]
#[path = "bridge_windows.rs"]
mod sys;

pub use sys::{Stream, addresses, connect, start};

/// The longest request taken; a longer line closes the connection.
pub const LIMIT: usize = 1 << 20;
/// An answer can list every task, so it may be longer than a request.
const ANSWER_LIMIT: usize = 16 * LIMIT;
const MAX_CONNECTIONS: usize = 4;

/// The answer to one line, None for none.
pub type Handler = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// One line of at most `limit` bytes. None when the other side closed or sent too much.
pub fn read_line(from: &mut impl BufRead, limit: usize) -> Option<String> {
    let mut line = Vec::new();
    Read::take(from, limit as u64 + 1)
        .read_until(b'\n', &mut line)
        .ok()?;
    if line.pop() != Some(b'\n') {
        return None;
    }
    String::from_utf8(line).ok()
}

/// Send one line and wait for the answer, "" when there is none.
pub fn ask(stream: &Stream, line: &str) -> io::Result<String> {
    let mut to = stream;
    to.write_all(format!("{line}\n").as_bytes())?;
    read_line(&mut BufReader::new(stream), ANSWER_LIMIT)
        .ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
}

fn serve(stream: &Stream, handler: &Handler) {
    let mut from = BufReader::new(stream);
    while let Some(line) = read_line(&mut from, LIMIT) {
        let mut reply = handler(&line).unwrap_or_default();
        reply.push('\n');
        let mut to = stream;
        if to.write_all(reply.as_bytes()).is_err() {
            break;
        }
    }
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    open: Mutex<Vec<Arc<Stream>>>,
}

impl Shared {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Wait while every place is taken. False when told to stop.
    fn wait_for_room(&self) -> bool {
        while !self.stopped() && self.open.lock().unwrap().len() >= MAX_CONNECTIONS {
            std::thread::sleep(Duration::from_millis(20));
        }
        !self.stopped()
    }

    /// Serve a connection on its own thread, so a silent one blocks nobody.
    fn serve(self: &Arc<Self>, stream: Stream, handler: Handler) {
        let stream = Arc::new(stream);
        self.open.lock().unwrap().push(stream.clone());
        let place = Place(self.clone(), stream);
        std::thread::spawn(move || serve(&place.1, &handler));
    }
}

/// Gives the place back however the thread ends.
struct Place(Arc<Shared>, Arc<Stream>);

impl Drop for Place {
    fn drop(&mut self) {
        let mut open = self.0.open.lock().unwrap();
        open.retain(|s| !Arc::ptr_eq(s, &self.1));
    }
}

/// Listens until dropped.
pub struct Listener {
    shared: Arc<Shared>,
    accept: JoinHandle<()>,
    address: PathBuf,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // Woken until it is gone: one wake can land on an instance that was just taken. Bounded,
        // because this can run on the main thread.
        for _ in 0..400 {
            if self.accept.is_finished() {
                break;
            }
            sys::wake(&self.address);
            std::thread::sleep(Duration::from_millis(5));
        }
        // shortcut: a call that is still running keeps its connection until it answers; waiting
        // for it here could deadlock, since an action may need the main thread.
        for _ in 0..40 {
            {
                let open = self.shared.open.lock().unwrap();
                if open.is_empty() {
                    break;
                }
                open.iter().for_each(|s| sys::cancel(s));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn unused() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let name = format!(
            "narai-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        );
        addresses(&name, &std::env::temp_dir().join(&name))
            .unwrap()
            .remove(0)
    }

    fn echo() -> Handler {
        Arc::new(|line| (line != "quiet").then(|| format!("got {line}")))
    }

    #[test]
    fn a_line_has_a_limit() {
        let read = |text: &str| read_line(&mut text.as_bytes(), 4);
        assert_eq!(read("abcd\n"), Some("abcd".to_string()));
        assert_eq!(read("abcde\n"), None);
        assert_eq!(read("abc"), None);
    }

    #[test]
    fn a_call_goes_through_beside_a_silent_client() {
        let at = unused();
        let _listening = start(&at, echo()).unwrap();
        let _silent = connect(&at).unwrap();
        let second = connect(&at).unwrap();
        assert_eq!(ask(&second, "one").unwrap(), "got one");
        assert_eq!(ask(&second, "quiet").unwrap(), "");
    }

    #[test]
    fn more_than_four_wait_their_turn() {
        let at = unused();
        let _listening = start(&at, echo()).unwrap();
        let held: Vec<_> = (0..MAX_CONNECTIONS)
            .map(|_| {
                let c = connect(&at).unwrap();
                assert_eq!(ask(&c, "in").unwrap(), "got in");
                c
            })
            .collect();
        let at2 = at.clone();
        let fifth = std::thread::spawn(move || ask(&connect(&at2).unwrap(), "five").unwrap());
        std::thread::sleep(Duration::from_millis(200));
        assert!(!fifth.is_finished());
        drop(held);
        assert_eq!(fifth.join().unwrap(), "got five");
    }

    #[test]
    fn an_oversized_line_closes_the_connection() {
        let at = unused();
        let _listening = start(&at, echo()).unwrap();
        let c = connect(&at).unwrap();
        assert!(ask(&c, &"x".repeat(LIMIT + 1)).is_err());
        assert_eq!(ask(&connect(&at).unwrap(), "next").unwrap(), "got next");
    }

    #[test]
    fn stopping_closes_everything_and_frees_the_name() {
        let at = unused();
        let listening = start(&at, echo()).unwrap();
        let silent = connect(&at).unwrap();
        assert_eq!(ask(&silent, "hi").unwrap(), "got hi");
        drop(listening);
        assert!(ask(&silent, "again").is_err());
        assert!(connect(&at).is_err());
        let _again = start(&at, echo()).unwrap();
        assert_eq!(ask(&connect(&at).unwrap(), "back").unwrap(), "got back");
    }

    #[test]
    fn a_name_in_use_is_not_shared() {
        let at = unused();
        let _first = start(&at, echo()).unwrap();
        assert!(start(&at, echo()).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn only_this_user_may_open_the_pipe() {
        let at = unused();
        let _listening = start(&at, echo()).unwrap();
        let part = windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
        let sddl = sys::sddl(&connect(&at).unwrap(), part).unwrap();
        let mine = sys::my_sddl(part).unwrap();
        let user = mine.rsplit(';').next().unwrap();
        assert!(sddl.starts_with("D:P"), "{sddl}");
        assert_eq!(sddl.matches('(').count(), 1, "{sddl}");
        assert!(sddl.ends_with(&format!(";;;{user}")), "{sddl}");
        assert!(
            at.to_string_lossy()
                .ends_with(&sys::current_user().unwrap())
        );
    }
}
