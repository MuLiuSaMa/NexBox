use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

/// 可寻址的 HTTP 音频源（给 symphonia 当 `MediaSource` 用）。
///
/// 走的是本地音频代理 `http://127.0.0.1:<port>/audio?url=...`：
/// Referer、Cookie、Range 透传都由代理负责，播放器只管读字节。
///
/// 关键策略（修复网易云在线流「播着卡住 / 播到一半当播完切歌 / 拖动后卡死」）：
/// 1. 单条流顺序读：一次 `bytes={pos}-` 拿到响应后持续读取，不再每 64KB 重开一次 HTTP 连接；
/// 2. 惰性重开 + no-op seek 复用：只有 `seek` 改变偏移或连接断开才重开，位置查询/原地 seek 不断流；
/// 3. 服务端忽略 Range（200）时按 `stream_pos` 顺序读，绝不每块从头丢弃重下；非 206 时不虚报可字节 seek；
/// 4. 提前 EOF / 读超时在有限次数内按当前字节偏移重连续传；只有真实到末尾才返回 `Ok(0)`，
///    避免 symphonia 把网络断流误判成 EOF（`music:ended`）直接切下一首；
/// 5. reqwest 0.11 blocking 的 `timeout` 按单次 `read()` 计时：既是 TTFB 超时也是单次读取停滞超时，
///    长曲目持续有数据不会被总时长掐断；强制 HTTP/1.1 规避 Clash TUN fake-IP 下 HTTP/2 流式中断。
pub struct HttpSource {
    client: reqwest::blocking::Client,
    url: String,
    /// 逻辑字节位置（对外 `Seek`/`Read` 视角）。
    pos: u64,
    /// 当前打开的响应流下一字节对应的资源字节位置（顺序读时恒等于 `pos`）。
    stream_pos: u64,
    len: Option<u64>,
    ranges_ok: bool,
    resp: Option<reqwest::blocking::Response>,
    clean_eof: bool,
}

const HTTP_READ_TIMEOUT: Duration = Duration::from_secs(10);
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_READ_RECONNECTS: u32 = 3;
const MAX_READ_RETRY_WINDOW: Duration = Duration::from_secs(16);
const AUDIO_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

fn content_range_total(resp: &reqwest::blocking::Response) -> Option<u64> {
    resp.headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit('/').next())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
}

fn content_length_total(resp: &reqwest::blocking::Response) -> Option<u64> {
    resp.headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
}

impl HttpSource {
    pub fn new(url: &str) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .http1_only()
            .timeout(HTTP_READ_TIMEOUT)
            .connect_timeout(HTTP_CONNECT_TIMEOUT)
            .build()
            .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))?;
        let mut src = Self {
            client,
            url: url.to_string(),
            pos: 0,
            stream_pos: 0,
            len: None,
            ranges_ok: true,
            resp: None,
            clean_eof: false,
        };
        // 起播先建首条流：同时拿到总长度（Content-Range）与可立即读取的首批字节。
        src.open_stream(0).map_err(|e| e.to_string())?;
        Ok(src)
    }

    /// 在资源字节偏移 `at` 处打开新响应流。
    /// 返回 `Ok(true)` 表示流就绪且下一字节正是 `at`；`Ok(false)` 表示已到干净末尾（含越界 416）。
    fn open_stream(&mut self, at: u64) -> io::Result<bool> {
        self.resp = None;
        let resp = self
            .client
            .get(&self.url)
            .header("User-Agent", AUDIO_UA)
            .header("Range", format!("bytes={at}-"))
            .send()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, format!("音频请求失败：{e}")))?;

        let mut resp = resp;
        let status = resp.status();
        if status.as_u16() == 416 {
            if self.len.map_or(true, |len| at >= len) {
                self.clean_eof = true;
                self.stream_pos = at;
                return Ok(false);
            }
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("音频请求失败：HTTP {status}"),
            ));
        }
        if !(status.is_success() || status.as_u16() == 206) {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("音频请求失败：HTTP {status}"),
            ));
        }

        if status.as_u16() == 206 {
            self.ranges_ok = true;
            if let Some(total) = content_range_total(&resp) {
                self.len = Some(total);
            }
            self.stream_pos = at;
        } else {
            // 200：服务端忽略 Range，body 从第 0 字节开始（Content-Length 是整文件长度）。
            if at > 0 {
                self.ranges_ok = false;
            }
            if let Some(cl) = content_length_total(&resp) {
                self.len = Some(cl);
            }
            self.stream_pos = 0;
            if at > 0 {
                let mut remaining = at;
                let mut sink = [0u8; 32 * 1024];
                while remaining > 0 {
                    let want = remaining.min(sink.len() as u64) as usize;
                    match resp.read(&mut sink[..want]) {
                        Ok(0) => {
                            self.stream_pos = at - remaining;
                            self.clean_eof = true;
                            self.resp = None;
                            return Ok(false);
                        }
                        Ok(n) => remaining -= n as u64,
                        Err(e) => return Err(e),
                    }
                }
                self.stream_pos = at;
            }
        }

        self.clean_eof = false;
        self.resp = Some(resp);
        Ok(true)
    }
}

impl Read for HttpSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.clean_eof {
            return Ok(0);
        }
        if let Some(len) = self.len {
            if self.pos >= len {
                self.clean_eof = true;
                return Ok(0);
            }
        }

        let mut retries = 0u32;
        let started = Instant::now();
        loop {
            if self.resp.is_none() || self.stream_pos != self.pos {
                match self.open_stream(self.pos) {
                    Ok(true) => {}
                    Ok(false) => return Ok(0),
                    Err(e) => {
                        retries += 1;
                        if retries > MAX_READ_RECONNECTS || started.elapsed() >= MAX_READ_RETRY_WINDOW {
                            return Err(io::Error::new(io::ErrorKind::Other, format!("音频连接失败：{e}")));
                        }
                        std::thread::sleep(Duration::from_millis(60 * retries as u64));
                        continue;
                    }
                }
            }

            let want = match self.len {
                Some(len) => out.len().min((len - self.pos) as usize),
                None => out.len(),
            };
            if want == 0 {
                self.clean_eof = true;
                return Ok(0);
            }

            let r = self.resp.as_mut().unwrap().read(&mut out[..want]);
            match r {
                Ok(0) => {
                    self.resp = None;
                    if let Some(len) = self.len {
                        if self.pos >= len {
                            self.clean_eof = true;
                            return Ok(0);
                        }
                    }
                    // 提前 EOF：不能按干净 EOF 返回给 symphonia，先按当前偏移重连续传。
                    retries += 1;
                    if retries > MAX_READ_RECONNECTS || started.elapsed() >= MAX_READ_RETRY_WINDOW {
                        if self.len.is_none() {
                            self.clean_eof = true;
                            return Ok(0);
                        }
                        return Err(io::Error::new(
                            io::ErrorKind::Other,
                            format!("音频流在 {} 字节处提前中断", self.pos),
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(60 * retries as u64));
                }
                Ok(n) => {
                    self.pos += n as u64;
                    self.stream_pos += n as u64;
                    return Ok(n);
                }
                Err(e) => {
                    self.resp = None;
                    retries += 1;
                    if retries > MAX_READ_RECONNECTS || started.elapsed() >= MAX_READ_RETRY_WINDOW {
                        // symphonia 把 UnexpectedEof 当正常播完，这里必须归一成 Other 交由上层自愈续播。
                        return Err(io::Error::new(io::ErrorKind::Other, format!("音频读取中断：{e}")));
                    }
                    std::thread::sleep(Duration::from_millis(60 * retries as u64));
                }
            }
        }
    }
}

impl Seek for HttpSource {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target: i64 = match from {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::Current(n) => self.pos as i64 + n,
            SeekFrom::End(n) => match self.len {
                Some(len) => len as i64 + n,
                None => return Err(io::Error::new(io::ErrorKind::Other, "长度未知，无法从尾部定位")),
            },
        };
        let target = target.max(0) as u64;
        // 原地 seek / 位置查询复用当前打开流，避免 symphonia 探测时反复断连重开。
        if target == self.pos && self.resp.is_some() {
            return Ok(self.pos);
        }
        self.pos = target;
        self.resp = None;
        self.clean_eof = false;
        Ok(self.pos)
    }
}

impl MediaSource for HttpSource {
    fn is_seekable(&self) -> bool {
        self.len.is_some() && self.ranges_ok
    }

    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

/// 「边写边读」的本地文件源（汽水音乐流式解密产物）。
///
/// 解密脚本一边下载加密流一边解密追加到明文文件，同时在 `<path>.meta` 写出最终总长度；
/// 读取追上当前文件末尾时短暂轮询等待更多数据，而不是把未写完当成 EOF。
/// 解密中断时脚本会写 `<path>.meta.err`，这里检测到后立即结束等待。
pub struct GrowingFile {
    file: File,
    pos: u64,
    total: u64,
    err_marker: PathBuf,
}

impl GrowingFile {
    pub fn open(path: &str) -> Result<Self, String> {
        let meta_path = PathBuf::from(format!("{path}.meta"));
        let meta_text = std::fs::read_to_string(&meta_path).map_err(|e| e.to_string())?;
        let meta: serde_json::Value = serde_json::from_str(&meta_text).map_err(|e| e.to_string())?;
        let total = meta
            .get("total")
            .and_then(|v| v.as_u64())
            .filter(|v| *v > 0)
            .ok_or_else(|| "meta 缺少 total".to_string())?;
        let file = File::open(path).map_err(|e| e.to_string())?;
        let err_marker = PathBuf::from(format!("{}.err", meta_path.to_string_lossy()));
        Ok(Self {
            file,
            pos: 0,
            total,
            err_marker,
        })
    }
}

impl Read for GrowingFile {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() || self.pos >= self.total {
            return Ok(0);
        }
        let want = (out.len() as u64).min(self.total - self.pos) as usize;
        let stalled = Instant::now();
        loop {
            let n = self.file.read(&mut out[..want])?;
            if n > 0 {
                self.pos += n as u64;
                return Ok(n);
            }
            if self.err_marker.exists() {
                return Err(io::Error::new(io::ErrorKind::Other, "汽水解密中断"));
            }
            if stalled.elapsed() > Duration::from_secs(30) {
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Seek for GrowingFile {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target: i64 = match from {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::Current(n) => self.pos as i64 + n,
            SeekFrom::End(n) => self.total as i64 + n,
        };
        self.pos = target.max(0) as u64;
        self.file.seek(SeekFrom::Start(self.pos))?;
        Ok(self.pos)
    }
}

impl MediaSource for GrowingFile {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.total)
    }
}

#[cfg(test)]
mod tests {
    use super::HttpSource;
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::Duration;

    struct Server {
        port: u16,
        requests: Arc<AtomicUsize>,
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            let _ = TcpStream::connect(("127.0.0.1", self.port));
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    fn read_headers(stream: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        loop {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn range_start(req: &str) -> u64 {
        req.lines()
            .find(|l| l.to_ascii_lowercase().starts_with("range:"))
            .and_then(|l| l.split("bytes=").nth(1))
            .and_then(|v| v.split('-').next())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0)
    }

    fn spawn_server<F>(handler: F) -> Server
    where
        F: Fn(u64, &mut TcpStream, usize) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicUsize::new(0));
        let stop_t = stop.clone();
        let req_t = requests.clone();
        let handler = Arc::new(handler);
        let handle = std::thread::spawn(move || {
            while !stop_t.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let n = req_t.fetch_add(1, Ordering::SeqCst);
                        let h = handler.clone();
                        std::thread::spawn(move || {
                            let mut stream = stream;
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                            let req = read_headers(&mut stream);
                            if req.is_empty() {
                                return;
                            }
                            let start = range_start(&req);
                            h(start, &mut stream, n);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(2)),
                }
            }
        });
        Server { port, requests, stop, handle: Some(handle) }
    }

    fn write_all_and_flush(stream: &mut TcpStream, bytes: &[u8]) {
        let _ = stream.write_all(bytes);
        let _ = stream.flush();
    }

    #[test]
    fn http_source_200_ignores_range_reads_whole_file_in_one_stream() {
        let body: Vec<u8> = (0..200_000usize).map(|i| (i % 251) as u8).collect();
        let b = body.clone();
        let srv = spawn_server(move |_start, stream, _n| {
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n",
                b.len()
            );
            write_all_and_flush(stream, header.as_bytes());
            write_all_and_flush(stream, &b);
        });
        let url = format!("http://127.0.0.1:{}/audio?url=test", srv.port);
        let mut src = HttpSource::new(&url).expect("open http source");
        assert_eq!(super::MediaSource::byte_len(&src), Some(body.len() as u64));

        let mut got = Vec::new();
        let mut buf = [0u8; 7000];
        loop {
            let n = src.read(&mut buf).expect("sequential read ok");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got, body, "200 忽略 Range 顺序读必须字节完全一致");
        assert_eq!(srv.requests.load(Ordering::SeqCst), 1, "整段顺序播放只能建 1 条流连接");
    }

    #[test]
    fn http_source_reconnects_at_exact_offset_on_premature_eof() {
        let body: Vec<u8> = (0..300_000usize).map(|i| (i.wrapping_mul(37) % 253) as u8).collect();
        let b = body.clone();
        let srv = spawn_server(move |start, stream, n| {
            let end = b.len() as u64 - 1;
            if n == 0 {
                let cut = 50_000usize;
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes 0-{}/{}\r\nConnection: close\r\n\r\n",
                    b.len(), end, b.len()
                );
                write_all_and_flush(stream, header.as_bytes());
                write_all_and_flush(stream, &b[..cut]);
            } else {
                let header = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                    b.len() as u64 - start, start, end, b.len()
                );
                write_all_and_flush(stream, header.as_bytes());
                write_all_and_flush(stream, &b[start as usize..]);
            }
        });
        let url = format!("http://127.0.0.1:{}/audio?url=test", srv.port);
        let mut src = HttpSource::new(&url).expect("open http source");

        let mut got = Vec::new();
        let mut buf = [0u8; 8000];
        loop {
            let n = src.read(&mut buf).expect("断流重连后读取不应报错");
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        assert_eq!(got.len(), body.len(), "提前 EOF 不得当成干净 EOF 截断歌曲");
        assert_eq!(got, body, "重连续传后字节必须与原始内容完全一致");
        assert!(srv.requests.load(Ordering::SeqCst) >= 2, "应触发了断点重连");
    }

    #[test]
    fn http_source_noop_seek_reuses_open_stream() {
        let body: Vec<u8> = (0..100_000usize).map(|i| (i % 241) as u8).collect();
        let b = body.clone();
        let srv = spawn_server(move |start, stream, _n| {
            let end = b.len() as u64 - 1;
            let header = format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                b.len() as u64 - start, start, end, b.len()
            );
            write_all_and_flush(stream, header.as_bytes());
            write_all_and_flush(stream, &b[start as usize..]);
        });
        let url = format!("http://127.0.0.1:{}/audio?url=test", srv.port);
        let mut src = HttpSource::new(&url).expect("open http source");
        let mut first = vec![0u8; 10_000];
        src.read_exact(&mut first).expect("read first 10k");
        assert_eq!(first, body[..10_000]);

        let cur = src.seek(SeekFrom::Current(0)).expect("query pos");
        assert_eq!(cur, 10_000);
        src.seek(SeekFrom::Start(cur)).expect("noop seek");

        let mut next = vec![0u8; 10_000];
        src.read_exact(&mut next).expect("read next 10k");
        assert_eq!(next, body[10_000..20_000]);
        assert_eq!(srv.requests.load(Ordering::SeqCst), 1, "原地 seek/位置查询不得重开连接");
    }
}
