//! 双向转发与逐网卡流量统计。

use crate::nic_aggregation::scheduler::AdapterLease;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const BUF_SIZE: usize = 16 * 1024;

/// 在客户端与上游之间双向转发；`client -> upstream` 计为上传，反向计为下载。
pub async fn bidirectional<A, B>(mut client: A, mut upstream: B, lease: AdapterLease) -> io::Result<()>
where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    let mut cbuf = [0u8; BUF_SIZE];
    let mut ubuf = [0u8; BUF_SIZE];
    let mut client_open = true;
    let mut upstream_open = true;

    while client_open || upstream_open {
        tokio::select! {
            res = client.read(&mut cbuf), if client_open => {
                match res {
                    Ok(0) => {
                        client_open = false;
                        let _ = upstream.shutdown().await;
                    }
                    Ok(n) => {
                        upstream.write_all(&cbuf[..n]).await?;
                        lease.add_up(n);
                    }
                    Err(e) => return Err(e),
                }
            }
            res = upstream.read(&mut ubuf), if upstream_open => {
                match res {
                    Ok(0) => {
                        upstream_open = false;
                        let _ = client.shutdown().await;
                    }
                    Ok(n) => {
                        client.write_all(&ubuf[..n]).await?;
                        lease.add_down(n);
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(())
}
