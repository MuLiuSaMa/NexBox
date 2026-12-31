//! 1:1 Rust port of `src/lib/eq-curve.ts` (RBJ biquads + least-squares curve fitting).

const NOMINAL_FS: f64 = 48000.0;
const GRID_SIZE: usize = 128;
const GAIN_LIMIT: f64 = 12.0;

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BandType {
    LowShelf,
    Peaking,
    HighShelf,
}

fn peaking_coeffs(fs: f64, fc: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    let a = 10f64.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f64::consts::PI * fc / fs;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / (2.0 * q);
    let b0 = 1.0 + alpha * a;
    let b1 = -2.0 * cos_w0;
    let b2 = 1.0 - alpha * a;
    let a0 = 1.0 + alpha / a;
    let a1 = -2.0 * cos_w0;
    let a2 = 1.0 - alpha / a;
    BiquadCoeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}

fn low_shelf_coeffs(fs: f64, fc: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    let a = 10f64.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f64::consts::PI * fc / fs;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / (2.0 * q);
    let sq_a = a.sqrt();
    let b0 = a * (a + 1.0 - (a - 1.0) * cos_w0 + 2.0 * alpha * sq_a);
    let b1 = 2.0 * a * (a - 1.0 - (a + 1.0) * cos_w0);
    let b2 = a * (a + 1.0 - (a - 1.0) * cos_w0 - 2.0 * alpha * sq_a);
    let a0 = a + 1.0 + (a - 1.0) * cos_w0 + 2.0 * alpha * sq_a;
    let a1 = -2.0 * (a - 1.0 + (a + 1.0) * cos_w0);
    let a2 = a + 1.0 + (a - 1.0) * cos_w0 - 2.0 * alpha * sq_a;
    BiquadCoeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}

fn high_shelf_coeffs(fs: f64, fc: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    let a = 10f64.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f64::consts::PI * fc / fs;
    let cos_w0 = w0.cos();
    let sin_w0 = w0.sin();
    let alpha = sin_w0 / (2.0 * q);
    let sq_a = a.sqrt();
    let b0 = a * (a + 1.0 + (a - 1.0) * cos_w0 + 2.0 * alpha * sq_a);
    let b1 = -2.0 * a * (a - 1.0 + (a + 1.0) * cos_w0);
    let b2 = a * (a + 1.0 + (a - 1.0) * cos_w0 - 2.0 * alpha * sq_a);
    let a0 = a + 1.0 - (a - 1.0) * cos_w0 + 2.0 * alpha * sq_a;
    let a1 = 2.0 * (a - 1.0 - (a + 1.0) * cos_w0);
    let a2 = a + 1.0 - (a - 1.0) * cos_w0 - 2.0 * alpha * sq_a;
    BiquadCoeffs { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0 }
}

fn biquad_gain_db(c: &BiquadCoeffs, f: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * f / NOMINAL_FS;
    let cw = w.cos();
    let c2w = (2.0 * w).cos();
    let num = c.b0 * c.b0 + c.b1 * c.b1 + c.b2 * c.b2
        + 2.0 * (c.b0 * c.b1 + c.b1 * c.b2) * cw
        + 2.0 * c.b0 * c.b2 * c2w;
    let den = 1.0 + c.a1 * c.a1 + c.a2 * c.a2
        + 2.0 * (c.a1 + c.a1 * c.a2) * cw
        + 2.0 * c.a2 * c2w;
    10.0 * (num.max(1e-12) / den.max(1e-12)).log10()
}

pub fn band_q_values(freqs: &[f64]) -> Vec<f64> {
    let n = freqs.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![1.41];
    }
    let safe: Vec<f64> = freqs.iter().map(|f| f.max(1.0)).collect();
    let mut qs = Vec::with_capacity(n);
    for i in 0..n {
        let mut oct = if i == 0 {
            (safe[1] / safe[0]).log2()
        } else if i == n - 1 {
            (safe[n - 1] / safe[n - 2]).log2()
        } else {
            ((safe[i] / safe[i - 1]).log2() + (safe[i + 1] / safe[i]).log2()) / 2.0
        };
        oct = oct.clamp(0.1, 3.0);
        let q = 2f64.powf(oct).sqrt() / (2f64.powf(oct) - 1.0);
        qs.push(q.clamp(0.4, 8.0));
    }
    qs
}

fn band_type_at(n: usize, i: usize) -> BandType {
    if i == 0 {
        BandType::LowShelf
    } else if i == n - 1 {
        BandType::HighShelf
    } else {
        BandType::Peaking
    }
}

fn band_coeffs(kind: BandType, fc: f64, gain_db: f64, q: f64) -> BiquadCoeffs {
    match kind {
        BandType::LowShelf => low_shelf_coeffs(NOMINAL_FS, fc, gain_db, q),
        BandType::HighShelf => high_shelf_coeffs(NOMINAL_FS, fc, gain_db, q),
        BandType::Peaking => peaking_coeffs(NOMINAL_FS, fc, gain_db, q),
    }
}

fn curve_gain_at(freqs: &[f64], gains: &[f64], f: f64) -> f64 {
    let n = freqs.len();
    if n == 0 {
        return 0.0;
    }
    if f <= freqs[0] {
        return gains[0];
    }
    if f >= freqs[n - 1] {
        return gains[n - 1];
    }
    let (mut lo, mut hi) = (0usize, n - 1);
    while hi - lo > 1 {
        let mid = (lo + hi) >> 1;
        if freqs[mid] <= f {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if freqs[hi] <= freqs[lo] {
        return gains[hi];
    }
    let t = (f / freqs[lo]).ln() / (freqs[hi] / freqs[lo]).ln();
    gains[lo] + t * (gains[hi] - gains[lo])
}

/// `(freq, gain)` source curve mapped onto `target_freqs` (log-frequency interpolation).
pub fn interpolate_curve_to_layout(source: &[(f64, f64)], target_freqs: &[f64]) -> Vec<(f64, f64)> {
    let mut sorted: Vec<(f64, f64)> = source.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if sorted.len() == target_freqs.len()
        && sorted.iter().zip(target_freqs.iter()).all(|(b, tf)| (b.0 - *tf).abs() < 0.01)
    {
        return sorted;
    }
    if sorted.is_empty() {
        return target_freqs.iter().map(|f| (*f, 0.0)).collect();
    }
    let freqs: Vec<f64> = sorted.iter().map(|b| b.0).collect();
    let gains: Vec<f64> = sorted.iter().map(|b| b.1).collect();
    target_freqs.iter().map(|f| (*f, curve_gain_at(&freqs, &gains, *f))).collect()
}

fn solve_linear_system(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = b.len();
    let mut m: Vec<Vec<f64>> = a.iter().zip(b.iter()).map(|(row, bi)| {
        let mut r = row.clone();
        r.push(*bi);
        r
    }).collect();
    for col in 0..n {
        let mut piv = col;
        for r in (col + 1)..n {
            if m[r][col].abs() > m[piv][col].abs() {
                piv = r;
            }
        }
        if piv != col {
            m.swap(col, piv);
        }
        let d = m[col][col];
        if d.abs() < 1e-12 {
            m[col][col] = d + 1e-6;
            continue;
        }
        for r in (col + 1)..n {
            let factor = m[r][col] / d;
            if factor == 0.0 {
                continue;
            }
            for c in col..=n {
                m[r][c] -= factor * m[col][c];
            }
        }
    }
    let mut x = vec![0.0f64; n];
    for r in (0..n).rev() {
        let mut s = m[r][n];
        for c in (r + 1)..n {
            s -= m[r][c] * x[c];
        }
        x[r] = s / m[r][r];
    }
    x
}

pub fn fit_engine_gains(freqs: &[f64], curve_gains: &[f64]) -> Vec<f64> {
    let n = freqs.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![curve_gains.first().copied().unwrap_or(0.0).clamp(-GAIN_LIMIT, GAIN_LIMIT)];
    }

    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| freqs[*a].partial_cmp(&freqs[*b]).unwrap_or(std::cmp::Ordering::Equal));
    let sf: Vec<f64> = order.iter().map(|i| freqs[*i].max(1.0)).collect();
    let sg0: Vec<f64> = order.iter().map(|i| curve_gains.get(*i).copied().unwrap_or(0.0)).collect();

    let qs = band_q_values(&sf);

    let lo = 10.0f64.max(sf[0] / 4.0);
    let hi = (lo * 2.0).max((NOMINAL_FS * 0.45).min(sf[n - 1] * 2.0));
    let grid: Vec<f64> = (0..GRID_SIZE)
        .map(|k| lo * (hi / lo).powf(k as f64 / (GRID_SIZE - 1) as f64))
        .collect();

    let s_mat: Vec<Vec<f64>> = grid
        .iter()
        .map(|f| sf.iter().enumerate().map(|(i, fc)| biquad_gain_db(&band_coeffs(band_type_at(n, i), *fc, 1.0, qs[i]), *f)).collect())
        .collect();
    let t_vec: Vec<f64> = grid.iter().map(|f| curve_gain_at(&sf, &sg0, *f)).collect();

    let mut ata = vec![vec![0.0f64; n]; n];
    let mut atb = vec![0.0f64; n];
    for k in 0..GRID_SIZE {
        for i in 0..n {
            atb[i] += s_mat[k][i] * t_vec[k];
            for j in i..n {
                ata[i][j] += s_mat[k][i] * s_mat[k][j];
            }
        }
    }
    let mut diag_mean = 0.0;
    for i in 0..n {
        for j in 0..i {
            ata[i][j] = ata[j][i];
        }
        diag_mean += ata[i][i];
    }
    diag_mean /= n as f64;
    let ridge = 1e-4 * diag_mean + 1e-8;
    for i in 0..n {
        ata[i][i] += ridge;
    }

    let mut h = solve_linear_system(&ata, &atb);

    for _iter in 0..8 {
        let exact: Vec<BiquadCoeffs> = sf.iter().enumerate().map(|(i, fc)| band_coeffs(band_type_at(n, i), *fc, h[i], qs[i])).collect();
        let residual: Vec<f64> = grid.iter().enumerate().map(|(k, f)| {
            let mut sum = 0.0;
            for c in &exact {
                sum += biquad_gain_db(c, *f);
            }
            t_vec[k] - sum
        }).collect();
        let mut rhs = vec![0.0f64; n];
        for k in 0..GRID_SIZE {
            for i in 0..n {
                rhs[i] += s_mat[k][i] * residual[k];
            }
        }
        let delta = solve_linear_system(&ata, &rhs);
        if delta.iter().any(|v| !v.is_finite()) {
            break;
        }
        h = h.iter().zip(delta.iter()).map(|(v, d)| (v + 0.65 * d).clamp(-GAIN_LIMIT, GAIN_LIMIT)).collect();
    }

    let mut result = vec![0.0f64; n];
    for (i, orig_idx) in order.iter().enumerate() {
        result[*orig_idx] = h[i].clamp(-GAIN_LIMIT, GAIN_LIMIT);
    }
    result
}

/// `(freq, fitted_gain)` pairs expected by `update_eq_bands`.
pub fn engine_bands_json(curve: &[(f64, f64)]) -> Vec<[f64; 2]> {
    let freqs: Vec<f64> = curve.iter().map(|b| b.0).collect();
    let gains: Vec<f64> = curve.iter().map(|b| b.1).collect();
    let fitted = fit_engine_gains(&freqs, &gains);
    freqs.iter().enumerate().map(|(i, f)| [*f, fitted[i]]).collect()
}
