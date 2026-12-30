//! Checks that the standard library works on the console: see `docs/RUNTIME.md`.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::io::{IoSlice, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};

use conchiglia_core::cloud::{Secret, compress, decompress};
use conchiglia_core::store::{modified, write_atomic};

unsafe extern "C" {
    fn runtime_start() -> bool;
    fn runtime_network() -> bool;
    fn runtime_entropy(data: *const u8, len: usize);
    /// Of calico. It goes around the cache of the file system.
    fn blkDevReadSectors(device: u32, buffer: *mut u8, first: u32, count: u32) -> bool;
    fn runtime_short_name(path: *const c_char, out: *mut c_char) -> bool;
}

/// How many entries of folders on the card begin with this. Only looks at its first 6 MB, and
/// only in an emulator, whose card is empty.
fn entries(name: &[u8]) -> usize {
    const SECTORS: u32 = 32;
    #[repr(align(32))]
    struct Buffer([u8; 512 * SECTORS as usize]);
    let mut buffer = Box::new(Buffer([0; _]));
    let mut found = 0;
    for piece in 0..400 {
        // SAFETY: the buffer is aligned, and has room for as many sectors.
        let is_read = unsafe {
            let buffer = buffer.0.as_mut_ptr();
            blkDevReadSectors(0, buffer, piece * SECTORS, SECTORS)
        };
        assert!(is_read);
        let entries = buffer.0.chunks(32);
        found += entries.filter(|entry| entry.starts_with(name)).count();
    }
    found
}

fn check(name: &str, is_ok: bool) {
    println!("@@ {} {name}", if is_ok { "ok  " } else { "FAIL" });
}

fn main() {
    // The stack of the main thread has 16 KB: everything else needs another one.
    let app = thread::Builder::new().stack_size(256 * 1024).spawn(run);
    app.unwrap().join().unwrap();
    println!("@@ END");
    loop {
        thread::sleep(Duration::from_secs(1));
    }
}

fn spawn<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> thread::JoinHandle<T> {
    // Without a size, the standard library asks for 2 MB.
    thread::Builder::new()
        .stack_size(32 * 1024)
        .spawn(run)
        .unwrap()
}

fn run() {
    // SAFETY: called once, before anything that needs them.
    let has_card = unsafe { runtime_start() };
    check("card", has_card);
    let root = if Path::new("sd:/").is_dir() {
        "sd:/"
    } else {
        "fat:/"
    };

    let begin = Instant::now();
    for i in 0..1_000_000 {
        std::hint::black_box(i);
    }
    check("clock", begin.elapsed().as_millis() > 0);

    let map: HashMap<_, _> = (0..100).map(|i| (format!("k{i}"), i)).collect();
    check("hash map", map["k42"] == 42);

    let total = Arc::new(Mutex::new(0));
    let threads: Vec<_> = (1..=4)
        .map(|i| {
            let total = total.clone();
            spawn(move || *total.lock().unwrap() += i)
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    check("threads", *total.lock().unwrap() == 10);
    // Nobody waits for these. Together they need more memory than there is.
    let has_room = (0..200).all(|_| {
        let thread = thread::Builder::new().stack_size(64 * 1024).spawn(|| ());
        thread::sleep(Duration::from_millis(1));
        thread.is_ok()
    });
    check("memory of threads", has_room);

    let pair = Arc::new((Mutex::new(false), Condvar::new()));
    let other = pair.clone();
    let thread = spawn(move || {
        *other.0.lock().unwrap() = true;
        other.1.notify_one();
    });
    drop(pair.1.wait_while(pair.0.lock().unwrap(), |ready| !*ready));
    thread.join().unwrap();
    check("signals", true);

    let (sender, receiver) = mpsc::channel();
    let thread = spawn(move || sender.send(5).unwrap());
    check("channels", receiver.recv() == Ok(5));
    thread.join().unwrap();

    let (_sender, receiver) = mpsc::channel::<u8>();
    let begin = Instant::now();
    let result = receiver.recv_timeout(Duration::from_millis(250));
    let took = begin.elapsed().as_millis();
    check("time limits", result.is_err() && (250..300).contains(&took));

    let begin = Instant::now();
    thread::sleep(Duration::from_millis(300));
    check("sleep", (300..350).contains(&begin.elapsed().as_millis()));
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();
    check("date", now.as_secs() > 1_700_000_000);

    let folder = Path::new(root).join("smoke/Perché");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("note.json");
    write_atomic(&file, b"{}").unwrap();
    write_atomic(&file, b"{\"a\":1}").unwrap();
    check("files", fs::read(&file).unwrap() == b"{\"a\":1}");
    let moved = folder.with_file_name("moved.json");
    let _ = fs::remove_file(&moved);
    fs::rename(&file, &moved).unwrap();
    let names = fs::read_dir(Path::new(root).join("smoke")).unwrap();
    let mut names: Vec<_> = names
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    check("folders", names == ["Perché", "moved.json"]);
    check("missing files", !file.exists());
    if root == "fat:/" {
        // On the card itself, as after turning the console off.
        let file = Path::new(root).join("card.txt");
        fs::write(&file, [1; 600]).unwrap();
        let is_written = entries(b"CARD    TXT") == 1;
        fs::rename(&file, file.with_file_name("moved.txt")).unwrap();
        let is_moved = entries(b"CARD    TXT") == 0 && entries(b"MOVED   TXT") == 1;
        fs::remove_file(file.with_file_name("moved.txt")).unwrap();
        let is_removed = entries(b"MOVED   TXT") == 0;
        check(
            "nothing waits to be written",
            is_written && is_moved && is_removed,
        );
    }
    let age = now.as_secs().abs_diff(modified(&moved));
    check("dates of files", age < 60);

    let short_name = |name: &str| {
        let file = Path::new(root).join("smoke").join(name);
        fs::write(&file, name).unwrap();
        let path = CString::new(file.to_str().unwrap()).unwrap();
        let mut short = [0; 13];
        // SAFETY: the path ends with a zero, and there is room for the name.
        let is_found = unsafe { runtime_short_name(path.as_ptr(), short.as_mut_ptr()) };
        fs::remove_file(&file).unwrap();
        // SAFETY: the function writes the zero at the end, and the array begins as zeros.
        let short = unsafe { CStr::from_ptr(short.as_ptr()) };
        is_found.then(|| short.to_str().unwrap().to_owned())
    };
    let is_right = short_name("A long name.nds").as_deref() == Some("ALONGN~1.NDS");
    check(
        "short names",
        is_right && short_name("GAME.NDS").as_deref() == Some("GAME.NDS"),
    );

    let begin = Instant::now();
    let data = vec![7; 512 * 1024];
    check("compression", decompress(&compress(&data, 6)) == Some(data));
    println!(
        "@@ 512 KB compressed and back in {} ms",
        begin.elapsed().as_millis()
    );
    let signature = Secret::new("abcd-efgh").sign_request("PUT", "/v1/saves/nds:A/0", "n", b"body");
    check(
        "signature",
        signature == "e0b61df9b6e814bdd8bee55d322bb7920e3c689d7ab6af799f0ea147bf3fea40",
    );

    let seed = now.as_nanos().to_le_bytes();
    // SAFETY: the pointer and the length are those of the array.
    unsafe { runtime_entropy(seed.as_ptr(), seed.len()) };
    // SAFETY: called once.
    let is_online = unsafe { runtime_network() };
    check("network", is_online);
    if is_online {
        check(
            "names",
            "example.com:80"
                .to_socket_addrs()
                .is_ok_and(|mut a| a.next().is_some()),
        );
        // The computer that runs the emulator: `runtime/emulator.sh` serves a file there.
        let ask = || {
            let mut stream = TcpStream::connect("10.64.0.1:18080")?;
            let request = b"GET /answer.txt HTTP/1.0\r\n\r\n";
            let pieces = [IoSlice::new(&request[..10]), IoSlice::new(&request[10..])];
            let sent = stream.write_vectored(&pieces)?;
            stream.write_all(&request[sent..])?;
            let mut text = String::new();
            stream.read_to_string(&mut text)?;
            std::io::Result::Ok(text)
        };
        // More than there can be at once: they must be closed for real.
        let is_right =
            |a: std::io::Result<String>| a.is_ok_and(|a| a.ends_with("hello from the host\n"));
        check("http", (0..20).all(|_| is_right(ask())));
    }
}
