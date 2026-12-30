//! A small Conchiglia Cloud, in the same process as the tests. It follows
//! [`PROTOCOL.md`](https://github.com/getconchiglia/conchiglia-cloud/blob/main/PROTOCOL.md),
//! and can fail when it is told to.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use conchiglia_core::cloud::{
    Download, Marks, NONCE_HEADER, News, SIGNATURE_HEADER, Save, Secret, Upload, compress,
    decompress, hash, patch,
};

pub const TOKEN: &str = "abcd-efgh";

/// Where a connection breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Break {
    /// The request never arrives.
    Before,
    /// The server does what it is asked, but the answer never arrives.
    After,
    /// Half of the answer arrives.
    Within,
}

/// All that it remembers.
#[derive(Default)]
pub struct Memory {
    /// The revisions of each save, with the data. A deletion has none.
    pub saves: BTreeMap<String, Vec<(Save, Vec<u8>)>>,
    pub cheats: Option<Vec<u8>>,
    /// The method and the path of each request.
    pub requests: Vec<String>,
    /// The request that fails, counting from now on, and how. All those after it fail too.
    pub failure: Option<(usize, Break)>,
    /// How long each answer takes.
    pub delay: Duration,
    changes: u64,
}

impl Memory {
    /// The last revision of a save.
    pub fn last(&self, key: &str) -> Option<&(Save, Vec<u8>)> {
        self.saves.get(key)?.last()
    }

    /// As another device would do.
    pub fn put(&mut self, key: &str, data: &[u8], modified: u64) {
        let name = self.last(key).map(|(save, _)| save.name.clone());
        let revisions = self.saves.entry(key.to_owned()).or_default();
        let save = Save {
            key: key.to_owned(),
            revision: revisions.len() as u64 + 1,
            modified,
            hash: if data.is_empty() {
                String::new()
            } else {
                hash(data)
            },
            name: name.unwrap_or_default(),
        };
        revisions.push((save, data.to_vec()));
        self.changes += 1;
    }

    fn answer(&mut self, now: u64, method: &str, path: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let json = |value| (200, serde_json::to_vec(&value).unwrap());
        let parts: Vec<_> = path.split('/').skip(1).collect();
        match (method, &parts[..]) {
            ("GET", ["v2", "changes", mark]) => {
                let news = News {
                    now,
                    mark: self.mark(),
                    all: *mark != self.mark(),
                    saves: match *mark == self.mark() {
                        true => Vec::new(),
                        false => self
                            .saves
                            .values()
                            .map(|r| r[r.len() - 1].0.clone())
                            .collect(),
                    },
                };
                (200, compress(&serde_json::to_vec(&news).unwrap(), 6))
            }
            ("GET", ["v2", "saves", key, revision, from]) => {
                let revisions = &self.saves[*key];
                let get = |number: &str| {
                    let number: u64 = number.parse().unwrap();
                    revisions.iter().find(|(save, _)| save.revision == number)
                };
                let Some((_, new)) = get(revision) else {
                    return (404, Vec::new());
                };
                let (from, data) = match get(from) {
                    Some((save, old)) => (save.revision, patch::diff(old, new)),
                    None => (0, new.clone()),
                };
                let mut answer = serde_json::to_vec(&Download { from }).unwrap();
                answer.push(b'\n');
                answer.extend(compress(&data, 6));
                (200, answer)
            }
            ("PUT", ["v2", "saves", key, base]) => {
                let end = body.iter().position(|b| *b == b'\n').unwrap();
                let head: Upload = serde_json::from_slice(&body[..end]).unwrap();
                let data = decompress(&body[end + 1..]).unwrap();
                if !self.is_last(key, base) {
                    let last = self.last(key).map(|(save, _)| save);
                    return (409, serde_json::to_vec(&last).unwrap());
                }
                let data = match head.from {
                    0 => data,
                    from => {
                        let old = &self.saves[*key][from as usize - 1].1;
                        patch::apply(old, &data).unwrap()
                    }
                };
                if hash(&data) != head.hash {
                    return (400, Vec::new());
                }
                let before = self.mark();
                self.put(key, &data, head.modified.min(now));
                if let Some(name) = head.name {
                    self.saves.get_mut(*key).unwrap().last_mut().unwrap().0.name = name;
                }
                json(self.done(key, before))
            }
            ("DELETE", ["v2", "saves", key, base]) => {
                if !self.is_last(key, base) {
                    let last = self.last(key).map(|(save, _)| save);
                    return (409, serde_json::to_vec(&last).unwrap());
                }
                let before = self.mark();
                self.put(key, &[], now);
                json(self.done(key, before))
            }
            ("PUT", ["v2", "names", key]) => {
                let Some(revisions) = self.saves.get_mut(*key) else {
                    return (404, Vec::new());
                };
                revisions.last_mut().unwrap().0.name = String::from_utf8(body.to_vec()).unwrap();
                let before = self.mark();
                self.changes += 1;
                let mark = self.mark();
                json(serde_json::to_value(Marks { before, mark }).unwrap())
            }
            ("GET", ["v3", "cheats", _]) => match &self.cheats {
                Some(section) => (200, compress(section, 6)),
                None => (404, Vec::new()),
            },
            _ => (404, Vec::new()),
        }
    }

    fn mark(&self) -> String {
        format!("{:08x}", self.changes)
    }

    fn is_last(&self, key: &str, base: &str) -> bool {
        let last = self.last(key).map_or(0, |(save, _)| save.revision);
        last.to_string() == *base
    }

    fn done(&self, key: &str, before: String) -> serde_json::Value {
        let (save, _) = self.last(key).unwrap();
        serde_json::json!({
            "revision": save.revision,
            "modified": save.modified,
            "before": before,
            "mark": self.mark(),
        })
    }
}

pub struct Server {
    pub address: SocketAddr,
    memory: Arc<Mutex<Memory>>,
}

impl Server {
    /// `now` is what its clock says.
    pub fn new(now: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            address: listener.local_addr().unwrap(),
            memory: Arc::default(),
        };
        let memory = server.memory.clone();
        // It ends together with the tests.
        thread::spawn(move || {
            for stream in listener.incoming() {
                // A connection that breaks is no reason to stop.
                let _ = serve(&memory, now, stream.unwrap());
            }
        });
        server
    }

    pub fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap()
    }
}

/// Answers the requests of a connection until it is closed.
fn serve(memory: &Mutex<Memory>, now: u64, mut stream: TcpStream) -> std::io::Result<()> {
    let secret = Secret::new(TOKEN);
    let mut reader = BufReader::new(stream.try_clone()?);
    loop {
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                return Ok(());
            }
            match line.trim_end() {
                "" => break,
                line => head.push(line.to_owned()),
            }
        }
        let header = |name: &str| {
            let mut fields = head.iter().filter_map(|line| line.split_once(": "));
            let field = fields.find(|(n, _)| n.eq_ignore_ascii_case(name));
            field.map(|(_, value)| value).unwrap_or_default()
        };
        let mut body = vec![0; header("Content-Length").parse().unwrap()];
        reader.read_exact(&mut body)?;
        let mut words = head[0].split(' ');
        let (method, path) = (words.next().unwrap(), words.next().unwrap());

        let delay = memory.lock().unwrap().delay;
        thread::sleep(delay);
        let mut memory = memory.lock().unwrap();
        memory.requests.push(format!("{method} {path}"));
        let failure = match &mut memory.failure {
            Some((0, how)) => Some(*how),
            Some((left, _)) => {
                *left -= 1;
                None
            }
            None => None,
        };
        if failure == Some(Break::Before) {
            return Ok(());
        }
        let (nonce, signature) = (header(NONCE_HEADER), header(SIGNATURE_HEADER));
        let (status, answer, signature) =
            if secret.is_request(signature, method, path, nonce, &body) {
                let (status, answer) = memory.answer(now, method, path, &body);
                let signature = secret.sign_response(nonce, status, &answer);
                (status, answer, signature)
            } else {
                (401, Vec::new(), String::new())
            };
        drop(memory);
        let mut bytes = format!(
            "HTTP/1.1 {status} Status\r\nContent-Length: {}\r\n{SIGNATURE_HEADER}: {signature}\r\n\r\n",
            answer.len()
        )
        .into_bytes();
        bytes.extend(answer);
        match failure {
            Some(Break::After) => return Ok(()),
            Some(_) => return stream.write_all(&bytes[..bytes.len() - bytes.len() / 3]),
            None => stream.write_all(&bytes)?,
        }
    }
}
