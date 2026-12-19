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
/// 缓冲策略：64KB 一块（≈2s@256kbps），起播只等首块；读空了就按当前 offset 重新发 Range 请求。
/// 首块在初始化时与「探测总长度」合并成一次请求，省掉一次往返、降低切歌起播延迟。
const CHUNK: usize = 64 * 1024;

pub struct HttpSource {
    client: reqwest::blocking::Client,
    url: String,
    pos: u64,
    len: Option<u64>,
    buf: Vec<u8>,
    buf_start: u64,
}

impl HttpSource {
    pub fn new(url: &str) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(8))
            .build()
            .map_err(|e| format!("创建 HTTP 客户端失败：{e}"))?;
        let mut src = Self {
            client,
            url: url.to_string(),
            pos: 0,
            len: None,
            buf: Vec::new(),
            buf_start: 0,
        };
        src.prime();
        Ok(src)
    }

    /// 首次请求：一次拿到总长度（Content-Range）与首块音频数据
    fn prime(&mut self) {
        let resp = self
            .client
            .get(&self.url)
            .header("Range", format!("bytes=0-{}", CHUNK - 1))
            .send();
        let Ok(mut resp) = resp else { return };
        let status = resp.status();
        if let Some(total) = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok())
        {
            self.len = Some(total);
        } else if status.is_success() {
            self.len = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
        }
        if !(status.is_success() || status.as_u16() == 206) {
            return;
        }
        let mut chunk = vec![0u8; CHUNK];
        let mut read = 0usize;
        while read < CHUNK {
            match resp.read(&mut chunk[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(_) => break,
            }
        }
        if read > 0 {
            chunk.truncate(read);
            self.buf = chunk;
            self.buf_start = 0;
        }
    }

    fn refill(&mut self) -> io::Result<()> {
        self.buf.clear();
        self.buf_start = self.pos;

        let mut resp = self
            .client
            .get(&self.url)
            .header("Range", format!("bytes={}-", self.pos))
            .send()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

        let status = resp.status();
        if !(status.is_success() || status.as_u16() == 206) {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("音频请求失败：HTTP {status}"),
            ));
        }

        // 服务端忽略 Range 时（200 + 全量），把 pos 之前的字节读掉，保持偏移正确
        if status.as_u16() == 200 && self.pos > 0 {
            let mut skip = self.pos;
            let mut sink = vec![0u8; 64 * 1024];
            while skip > 0 {
                let want = (skip as usize).min(sink.len());
                match resp.read(&mut sink[..want]) {
                    Ok(0) => break,
                    Ok(n) => skip -= n as u64,
                    Err(e) => return Err(e),
                }
            }
        }

        let mut chunk = vec![0u8; CHUNK];
        let mut read = 0usize;
        while read < CHUNK {
            match resp.read(&mut chunk[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(e) => return Err(e),
            }
        }
        if read == 0 {
            return Ok(());
        }
        chunk.truncate(read);
        self.buf = chunk;
        Ok(())
    }
}

impl Read for HttpSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if let Some(len) = self.len {
            if self.pos >= len {
                return Ok(0);
            }
        }
        let in_buf = !self.buf.is_empty()
            && self.pos >= self.buf_start
            && self.pos < self.buf_start + self.buf.len() as u64;
        if !in_buf {
            self.refill()?;
            if self.buf.is_empty() {
                return Ok(0);
            }
        }
        let offset = (self.pos - self.buf_start) as usize;
        let n = out.len().min(self.buf.len() - offset);
        out[..n].copy_from_slice(&self.buf[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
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
        self.pos = target.max(0) as u64;
        Ok(self.pos)
    }
}

impl MediaSource for HttpSource {
    fn is_seekable(&self) -> bool {
        true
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
