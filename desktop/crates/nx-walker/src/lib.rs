//! 纯 Rust 软件光栅化的 Minecraft 皮肤角色渲染器（无外部依赖）。
//!
//! 模型尺寸、UV 展开与基础行走姿态参考 skinview3d（MIT）的 `SkinObject` 与
//! `WalkingAnimation`：头 8×8×8、身体 8×12×4、四肢 4×12×4（Slim 手臂 3×12×4），
//! 外层帽子按 0.5、衣服/四肢外层按 0.25 膨胀。独立成 crate 是为了在 dev-fast
//! 构建下也按 opt-level 2 编译，让高分辨率实时渲染保持流畅。

pub const TEX: usize = 64;
pub const CAPE_TEX_W: usize = 64;
pub const CAPE_TEX_H: usize = 32;
pub const CAM_YAW: f32 = -0.62;
pub const HEAD_X_FRAC: f32 = 0.5617;
pub const HEAD_Y_FRAC: f32 = 0.2642;

const CAM_ZOOM: f32 = 0.887;
const CAM_CX_FRAC: f32 = 0.5617;
const CAM_CY_FRAC: f32 = 0.5375;
const CAM_TARGET_Y: f32 = 16.0;
const CAM_PITCH: f32 = 0.15;
const CAM_DIST: f32 = 82.0;
const FOV_DEG: f32 = 27.0;
const AVATAR_YAW: f32 = 0.0;
const AVATAR_PITCH: f32 = 0.0;
const AVATAR_DIST: f32 = 30.0;
const AVATAR_ZOOM: f32 = 1.34;
const AVATAR_TARGET_Y: f32 = 28.0;

#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub left_leg_x: f32,
    pub right_leg_x: f32,
    pub left_arm_x: f32,
    pub right_arm_x: f32,
    pub left_arm_z: f32,
    pub right_arm_z: f32,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub bob: f32,
    pub cape_sway: f32,
}

pub struct Renderer {
    w: usize,
    h: usize,
    camera: Camera,
    avatar_camera: Camera,
    classic: Model,
    slim: Model,
    head: Model,
    scratch: Scratch,
}

impl Renderer {
    pub fn new(w: usize, h: usize) -> Self {
        let w = w.max(1);
        let h = h.max(1);
        Self {
            w,
            h,
            camera: Camera::new(w, h),
            avatar_camera: Camera::avatar(w, h),
            classic: build_model(false),
            slim: build_model(true),
            head: build_head_model(),
            scratch: Scratch::new(w, h),
        }
    }

    pub fn width(&self) -> usize {
        self.w
    }

    pub fn height(&self) -> usize {
        self.h
    }

    /// 把 64×64 RGBA 皮肤按给定姿态渲染到 `buf`（RGBA8，直通 alpha，背景透明）。
    pub fn render_into(&mut self, tex: &[u8], slim: bool, pose: &Pose, buf: &mut Vec<u8>) {
        self.render_into_with_cape(tex, slim, None, pose, buf);
    }

    /// 同时渲染皮肤与可选的 64×32 RGBA 披风贴图。
    pub fn render_into_with_cape(
        &mut self,
        tex: &[u8],
        slim: bool,
        cape: Option<&[u8]>,
        pose: &Pose,
        buf: &mut Vec<u8>,
    ) {
        let len = self.w * self.h * 4;
        if buf.len() != len {
            buf.resize(len, 0);
        }
        if tex.len() < TEX * TEX * 4 {
            buf.fill(0);
            return;
        }
        let cape = cape.filter(|c| c.len() >= CAPE_TEX_W * CAPE_TEX_H * 4);
        let Renderer {
            w,
            h,
            camera,
            classic,
            slim: slim_model,
            scratch,
            ..
        } = self;
        let model = if slim { slim_model } else { classic };
        render_frame_into(scratch, buf, *w, *h, model, tex, cape, pose, camera);
    }

    /// 把 64×64 RGBA 皮肤渲染成正方形 3D 头部头像（透明背景，带外层帽子/头发）。
    pub fn render_avatar_into(&mut self, tex: &[u8], buf: &mut Vec<u8>) {
        let len = self.w * self.h * 4;
        if buf.len() != len {
            buf.resize(len, 0);
        }
        if tex.len() < TEX * TEX * 4 {
            buf.fill(0);
            return;
        }
        let Renderer {
            w,
            h,
            avatar_camera,
            head,
            scratch,
            ..
        } = self;
        render_frame_into(
            scratch,
            buf,
            *w,
            *h,
            head,
            tex,
            None,
            &Pose::default(),
            avatar_camera,
        );
    }
}

#[derive(Clone, Copy)]
struct Face {
    v: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
    n: [f32; 3],
    outer: bool,
}

struct PartDef {
    faces: Vec<Face>,
}

struct Model {
    parts: Vec<PartDef>,
    arm_x: f32,
}

fn uv_faces(
    u: f32,
    v: f32,
    w: f32,
    h: f32,
    d: f32,
) -> (
    [[f32; 2]; 4],
    [[f32; 2]; 4],
    [[f32; 2]; 4],
    [[f32; 2]; 4],
    [[f32; 2]; 4],
    [[f32; 2]; 4],
) {
    let front = [
        [u + d, v + d],
        [u + d + w, v + d],
        [u + d + w, v + d + h],
        [u + d, v + d + h],
    ];
    let back = [
        [u + 2.0 * d + w, v + d],
        [u + 2.0 * d + 2.0 * w, v + d],
        [u + 2.0 * d + 2.0 * w, v + d + h],
        [u + 2.0 * d + w, v + d + h],
    ];
    let right = [[u, v + d], [u + d, v + d], [u + d, v + d + h], [u, v + d + h]];
    let left = [
        [u + d + w, v + d],
        [u + 2.0 * d + w, v + d],
        [u + 2.0 * d + w, v + d + h],
        [u + d + w, v + d + h],
    ];
    let top = [[u + d, v], [u + d + w, v], [u + d + w, v + d], [u + d, v + d]];
    let bottom = [
        [u + d + w, v + d],
        [u + d + 2.0 * w, v + d],
        [u + d + 2.0 * w, v],
        [u + d + w, v],
    ];
    (front, back, right, left, top, bottom)
}

#[allow(clippy::too_many_arguments)]
fn make_box(
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z0: f32,
    z1: f32,
    u: f32,
    v: f32,
    w: f32,
    h: f32,
    d: f32,
    outer: bool,
) -> Vec<Face> {
    let (front, back, right, left, top, bottom) = uv_faces(u, v, w, h, d);
    vec![
        Face { v: [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], uv: front, n: [0.0, 0.0, 1.0], outer },
        Face { v: [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], uv: back, n: [0.0, 0.0, -1.0], outer },
        Face { v: [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], uv: right, n: [-1.0, 0.0, 0.0], outer },
        Face { v: [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], uv: left, n: [1.0, 0.0, 0.0], outer },
        Face { v: [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], uv: top, n: [0.0, 1.0, 0.0], outer },
        Face { v: [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], uv: bottom, n: [0.0, -1.0, 0.0], outer },
    ]
}

#[allow(clippy::too_many_arguments)]
fn part_faces(
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    z0: f32,
    z1: f32,
    uv: (f32, f32, f32, f32, f32),
    outer_uv: (f32, f32),
    inflate: f32,
) -> Vec<Face> {
    let (u, v, w, h, d) = uv;
    let (ou, ov) = outer_uv;
    let mut out = make_box(x0, x1, y0, y1, z0, z1, u, v, w, h, d, false);
    out.extend(make_box(
        x0 - inflate,
        x1 + inflate,
        y0 - inflate,
        y1 + inflate,
        z0 - inflate,
        z1 + inflate,
        ou,
        ov,
        w,
        h,
        d,
        true,
    ));
    out
}

fn build_head_model() -> Model {
    Model {
        arm_x: 6.0,
        parts: vec![PartDef {
            faces: part_faces(
                -4.0,
                4.0,
                0.0,
                8.0,
                -4.0,
                4.0,
                (0.0, 0.0, 8.0, 8.0, 8.0),
                (32.0, 0.0),
                0.5,
            ),
        }],
    }
}

fn build_model(slim: bool) -> Model {
    let aw = if slim { 3.0 } else { 4.0 };
    let ax = if slim { 5.5 } else { 6.0 };
    let inflate = 0.25;
    Model {
        arm_x: ax,
        parts: vec![
            PartDef {
                faces: part_faces(
                    -4.0,
                    4.0,
                    0.0,
                    8.0,
                    -4.0,
                    4.0,
                    (0.0, 0.0, 8.0, 8.0, 8.0),
                    (32.0, 0.0),
                    0.5,
                ),
            },
            PartDef {
                faces: part_faces(
                    -4.0,
                    4.0,
                    0.0,
                    12.0,
                    -2.0,
                    2.0,
                    (16.0, 16.0, 8.0, 12.0, 4.0),
                    (16.0, 32.0),
                    0.25,
                ),
            },
            PartDef {
                faces: part_faces(
                    -aw * 0.5,
                    aw * 0.5,
                    -12.0,
                    0.0,
                    -2.0,
                    2.0,
                    (40.0, 16.0, aw, 12.0, 4.0),
                    (40.0, 32.0),
                    inflate,
                ),
            },
            PartDef {
                faces: part_faces(
                    -aw * 0.5,
                    aw * 0.5,
                    -12.0,
                    0.0,
                    -2.0,
                    2.0,
                    (32.0, 48.0, aw, 12.0, 4.0),
                    (48.0, 48.0),
                    inflate,
                ),
            },
            PartDef {
                faces: part_faces(
                    -2.0,
                    2.0,
                    -12.0,
                    0.0,
                    -2.0,
                    2.0,
                    (0.0, 16.0, 4.0, 12.0, 4.0),
                    (0.0, 32.0),
                    inflate,
                ),
            },
            PartDef {
                faces: part_faces(
                    -2.0,
                    2.0,
                    -12.0,
                    0.0,
                    -2.0,
                    2.0,
                    (16.0, 48.0, 4.0, 12.0, 4.0),
                    (0.0, 48.0),
                    inflate,
                ),
            },
        ],
    }
}

fn mat_identity() -> [[f32; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn mat_rx(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn mat_ry(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn mat_rz(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

fn mat_mul(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut r = [[0.0f32; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    r
}

fn mat_vec(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = dot(v, v).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

struct Camera {
    pos: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    fwd: [f32; 3],
    focal: f32,
    cx: f32,
    cy: f32,
}

impl Camera {
    fn new(w: usize, h: usize) -> Self {
        Self::view(
            w,
            h,
            [0.0, CAM_TARGET_Y, 0.0],
            CAM_YAW,
            CAM_PITCH,
            CAM_DIST,
            FOV_DEG,
            CAM_ZOOM,
            CAM_CX_FRAC,
            CAM_CY_FRAC,
        )
    }

    fn avatar(w: usize, h: usize) -> Self {
        Self::view(
            w,
            h,
            [0.0, AVATAR_TARGET_Y, 0.0],
            AVATAR_YAW,
            AVATAR_PITCH,
            AVATAR_DIST,
            FOV_DEG,
            AVATAR_ZOOM,
            0.5,
            0.5,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn view(
        w: usize,
        h: usize,
        target: [f32; 3],
        yaw: f32,
        pitch: f32,
        dist: f32,
        fov_deg: f32,
        zoom: f32,
        cx_frac: f32,
        cy_frac: f32,
    ) -> Self {
        let dir = [
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        let pos = [
            target[0] + dir[0] * dist,
            target[1] + dir[1] * dist,
            target[2] + dir[2] * dist,
        ];
        let fwd = norm([-dir[0], -dir[1], -dir[2]]);
        let right = norm(cross(fwd, [0.0, 1.0, 0.0]));
        let up = cross(right, fwd);
        let fov = fov_deg.to_radians();
        let focal = (h as f32 * 0.5) / (fov * 0.5).tan() * zoom;
        Self {
            pos,
            right,
            up,
            fwd,
            focal,
            cx: w as f32 * cx_frac,
            cy: h as f32 * cy_frac,
        }
    }

    fn project(&self, p: [f32; 3]) -> [f32; 3] {
        let d = [
            p[0] - self.pos[0],
            p[1] - self.pos[1],
            p[2] - self.pos[2],
        ];
        let vx = dot(d, self.right);
        let vy = dot(d, self.up);
        let vz = dot(d, self.fwd).max(0.01);
        [
            self.cx + vx / vz * self.focal,
            self.cy - vy / vz * self.focal,
            vz,
        ]
    }
}

fn rot_apply(rot: [[f32; 3]; 3], pivot: [f32; 3], p: [f32; 3]) -> [f32; 3] {
    let q = mat_vec(rot, p);
    [q[0] + pivot[0], q[1] + pivot[1], q[2] + pivot[2]]
}

#[derive(Clone, Copy)]
struct Tri {
    x: [f32; 3],
    y: [f32; 3],
    z: [f32; 3],
    u: [f32; 3],
    v: [f32; 3],
    shade: f32,
    outer: bool,
}

struct Scratch {
    zbuf: Vec<f32>,
    base: Vec<Tri>,
    cape: Vec<Tri>,
    outer: Vec<Tri>,
}

impl Scratch {
    fn new(w: usize, h: usize) -> Self {
        Self {
            zbuf: vec![f32::MAX; w * h],
            base: Vec::with_capacity(80),
            cape: Vec::with_capacity(16),
            outer: Vec::with_capacity(80),
        }
    }
}

#[inline]
fn blend_pixel(buf: &mut [u8], idx: usize, r: f32, g: f32, b: f32, a: f32) {
    if a >= 0.999 {
        buf[idx * 4] = r.clamp(0.0, 255.0) as u8;
        buf[idx * 4 + 1] = g.clamp(0.0, 255.0) as u8;
        buf[idx * 4 + 2] = b.clamp(0.0, 255.0) as u8;
        buf[idx * 4 + 3] = 255;
        return;
    }
    let da = buf[idx * 4 + 3] as f32 / 255.0;
    if da <= 0.0 {
        buf[idx * 4] = r.clamp(0.0, 255.0) as u8;
        buf[idx * 4 + 1] = g.clamp(0.0, 255.0) as u8;
        buf[idx * 4 + 2] = b.clamp(0.0, 255.0) as u8;
        buf[idx * 4 + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        return;
    }
    let oa = a + da * (1.0 - a);
    if oa <= 0.0001 {
        return;
    }
    let dr = buf[idx * 4] as f32;
    let dg = buf[idx * 4 + 1] as f32;
    let db = buf[idx * 4 + 2] as f32;
    let or = (r * a + dr * da * (1.0 - a)) / oa;
    let og = (g * a + dg * da * (1.0 - a)) / oa;
    let ob = (b * a + db * da * (1.0 - a)) / oa;
    buf[idx * 4] = or.clamp(0.0, 255.0) as u8;
    buf[idx * 4 + 1] = og.clamp(0.0, 255.0) as u8;
    buf[idx * 4 + 2] = ob.clamp(0.0, 255.0) as u8;
    buf[idx * 4 + 3] = (oa.clamp(0.0, 1.0) * 255.0).round() as u8;
}

#[allow(clippy::too_many_arguments)]
fn raster_tri(
    buf: &mut [u8],
    zbuf: &mut [f32],
    tex: &[u8],
    tex_w: usize,
    tex_h: usize,
    out_w: usize,
    out_h: usize,
    mut tr: Tri,
) {
    let mut area = (tr.x[1] - tr.x[0]) * (tr.y[2] - tr.y[0])
        - (tr.x[2] - tr.x[0]) * (tr.y[1] - tr.y[0]);
    if area.abs() < 1e-6 {
        return;
    }
    if area < 0.0 {
        tr.x.swap(1, 2);
        tr.y.swap(1, 2);
        tr.z.swap(1, 2);
        tr.u.swap(1, 2);
        tr.v.swap(1, 2);
        area = -area;
    }
    let min_x = tr.x.iter().cloned().fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_x = tr
        .x
        .iter()
        .cloned()
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min((out_w - 1) as f32) as i32;
    let min_y = tr.y.iter().cloned().fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_y = tr
        .y
        .iter()
        .cloned()
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min((out_h - 1) as f32) as i32;
    if max_x < min_x || max_y < min_y {
        return;
    }
    let inv_area = 1.0 / area;
    let iz0 = 1.0 / tr.z[0];
    let iz1 = 1.0 / tr.z[1];
    let iz2 = 1.0 / tr.z[2];
    let (x0, y0, x1, y1, x2, y2) = (tr.x[0], tr.y[0], tr.x[1], tr.y[1], tr.x[2], tr.y[2]);
    let (uz0, uz1, uz2) = (iz0 * tr.u[0], iz1 * tr.u[1], iz2 * tr.u[2]);
    let (vz0, vz1, vz2) = (iz0 * tr.v[0], iz1 * tr.v[1], iz2 * tr.v[2]);
    let (dx0, dy0) = (x2 - x1, y2 - y1);
    let (dx1, dy1) = (x0 - x2, y0 - y2);
    let (dx2, dy2) = (x1 - x0, y1 - y0);
    let step_x0 = -dy0 * inv_area;
    let step_x1 = -dy1 * inv_area;
    let step_x2 = -dy2 * inv_area;
    let step_y0 = dx0 * inv_area;
    let step_y1 = dx1 * inv_area;
    let step_y2 = dx2 * inv_area;
    let eps = -0.001 * inv_area;
    let fx0 = min_x as f32 + 0.5;
    let fy0 = min_y as f32 + 0.5;
    let mut row_b0 = (dx0 * (fy0 - y1) - dy0 * (fx0 - x1)) * inv_area;
    let mut row_b1 = (dx1 * (fy0 - y2) - dy1 * (fx0 - x2)) * inv_area;
    let mut row_b2 = (dx2 * (fy0 - y0) - dy2 * (fx0 - x0)) * inv_area;
    for py in min_y..=max_y {
        let mut b0 = row_b0;
        let mut b1 = row_b1;
        let mut b2 = row_b2;
        let row = py as usize * out_w;
        for px in min_x..=max_x {
            if b0 >= eps && b1 >= eps && b2 >= eps {
                let denom = b0 * iz0 + b1 * iz1 + b2 * iz2;
                if denom > 0.0 {
                    let inv = 1.0 / denom;
                    let idx = row + px as usize;
                    if inv < zbuf[idx] {
                        let u = (b0 * uz0 + b1 * uz1 + b2 * uz2) * inv;
                        let v = (b0 * vz0 + b1 * vz1 + b2 * vz2) * inv;
                        let tx = (u.floor() as i32).clamp(0, tex_w as i32 - 1) as usize;
                        let ty = (v.floor() as i32).clamp(0, tex_h as i32 - 1) as usize;
                        let ti = (ty * tex_w + tx) * 4;
                        let a = tex[ti + 3] as f32 / 255.0;
                        if a >= 0.02 {
                            let r = tex[ti] as f32 * tr.shade;
                            let g = tex[ti + 1] as f32 * tr.shade;
                            let b = tex[ti + 2] as f32 * tr.shade;
                            if tr.outer || a < 0.999 {
                                blend_pixel(buf, idx, r, g, b, a);
                                if tr.outer {
                                    zbuf[idx] = inv;
                                }
                            } else {
                                buf[idx * 4] = r.clamp(0.0, 255.0) as u8;
                                buf[idx * 4 + 1] = g.clamp(0.0, 255.0) as u8;
                                buf[idx * 4 + 2] = b.clamp(0.0, 255.0) as u8;
                                buf[idx * 4 + 3] = 255;
                                zbuf[idx] = inv;
                            }
                        }
                    }
                }
            }
            b0 += step_x0;
            b1 += step_x1;
            b2 += step_x2;
        }
        row_b0 += step_y0;
        row_b1 += step_y1;
        row_b2 += step_y2;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_frame_into(
    scratch: &mut Scratch,
    buf: &mut [u8],
    out_w: usize,
    out_h: usize,
    model: &Model,
    tex: &[u8],
    cape_tex: Option<&[u8]>,
    pose: &Pose,
    cam: &Camera,
) {
    buf.fill(0);
    scratch.zbuf.fill(f32::MAX);
    scratch.base.clear();
    scratch.cape.clear();
    scratch.outer.clear();

    let light = norm([-0.30, 0.80, 0.52]);
    let bob = pose.bob;
    let transforms: [([f32; 3], [[f32; 3]; 3]); 6] = [
        (
            [0.0, 24.0 + bob, 0.0],
            mat_mul(mat_ry(pose.head_yaw), mat_rx(pose.head_pitch)),
        ),
        ([0.0, 12.0 + bob, 0.0], mat_identity()),
        (
            [-model.arm_x, 24.0 + bob, 0.0],
            mat_mul(mat_rz(pose.right_arm_z), mat_rx(pose.right_arm_x)),
        ),
        (
            [model.arm_x, 24.0 + bob, 0.0],
            mat_mul(mat_rz(pose.left_arm_z), mat_rx(pose.left_arm_x)),
        ),
        ([-1.9, 12.0 + bob, -0.1], mat_rx(pose.right_leg_x)),
        ([1.9, 12.0 + bob, -0.1], mat_rx(pose.left_leg_x)),
    ];

    for (pi, part) in model.parts.iter().enumerate() {
        let (pivot, rot) = transforms[pi];
        for face in &part.faces {
            let nw = mat_vec(rot, face.n);
            let c_local = [
                (face.v[0][0] + face.v[1][0] + face.v[2][0] + face.v[3][0]) * 0.25,
                (face.v[0][1] + face.v[1][1] + face.v[2][1] + face.v[3][1]) * 0.25,
                (face.v[0][2] + face.v[1][2] + face.v[2][2] + face.v[3][2]) * 0.25,
            ];
            let cw = rot_apply(rot, pivot, c_local);
            let to_cam = [cam.pos[0] - cw[0], cam.pos[1] - cw[1], cam.pos[2] - cw[2]];
            if dot(nw, to_cam) <= 0.0 {
                continue;
            }
            let shade = 0.76 + 0.24 * dot(nw, light).max(0.0);
            let mut sp = [[0.0f32; 5]; 4];
            let mut ok = true;
            for i in 0..4 {
                let wp = rot_apply(rot, pivot, face.v[i]);
                let p = cam.project(wp);
                if p[2] <= 0.1 {
                    ok = false;
                    break;
                }
                sp[i] = [p[0], p[1], p[2], face.uv[i][0], face.uv[i][1]];
            }
            if !ok {
                continue;
            }
            let mk = |a: usize, b: usize, c: usize| Tri {
                x: [sp[a][0], sp[b][0], sp[c][0]],
                y: [sp[a][1], sp[b][1], sp[c][1]],
                z: [sp[a][2], sp[b][2], sp[c][2]],
                u: [sp[a][3], sp[b][3], sp[c][3]],
                v: [sp[a][4], sp[b][4], sp[c][4]],
                shade,
                outer: face.outer,
            };
            if face.outer {
                scratch.outer.push(mk(0, 1, 2));
                scratch.outer.push(mk(0, 2, 3));
            } else {
                scratch.base.push(mk(0, 1, 2));
                scratch.base.push(mk(0, 2, 3));
            }
        }
    }

    if cape_tex.is_some() {
        let pivot = [0.0, 24.0 + bob, -2.0];
        let rot = mat_rx(0.188_495_6 + pose.cape_sway);
        let faces = make_box(-5.0, 5.0, -16.0, 0.0, -1.0, 0.0, 0.0, 0.0, 10.0, 16.0, 1.0, false);
        for face in &faces {
            let nw = mat_vec(rot, face.n);
            let c_local = [
                (face.v[0][0] + face.v[1][0] + face.v[2][0] + face.v[3][0]) * 0.25,
                (face.v[0][1] + face.v[1][1] + face.v[2][1] + face.v[3][1]) * 0.25,
                (face.v[0][2] + face.v[1][2] + face.v[2][2] + face.v[3][2]) * 0.25,
            ];
            let cw = rot_apply(rot, pivot, c_local);
            let to_cam = [cam.pos[0] - cw[0], cam.pos[1] - cw[1], cam.pos[2] - cw[2]];
            if dot(nw, to_cam) <= 0.0 {
                continue;
            }
            let shade = 0.76 + 0.24 * dot(nw, light).max(0.0);
            let mut sp = [[0.0f32; 5]; 4];
            let mut ok = true;
            for i in 0..4 {
                let wp = rot_apply(rot, pivot, face.v[i]);
                let p = cam.project(wp);
                if p[2] <= 0.1 {
                    ok = false;
                    break;
                }
                sp[i] = [p[0], p[1], p[2], face.uv[i][0], face.uv[i][1]];
            }
            if !ok {
                continue;
            }
            let mk = |a: usize, b: usize, c: usize| Tri {
                x: [sp[a][0], sp[b][0], sp[c][0]],
                y: [sp[a][1], sp[b][1], sp[c][1]],
                z: [sp[a][2], sp[b][2], sp[c][2]],
                u: [sp[a][3], sp[b][3], sp[c][3]],
                v: [sp[a][4], sp[b][4], sp[c][4]],
                shade,
                outer: false,
            };
            scratch.cape.push(mk(0, 1, 2));
            scratch.cape.push(mk(0, 2, 3));
        }
    }

    let base_n = scratch.base.len();
    for i in 0..base_n {
        let tr = scratch.base[i];
        raster_tri(buf, &mut scratch.zbuf, tex, TEX, TEX, out_w, out_h, tr);
    }
    if let Some(cape_tex) = cape_tex {
        let cape_n = scratch.cape.len();
        for i in 0..cape_n {
            let tr = scratch.cape[i];
            raster_tri(
                buf,
                &mut scratch.zbuf,
                cape_tex,
                CAPE_TEX_W,
                CAPE_TEX_H,
                out_w,
                out_h,
                tr,
            );
        }
    }
    scratch.outer.sort_by(|a, b| {
        let da = (a.z[0] + a.z[1] + a.z[2]) / 3.0;
        let db = (b.z[0] + b.z[1] + b.z[2]) / 3.0;
        db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
    });
    let outer_n = scratch.outer.len();
    for i in 0..outer_n {
        let tr = scratch.outer[i];
        raster_tri(buf, &mut scratch.zbuf, tex, TEX, TEX, out_w, out_h, tr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tex() -> Vec<u8> {
        let mut tex = vec![0u8; TEX * TEX * 4];
        for y in 0..TEX {
            for x in 0..TEX {
                let i = (y * TEX + x) * 4;
                tex[i] = (x * 4) as u8;
                tex[i + 1] = (y * 4) as u8;
                tex[i + 2] = 140;
                tex[i + 3] = 255;
            }
        }
        tex
    }

    fn border_opaque(buf: &[u8], w: usize, h: usize) -> bool {
        for x in 0..w {
            for y in [0, h - 1] {
                if buf[(y * w + x) * 4 + 3] != 0 {
                    return true;
                }
            }
        }
        for y in 0..h {
            for x in [0, w - 1] {
                if buf[(y * w + x) * 4 + 3] != 0 {
                    return true;
                }
            }
        }
        false
    }

    #[test]
    fn renders_pose_and_keeps_extremes_inside_frame() {
        let tex = sample_tex();
        let mut r = Renderer::new(300, 400);
        let mut idle = Vec::new();
        let mut wave = Vec::new();
        r.render_into(&tex, false, &Pose::default(), &mut idle);
        assert_eq!(idle.len(), 300 * 400 * 4);
        let opaque = idle.chunks_exact(4).filter(|p| p[3] > 200).count();
        assert!(opaque > 15_000, "frame should contain the character silhouette: {opaque}");
        assert!(!border_opaque(&idle, 300, 400), "idle character touches frame border");
        let extreme = Pose {
            left_leg_x: 0.58,
            right_leg_x: -0.58,
            left_arm_x: -0.58,
            right_arm_x: 0.58,
            left_arm_z: 0.03,
            right_arm_z: -2.05,
            head_yaw: 0.43,
            head_pitch: 0.52,
            bob: -0.87,
            ..Pose::default()
        };
        r.render_into(&tex, false, &extreme, &mut wave);
        assert_ne!(idle, wave);
        assert!(!border_opaque(&wave, 300, 400), "extreme pose touches frame border");
    }
}
