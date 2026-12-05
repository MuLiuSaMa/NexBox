use std::io::{self, Read, Seek, SeekFrom};
use std::time::Duration;

use symphonia::core::io::MediaSource;

/// 可寻址的 HTTP 音频源（给 symphonia 当 `MediaSource` 用）。
///
/// 走的是本地音频代理 `http://127.0.0.1:<port>/audio?url=...`：
/// Referer、Cookie、Range 透传都由代理负责，播放器只管读字节。
///
/// 缓冲策略：512KB 一块（≈13s@320kbps），读空了就按当前 offset 重新发 Range 请求。
/// 起播延迟主要来自首块，本地回环下通常 <100ms。
const CHUNK: usize = 512 * 1024;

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
        src.probe_len();
        Ok(src)
    }

    /// 用 `Range: bytes=0-0` 探一次总长度（决定进度条与 seek 上限）
    fn probe_len(&mut self) {
        let resp = self
            .client
            .get(&self.url)
            .header("Range", "bytes=0-0")
            .send();
        let Ok(resp) = resp else { return };
        if let Some(total) = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok())
        {
            self.len = Some(total);
            return;
        }
        if resp.status().is_success() {
            self.len = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok());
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
