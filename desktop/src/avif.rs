//! AVIF 静帧解码（纯 Rust：rav1d + yuv + avif-parse）。
//!
//! 随机图片接口（uapis.cn）返回的图片约六成是 10-bit AVIF。Rune 原生 UI 的图片解码器没有
//! 启用 AVIF（即使启用也依赖系统 AV1 扩展，且部分带 ICC 的文件经 WIC 解码还会偏色），
//! 前端拿到 AVIF 只能解出空白。这里在后台把 AVIF 解成 8-bit RGB/RGBA，再交给 `image`
//! 编码为 JPEG/PNG，让前端走常规图片路径，不依赖系统编解码器。
//!
//! rav1d 的调用方式参考了 avif-decode（BSD-3-Clause，Kornel Lesiński）。

use std::mem::MaybeUninit;
use std::ptr::NonNull;

use rav1d::include::dav1d::data::Dav1dData;
use rav1d::include::dav1d::dav1d::{Dav1dContext, Dav1dSettings};
use rav1d::include::dav1d::headers::{
    Dav1dMatrixCoefficients, DAV1D_MC_BT2020_CL, DAV1D_MC_BT2020_NCL, DAV1D_MC_BT470BG,
    DAV1D_MC_BT601, DAV1D_MC_BT709, DAV1D_MC_FCC, DAV1D_MC_IDENTITY, DAV1D_MC_SMPTE240,
    DAV1D_MC_UNKNOWN, DAV1D_PIXEL_LAYOUT_I400, DAV1D_PIXEL_LAYOUT_I420,
    DAV1D_PIXEL_LAYOUT_I422, DAV1D_PIXEL_LAYOUT_I444,
};
use rav1d::include::dav1d::picture::Dav1dPicture;
use rav1d::src::lib::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data,
};
use rav1d::Dav1dResult;
use yuv::{YuvPlanarImage, YuvRange, YuvStandardMatrix};

/// 单边像素上限
const MAX_SIDE: u32 = 16384;
/// 总像素上限（约 64MP，4K 图约 8MP），避免异常文件把内存撑爆
const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// 解码后的 8-bit 图像。`has_alpha` 为 true 时 `pixels` 是 RGBA8，否则是 RGB8。
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub pixels: Vec<u8>,
}

/// 字节流是否为 AVIF（`ftyp` 的 major 或 compatible brand 为 avif / avis）。
pub fn is_avif(bytes: &[u8]) -> bool {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let end = size.clamp(16, bytes.len());
    // 8..12 = major brand，12..16 = minor_version，16.. 为 compatible brands
    let major = &bytes[8..12];
    if major == b"avif" || major == b"avis" {
        return true;
    }
    bytes[16..end]
        .chunks_exact(4)
        .any(|b| b == b"avif" || b == b"avis")
}

/// 解码 AVIF 静帧为 8-bit RGB/RGBA。不支持网格拼接（grid）与动图（avis）。
pub fn decode(bytes: &[u8]) -> Result<DecodedImage, String> {
    let avif = avif_parse::read_avif(&mut &bytes[..])
        .map_err(|e| format!("解析 AVIF 容器失败: {e}"))?;
    let has_alpha = avif.alpha_item.is_some();
    let mut decoder = Rav1dDecoder::new()?;

    let (width, height, mut pixels) = {
        let frame = decoder.decode_frame(&avif.primary_item[..])?;
        frame_to_pixels(frame, has_alpha)?
    };
    if let Some(alpha) = avif.alpha_item.as_deref() {
        let frame = decoder.decode_frame(alpha)?;
        apply_alpha(frame, width, height, &mut pixels, avif.premultiplied_alpha)?;
    }
    Ok(DecodedImage {
        width,
        height,
        has_alpha,
        pixels,
    })
}

// ---- rav1d 封装 ----

struct Rav1dDecoder {
    ctx: Option<Dav1dContext>,
    picture: Option<Dav1dPicture>,
}

impl Rav1dDecoder {
    fn new() -> Result<Self, String> {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(32);
        unsafe {
            let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
            dav1d_default_settings(NonNull::from(&mut settings).cast());
            let settings = settings.assume_init_mut();
            // rav1d 最多支持 256 线程；静帧 tile 内解码仍可并行
            settings.n_threads = threads.min(256) as _;
            // 一次只出一帧：帧延迟压到 1，解完立刻可取
            settings.max_frame_delay = 1;
            // 胶片颗粒会改变输出像素，其它解码器（libaom / libavif）同样会合成，保持一致
            settings.apply_grain = 1;

            let mut ctx = None;
            err_if_failed(dav1d_open(
                Some(NonNull::from(&mut ctx)),
                Some(NonNull::from(settings)),
            ))?;
            Ok(Self {
                ctx,
                picture: None,
            })
        }
    }

    /// 解码一个 AV1 条目（AVIF 主图或透明通道），返回内部持有的画面；下次调用前有效。
    fn decode_frame(&mut self, av1: &[u8]) -> Result<&Dav1dPicture, String> {
        let ctx = self.ctx.ok_or_else(|| "解码器已关闭".to_string())?;
        let pic = unsafe { decode_av1_item(ctx, av1)? };
        if let Some(old) = self.picture.as_mut() {
            unsafe { dav1d_picture_unref(Some(NonNull::from(old))) };
        }
        Ok(self.picture.insert(pic))
    }
}

impl Drop for Rav1dDecoder {
    fn drop(&mut self) {
        if let Some(pic) = self.picture.as_mut() {
            unsafe { dav1d_picture_unref(Some(NonNull::from(pic))) };
        }
        unsafe { dav1d_close(Some(NonNull::from(&mut self.ctx))) };
    }
}

fn err_if_failed(res: Dav1dResult) -> Result<(), String> {
    if res.0 == 0 {
        Ok(())
    } else {
        Err(format!(
            "AV1 解码失败（rav1d 错误码 {}）",
            res.0.unsigned_abs()
        ))
    }
}

/// 把一个 AV1 条目喂给解码器并取回画面。分层（渐进式）条目只保留最后一层，即完整图像。
unsafe fn decode_av1_item(ctx: Dav1dContext, av1: &[u8]) -> Result<Dav1dPicture, String> {
    let mut data = Dav1dData::default();
    let mut last_pic: Option<Dav1dPicture> = None;

    let send_res: Result<(), String> = (|| {
        let buf = dav1d_data_create(Some(NonNull::from(&mut data)), av1.len());
        let buf = NonNull::new(buf).ok_or_else(|| "内存不足".to_string())?;
        std::ptr::copy_nonoverlapping(av1.as_ptr(), buf.as_ptr(), av1.len());

        // 一个 AVIF 条目是单个时间单元，一次 send_data 即可喂完；若解码器里还压着帧，
        // 先取出待取帧再重试，否则 send_data 无法推进。
        loop {
            let res = dav1d_send_data(Some(ctx), Some(NonNull::from(&mut data)));
            if res.0 == 0 {
                return Ok(());
            }
            let mut pending = Dav1dPicture::default();
            let drain = dav1d_get_picture(Some(ctx), Some(NonNull::from(&mut pending)));
            if drain.0 != 0 {
                dav1d_picture_unref(Some(NonNull::from(&mut pending)));
                return err_if_failed(res);
            }
            // 新画面覆盖旧层，释放上一层
            if let Some(mut prev) = last_pic.replace(pending) {
                dav1d_picture_unref(Some(NonNull::from(&mut prev)));
            }
        }
    })();
    // 解码器接管缓冲区后由它负责释放；未接管时这里负责释放
    dav1d_data_unref(Some(NonNull::from(&mut data)));
    send_res?;

    loop {
        let mut pic = Dav1dPicture::default();
        let res = dav1d_get_picture(Some(ctx), Some(NonNull::from(&mut pic)));
        if res.0 != 0 {
            dav1d_picture_unref(Some(NonNull::from(&mut pic)));
            if let Some(pic) = last_pic {
                return Ok(pic);
            }
            err_if_failed(res)?;
            return Err("AV1 解码没有产出画面".to_string());
        }
        if let Some(mut prev) = last_pic.replace(pic) {
            dav1d_picture_unref(Some(NonNull::from(&mut prev)));
        }
    }
}

// ---- 像素转换 ----

enum MatrixKind {
    Ycbcr(YuvStandardMatrix),
    /// identity 矩阵：三个平面按 G、B、R 顺序直接存放
    Gbr,
}

fn map_matrix(mtrx: Dav1dMatrixCoefficients) -> Result<MatrixKind, String> {
    Ok(match mtrx {
        DAV1D_MC_IDENTITY => MatrixKind::Gbr,
        DAV1D_MC_BT709 => MatrixKind::Ycbcr(YuvStandardMatrix::Bt709),
        DAV1D_MC_FCC => MatrixKind::Ycbcr(YuvStandardMatrix::Fcc),
        // BT.470 System B,G 与 BT.601 是同一矩阵（ITU-T H.273 表 4）；
        // 未声明矩阵（unspecified）时与 avif-decode 一致按 BT.601 兜底
        DAV1D_MC_BT470BG | DAV1D_MC_BT601 | DAV1D_MC_UNKNOWN => {
            MatrixKind::Ycbcr(YuvStandardMatrix::Bt601)
        }
        DAV1D_MC_SMPTE240 => MatrixKind::Ycbcr(YuvStandardMatrix::Smpte240),
        DAV1D_MC_BT2020_NCL | DAV1D_MC_BT2020_CL => MatrixKind::Ycbcr(YuvStandardMatrix::Bt2020),
        _ => return Err(format!("不支持的色彩矩阵系数（{mtrx}）")),
    })
}

/// 借用解码器输出的 8-bit 平面（长度按 `stride * rows` 计，含行尾填充）。
unsafe fn plane8<'a>(
    frame: &'a Dav1dPicture,
    plane: usize,
    rows: usize,
) -> Result<(&'a [u8], usize), String> {
    let data = frame.data[plane].ok_or_else(|| format!("缺少图像平面 {plane}"))?;
    let stride = frame.stride[usize::from(plane != 0)];
    if stride <= 0 {
        return Err("图像平面步长无效".to_string());
    }
    let stride = stride as usize;
    let len = stride
        .checked_mul(rows)
        .ok_or_else(|| "图像平面尺寸溢出".to_string())?;
    Ok((
        std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), len),
        stride,
    ))
}

/// 把 10/12-bit 平面（每个样本 2 字节，可能未对齐）拷贝到对齐的 `u16` 缓冲，步长按样本计。
fn plane16(
    frame: &Dav1dPicture,
    plane: usize,
    width: usize,
    rows: usize,
) -> Result<(Vec<u16>, usize), String> {
    let data = frame.data[plane].ok_or_else(|| format!("缺少图像平面 {plane}"))?;
    let stride_bytes = frame.stride[usize::from(plane != 0)];
    if stride_bytes <= 0 || stride_bytes % 2 != 0 {
        return Err("16 位图像平面步长无效".to_string());
    }
    let stride = stride_bytes as usize / 2;
    if stride < width {
        return Err("16 位图像平面步长小于宽度".to_string());
    }
    let len = stride
        .checked_mul(rows)
        .ok_or_else(|| "图像平面尺寸溢出".to_string())?;
    let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), len * 2) };
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| "内存不足".to_string())?;
    out.extend(bytes.chunks_exact(2).map(|b| u16::from_ne_bytes([b[0], b[1]])));
    Ok((out, stride))
}

/// 8-bit 亮度样本按 limited/full range 归一化到 0..=255。
fn luma8(v: u8, full_range: bool) -> u8 {
    if full_range {
        v
    } else {
        let x = (v as u32).saturating_sub(16).min(219);
        ((x * 255 + 109) / 219) as u8
    }
}

/// 10/12-bit 亮度样本按 limited/full range 缩放到 0..=255。
fn luma_bits(v: u16, bits: u32, full_range: bool) -> u8 {
    let (min, span) = if full_range {
        (0u32, (1u32 << bits) - 1)
    } else {
        (16u32 << (bits - 8), 219u32 << (bits - 8))
    };
    let x = (v as u32).saturating_sub(min).min(span);
    ((x * 255 + span / 2) / span) as u8
}

/// 把解码出的一帧（YUV / 灰度，8/10/12-bit）转成 8-bit RGB（带透明通道时为 RGBA，alpha 先占位 255）。
fn frame_to_pixels(
    frame: &Dav1dPicture,
    has_alpha: bool,
) -> Result<(u32, u32, Vec<u8>), String> {
    let fw = frame.p.w;
    let fh = frame.p.h;
    if fw <= 0 || fh <= 0 {
        return Err(format!("图片尺寸无效（{fw}x{fh}）"));
    }
    let (w, h) = (fw as u32, fh as u32);
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(format!("图片尺寸过大（{w}x{h}）"));
    }

    let layout = frame.p.layout;
    let depth = frame.p.bpc;
    let hdr = frame.seq_hdr.ok_or_else(|| "缺少 AV1 序列头".to_string())?;
    let hdr = unsafe { hdr.as_ref() };
    let full_range = hdr.color_range != 0;
    let range = if full_range {
        YuvRange::Full
    } else {
        YuvRange::Limited
    };

    let out_ch = if has_alpha { 4usize } else { 3usize };
    let wu = w as usize;
    let hu = h as usize;
    let mut out = vec![0u8; wu * hu * out_ch];
    let dst_stride = (wu * out_ch) as u32;

    let (ss_hor, ss_ver) = match layout {
        DAV1D_PIXEL_LAYOUT_I400 => (0usize, 0usize),
        DAV1D_PIXEL_LAYOUT_I420 => (1, 1),
        DAV1D_PIXEL_LAYOUT_I422 => (1, 0),
        DAV1D_PIXEL_LAYOUT_I444 => (0, 0),
        _ => return Err(format!("不支持的色度采样布局（{layout}）")),
    };
    let cw = (wu + ss_hor) >> ss_hor;
    let ch = (hu + ss_ver) >> ss_ver;

    if layout == DAV1D_PIXEL_LAYOUT_I400 {
        // 灰度图：直接展开 Y 平面
        let fill = |out: &mut [u8], row: usize, col: usize, g: u8| {
            let di = (row * wu + col) * out_ch;
            out[di] = g;
            out[di + 1] = g;
            out[di + 2] = g;
            if has_alpha {
                out[di + 3] = 255;
            }
        };
        match depth {
            8 => {
                let (y, y_stride) = unsafe { plane8(frame, 0, hu)? };
                for row in 0..hu {
                    for col in 0..wu {
                        let g = luma8(y[row * y_stride + col], full_range);
                        fill(&mut out, row, col, g);
                    }
                }
            }
            10 | 12 => {
                let (y, y_stride) = plane16(frame, 0, wu, hu)?;
                for row in 0..hu {
                    for col in 0..wu {
                        let g = luma_bits(y[row * y_stride + col], depth as u32, full_range);
                        fill(&mut out, row, col, g);
                    }
                }
            }
            _ => return Err(format!("不支持的位深（{depth}）")),
        }
        return Ok((w, h, out));
    }

    let matrix = map_matrix(hdr.mtrx)?;

    if depth == 8 {
        let (y, y_stride) = unsafe { plane8(frame, 0, hu)? };
        let (u, u_stride) = unsafe { plane8(frame, 1, ch)? };
        let (v, v_stride) = unsafe { plane8(frame, 2, ch)? };
        let planar = YuvPlanarImage {
            y_plane: y,
            y_stride: y_stride as u32,
            u_plane: u,
            u_stride: u_stride as u32,
            v_plane: v,
            v_stride: v_stride as u32,
            width: w,
            height: h,
        };
        let res = match matrix {
            MatrixKind::Ycbcr(m) => match (layout, has_alpha) {
                (DAV1D_PIXEL_LAYOUT_I420, false) => {
                    yuv::yuv420_to_rgb(&planar, &mut out, dst_stride, range, m)
                }
                (DAV1D_PIXEL_LAYOUT_I420, true) => {
                    yuv::yuv420_to_rgba(&planar, &mut out, dst_stride, range, m)
                }
                (DAV1D_PIXEL_LAYOUT_I422, false) => {
                    yuv::yuv422_to_rgb(&planar, &mut out, dst_stride, range, m)
                }
                (DAV1D_PIXEL_LAYOUT_I422, true) => {
                    yuv::yuv422_to_rgba(&planar, &mut out, dst_stride, range, m)
                }
                (DAV1D_PIXEL_LAYOUT_I444, false) => {
                    yuv::yuv444_to_rgb(&planar, &mut out, dst_stride, range, m)
                }
                (DAV1D_PIXEL_LAYOUT_I444, true) => {
                    yuv::yuv444_to_rgba(&planar, &mut out, dst_stride, range, m)
                }
                _ => return Err("不支持的色度采样布局".to_string()),
            },
            MatrixKind::Gbr => {
                if layout != DAV1D_PIXEL_LAYOUT_I444 {
                    return Err("identity 矩阵不支持色度子采样".to_string());
                }
                if has_alpha {
                    yuv::gbr_to_rgba(&planar, &mut out, dst_stride, range)
                } else {
                    yuv::gbr_to_rgb(&planar, &mut out, dst_stride, range)
                }
            }
        };
        res.map_err(|e| format!("YUV 转 RGB 失败: {e}"))?;
        return Ok((w, h, out));
    }

    if depth != 10 && depth != 12 {
        return Err(format!("不支持的位深（{depth}）"));
    }

    let (y, y_stride) = plane16(frame, 0, wu, hu)?;
    let (u, u_stride) = plane16(frame, 1, cw, ch)?;
    let (v, v_stride) = plane16(frame, 2, cw, ch)?;

    if matches!(matrix, MatrixKind::Gbr) {
        if layout != DAV1D_PIXEL_LAYOUT_I444 {
            return Err("identity 矩阵不支持色度子采样".to_string());
        }
        // GBR：Y=G、U=B、V=R，按位深缩放到 8-bit
        for row in 0..hu {
            for col in 0..wu {
                let di = (row * wu + col) * out_ch;
                out[di] = luma_bits(v[row * v_stride + col], depth as u32, full_range);
                out[di + 1] = luma_bits(y[row * y_stride + col], depth as u32, full_range);
                out[di + 2] = luma_bits(u[row * u_stride + col], depth as u32, full_range);
                if has_alpha {
                    out[di + 3] = 255;
                }
            }
        }
        return Ok((w, h, out));
    }

    let MatrixKind::Ycbcr(m) = matrix else {
        unreachable!("identity 分支已在上面处理");
    };
    let planar = YuvPlanarImage {
        y_plane: &y[..],
        y_stride: y_stride as u32,
        u_plane: &u[..],
        u_stride: u_stride as u32,
        v_plane: &v[..],
        v_stride: v_stride as u32,
        width: w,
        height: h,
    };

    // yuv 0.8 没有 i410_to_rgb（10-bit 4:4:4 直接出 8-bit RGB），先用 RGBA 再剥掉 alpha
    if layout == DAV1D_PIXEL_LAYOUT_I444 && depth == 10 && !has_alpha {
        let mut tmp = vec![0u8; wu * hu * 4];
        yuv::i410_to_rgba(&planar, &mut tmp, (wu * 4) as u32, range, m)
            .map_err(|e| format!("YUV 转 RGB 失败: {e}"))?;
        for (i, px) in tmp.chunks_exact(4).enumerate() {
            out[i * 3..i * 3 + 3].copy_from_slice(&px[..3]);
        }
        return Ok((w, h, out));
    }

    let res = match (layout, depth, has_alpha) {
        (DAV1D_PIXEL_LAYOUT_I420, 10, false) => {
            yuv::i010_to_rgb(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I420, 10, true) => {
            yuv::i010_to_rgba(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I422, 10, false) => {
            yuv::i210_to_rgb(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I422, 10, true) => {
            yuv::i210_to_rgba(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I444, 10, true) => {
            yuv::i410_to_rgba(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I420, 12, false) => {
            yuv::i012_to_rgb(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I420, 12, true) => {
            yuv::i012_to_rgba(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I422, 12, false) => {
            yuv::i212_to_rgb(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I422, 12, true) => {
            yuv::i212_to_rgba(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I444, 12, false) => {
            yuv::i412_to_rgb(&planar, &mut out, dst_stride, range, m)
        }
        (DAV1D_PIXEL_LAYOUT_I444, 12, true) => {
            yuv::i412_to_rgba(&planar, &mut out, dst_stride, range, m)
        }
        _ => return Err("不支持的色度采样/位深组合".to_string()),
    };
    res.map_err(|e| format!("YUV 转 RGB 失败: {e}"))?;
    Ok((w, h, out))
}

/// 把 AV1 透明通道（单色平面）写进 RGBA 的 alpha 字节；预乘透明图做反预乘。
fn apply_alpha(
    frame: &Dav1dPicture,
    w: u32,
    h: u32,
    pixels: &mut [u8],
    premultiplied: bool,
) -> Result<(), String> {
    let fw = frame.p.w;
    let fh = frame.p.h;
    if fw <= 0 || fh <= 0 || fw as u32 != w || fh as u32 != h {
        return Err("透明通道尺寸与主图不一致".to_string());
    }
    let full_range = frame
        .seq_hdr
        .map(|p| unsafe { p.as_ref().color_range != 0 })
        .unwrap_or(true);
    let depth = frame.p.bpc;
    let wu = w as usize;
    let hu = h as usize;
    match depth {
        8 => {
            let (a, a_stride) = unsafe { plane8(frame, 0, hu)? };
            for row in 0..hu {
                for col in 0..wu {
                    pixels[(row * wu + col) * 4 + 3] = luma8(a[row * a_stride + col], full_range);
                }
            }
        }
        10 | 12 => {
            let (a, a_stride) = plane16(frame, 0, wu, hu)?;
            for row in 0..hu {
                for col in 0..wu {
                    pixels[(row * wu + col) * 4 + 3] =
                        luma_bits(a[row * a_stride + col], depth as u32, full_range);
                }
            }
        }
        _ => return Err(format!("不支持的透明通道位深（{depth}）")),
    }
    if premultiplied {
        for px in pixels.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a != 0 && a != 255 {
                for c in &mut px[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    /// 64×64 的 8-bit 4:2:0 AVIF 固件（ffmpeg testsrc2 + libaom-av1 生成，CRF 40）
    const TINY_8BIT: &str = "AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUIAAAD5bWV0YQAAAAAAAAAvaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAAAFBpY3R1cmVIYW5kbGVyAAAAAA5waXRtAAAAAAABAAAAHmlsb2MAAAAARAAAAQABAAAAAQAAASEAAAHTAAAAKGlpbmYAAAAAAAEAAAAaaW5mZQIAAAAAAQAAYXYwMUNvbG9yAAAAAGppcHJwAAAAS2lwY28AAAAUaXNwZQAAAAAAAABAAAAAQAAAABBwaXhpAAAAAAMICAgAAAAMYXYxQ4EADAAAAAATY29scm5jbHgAAgACAAIAAAAAF2lwbWEAAAAAAAAAAQABBAECgwQAAAHbbWRhdAoGGBV//bAIMsgDRoABiD0BQOeBAN2oKqdSdTlDWVcwh0bEFYmK08fJPP3uqb5ncGQFBVOjEC1LzvbDT9Jz8MqDrvPsDucI1ilb7b3KnNfFCH6d1xOHVd1iyKoBb/L0b9p5+E5m5ZM28oKLqWPcgZkJF4cnhCLOkeSvm8hduxDfR3ukHScYaxMJcJOhqkM0N1puhaEo8A+dbkIuLnQHnGbpR7nRPgKCD2APevjsLsdZ/ARhXOqDer34rj9yMgigOXKTlje0tmX3u0S1suAdm4KdRUn25J+BlWok+I2cKEe5oJMceqYEIa9KblGVOcBxqYjGxgxoW9dG5a0bfU5FTqpp5pclmUDttOlCfWHbsj9jzw2iD6WSLJWQ6N/k9mP/ILxVNMtjkG7uHziXJ3QizMmhKv0PMjGL1nUI7xai3qqaEkX+xagYQJ0y6b2wSSj92XnyTmEcTNBULkhDfea2eWKufnKOjM3ApexcyzfCqLGm7mXTGZ8zgHiFMOkFoXB1P0Da0y2nyK/HowNT08hZAxF1+QmIjFUOYUgJAk3ggyLGxzIXtmVCq4QpPIVRqD1QG/7M7M6JPnxNqBBMmqYC+wOvqtBALsJ43zTE26CedaD+EbKn";
    /// 64×64 的 10-bit 4:2:0 AVIF 固件（同上，yuv420p10le）
    const TINY_10BIT: &str = "AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUIAAAD5bWV0YQAAAAAAAAAvaGRscgAAAAAAAAAAcGljdAAAAAAAAAAAAAAAAFBpY3R1cmVIYW5kbGVyAAAAAA5waXRtAAAAAAABAAAAHmlsb2MAAAAARAAAAQABAAAAAQAAASEAAAHXAAAAKGlpbmYAAAAAAAEAAAAaaW5mZQIAAAAAAQAAYXYwMUNvbG9yAAAAAGppcHJwAAAAS2lwY28AAAAUaXNwZQAAAAAAAABAAAAAQAAAABBwaXhpAAAAAAMKCgoAAAAMYXYxQ4EATAAAAAATY29scm5jbHgAAgACAAIAAAAAF2lwbWEAAAAAAAAAAQABBAECgwQAAAHfbWRhdAoGGBV//bgIMswDRoACTDUBQe+BAN2oKqLoR32SxYfryiN8A5UFYmK08fJPP3t8QxAXcGQFBVOjEC1LzvbDT9Jz8MqDrvPn9nnCNYpW+29ypzXxQh+ndcTh1XdYsiqmDKP79p5+E5m5ZM28oKLqWPcgZkJF4cnhCLOkeSvm7LWuGKsklE0lgdlGN8KaQi6RCY0X9pX+CmmPHZyWibFfH0l30bkaoFzC9a+sJN6E8qwy9LqhXmFw10aFSrB/1s27VFREqAgQxRgrZZVK2QXXRafGtxEXj4OoXt1FJEmus5GvMdDDv+WHAA1ls8Yd6/qC8IFY54wFe1kEjZrcRhusuU/FXvuZ8vIr2vqf3bR2iCpJAgEdoxov1zWP61UvSLxlkYhTxMno/VzIpWPPSQeVs3LOiHWXm63+oZOXxoSlB8q5VtZL6d+TQ2s7VTAcRgpTvyPx7kmYP+IVkcejit61PWBb1nfphJeqTwd2jasu2CTiLYZ03eTI+3pXecR3mdwSm9niLetTN9QkD47noIzRd8jWhmJoUtTrtkRP22P+Ggy1qYIg+IMM9iwsFl4jFjd3lB72sGEzYnMDg//TIuOgcQBpMae+TjCNcC+bMb8DgBzav6TL4hew1A==";

    fn decode_b64(s: &str) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(s)
            .expect("base64 fixture")
    }

    #[test]
    fn is_avif_detects_ftyp_brands() {
        assert!(is_avif(&decode_b64(TINY_8BIT)));
        assert!(is_avif(&decode_b64(TINY_10BIT)));
        assert!(!is_avif(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_avif(b"RIFF1234WEBP"));
        assert!(!is_avif(b""));
    }

    #[test]
    fn decodes_8bit_and_10bit_stills() {
        for b64 in [TINY_8BIT, TINY_10BIT] {
            let img = decode(&decode_b64(b64)).expect("decode avif");
            assert_eq!((img.width, img.height), (64, 64));
            assert!(!img.has_alpha);
            assert_eq!(img.pixels.len(), 64 * 64 * 3);
            // 不是纯色：确认 YUV→RGB 真的产出了画面内容
            let first = &img.pixels[..3];
            assert!(img.pixels.chunks_exact(3).any(|p| p != first));
        }
    }

    #[test]
    fn rejects_non_avif_bytes() {
        assert!(decode(b"not an avif").is_err());
    }
}
