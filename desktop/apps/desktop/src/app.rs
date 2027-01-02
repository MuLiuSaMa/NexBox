//! Rune application bootstrap, backend service lifecycle and main event loop hooks.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::Duration;

use nexbox_lib::host::AppContext;
use rune::{App, AppSpec, CloseResponse, Cx, El, KeyEvent, Tx, WindowSpec, Waker};

use crate::glass::LensCompositor;
use crate::state::AppState;
use crate::{api, fonts, images, windows};

pub fn main_shell_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    crate::ui::set_viewport_size(width, height);
    crate::shell::splash::note_renderer_state(!cx.renderer_kind().is_cpu(), cx.render_tier());
    let (splash_hidden, main_mounted, inited) = crate::shell::with_ui(|u| {
        (u.splash_hidden, u.splash_main_mounted, u.inited)
    });
    if !inited {
        crate::shell::main_layout::init_shell_once_from_view(s, s.now);
    }
    // Fixed root + keyed splash overlay from frame 1: splash node identity never changes across
    // pre-mount/fade (no remount flash exposing home then returning to splash). First frame still has
    // no GPU-only/effect nodes when only splash is present, keeping CPU-first instant paint.
    let mut root = rune::el()
        .key("app-window-root")
        .w_full()
        .h_full()
        .fill(crate::theme::hex(0x000000));
    if main_mounted || splash_hidden {
        root = root.child(crate::ui::squircleize(crate::shell::main_shell_view(s, cx)));
    }
    if !splash_hidden {
        root = root.child(crate::shell::splash::view(s, width, height));
    }
    root
}

pub fn island_window_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    crate::ui::set_viewport_size(width, height);
    crate::views::island::view(s, cx)
}

pub fn lyrics_window_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    crate::ui::set_viewport_size(width, height);
    crate::ui::squircleize(crate::views::desktop_lyrics::view(s, cx))
}

pub fn vertical_window_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    crate::ui::set_viewport_size(width, height);
    crate::ui::squircleize(crate::views::vertical_overlay::view(s, cx))
}

pub fn overlay_native_window_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    crate::ui::squircleize(crate::views::overlay_native::view(s, cx))
}

pub fn mood_window_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    crate::ui::set_viewport_size(width, height);
    crate::ui::squircleize(crate::views::mood::view(s, cx))
}

pub fn sensor_monitor_window_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let (width, height) = cx.window_size();
    crate::ui::set_viewport_size(width, height);
    crate::ui::squircleize(crate::views::sensor_monitor::view(s, cx))
}


fn applied_font_key() -> &'static std::sync::Mutex<String> {
    static KEY: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
    KEY.get_or_init(|| std::sync::Mutex::new(String::new()))
}

/// 主窗口当前是否可见（`on_visibility` 维护）。隐藏到托盘时整窗重绘没有任何观众，
/// `main_layout::background_tick` 据此跳过 MR 律动的常驻 30fps 重绘。默认 true：首次回调前
/// 保持与旧行为一致。
pub(crate) static MAIN_SHOWN: AtomicBool = AtomicBool::new(true);
/// 从隐藏/最小化恢复后强制一次整树重建重绘（GPU 设备重建后确保壁纸/合成器重新上传）。
static MAIN_RESTORED_PENDING: AtomicBool = AtomicBool::new(false);

/// 最小化持续超过这个时长，Rune 释放主窗口的 GPU 设备/交换链（还原时重建）。
const GPU_RELEASE_WHEN_MINIMIZED: Duration = Duration::from_secs(15);
/// 最小化满这个时长就遮住窗口。比 Rune 的释放时限提前一点：Rune 在时限后的第一次事件循环唤醒时释放，
/// 提前量保证窗口一定先被遮住，不会出现"GPU 已释放、窗口还没遮"的空档。
/// 必须小于 `GPU_RELEASE_WHEN_MINIMIZED`。
const CONCEAL_AFTER_MINIMIZED: Duration = Duration::from_millis(14_750);
/// 还原后揭幕前至少完整上屏的帧数、距还原至少等待的时间、兜底最长遮蔽时间。
const RESTORE_REVEAL_MIN_DRAWN: u32 = 3;
const RESTORE_REVEAL_MIN_ELAPSED: Duration = Duration::from_millis(48);
const RESTORE_REVEAL_MAX_WAIT: Duration = Duration::from_millis(600);

// ===== 最小化 → 还原：遮蔽到完整帧再揭幕 =====
// Rune 在最小化持续满 `GPU_RELEASE_WHEN_MINIMIZED` 后释放 GPU 设备，还原时重建。重建后的第一帧里，
// 超过 512px 的图（壁纸）还在离线 worker 上传，Rune 直接跳过不画，于是露出一帧根节点底色——
// 这就是"最小化久了再打开背景黑一下"。Rune 没有让这一帧等上传的开关，但它的揭幕逻辑会尊重应用层的
// `WindowHandle::set_concealed`（DWM cloak）：只要窗口在还原前已被遮住，那一帧就不会被显示。
// 所以：最小化满时限、窗口本来就看不见时把它遮住；还原后连续若干帧完整上屏再揭开。
// 画面内容与平时完全一致，也不会出现低分辨率替身。

/// 主窗口当前是否被我们遮住（`WindowHandle::set_concealed`）。
static MAIN_CONCEALED: AtomicBool = AtomicBool::new(false);
/// 最近一次变为不可见（最小化）的时刻。
static MAIN_HIDDEN_SINCE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// 还原后等待揭幕的进度；`None` 表示不在等待期。
struct RevealProgress {
    drawn: u32,
    since: std::time::Instant,
}
static MAIN_REVEAL: std::sync::Mutex<Option<RevealProgress>> = std::sync::Mutex::new(None);

fn main_init() -> AppState {
    let mut s = AppState::new(api::ctx());
    if let Ok(r) = std::env::var("NEXBOX_INITIAL_ROUTE") {
        if !r.is_empty() {
            s.navigate(&r);
        }
    }
    s
}

pub fn run() {
    // Pure-Rust AppContext (zero Tauri) must be installed before any startup helper reads settings,
    // otherwise an early api::ctx() call would create a throwaway context without window_factory/events.
    let store_build = cfg!(feature = "store-build") || is_store_packaged();
    let ctx = AppContext::new_native(nexbox_lib::host::default_data_dir(), false, store_build);
    api::init_context(ctx.clone());
    // 恢复上次异常退出遗留的网卡聚合系统代理设置（仅当仍归本程序所有）
    nexbox_lib::nic_aggregation::recover_on_startup();

    // 立即在纯后台线程预编译（或从磁盘读取）透镜 WGSL 的 DXBC 字节码，与字体/硬件/GPU 初始化并行；
    // 之后 worker 只需用 create_shader_dxbc 几毫秒建管线，透镜在 Splash 预挂载期就就绪，进主页后不发生底色切换。
    crate::glass::start_lens_shader_preload();

    // Pull LHM sensor child process up immediately in parallel (its init takes ~1-2s and `get_hardware`
    // polls for LHM readiness). Starting it here rather than after `on_ready` removes that serial stall.
    {
        let ctx_sensor = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("nexbox-sensor-early".into())
            .spawn(move || {
                nexbox_lib::host::enter_tokio_runtime();
                nexbox_lib::sensor::start_sensor_process(&ctx_sensor);
            });
    }

    // Decode/parse startup fonts off the UI thread; splash waits on FONT_READY before revealing text UI.
    let _ = std::thread::Builder::new()
        .name("nexbox-font-init".into())
        .spawn(|| {
            nexbox_lib::host::enter_tokio_runtime();
            // 先完成字体注册（Splash 文字门禁的关键路径），再启动 WMI 硬件采集：
            // 把重量级 WMI 并发查询从首帧/GPU/字体初始化最忙的窗口里错开，降低启动 CPU 尖峰。
            fonts::register_startup_fonts();
            fonts::register_custom_fonts_startup();
            let key = crate::api::read_setting::<String>("app-font-family").unwrap_or_else(|| "MiSans".to_string());
            let sans = fonts::sans_list_for_app_font(&key);
            if let Ok(mut g) = applied_font_key().lock() { *g = key; }
            crate::shell::splash::mark_fonts_ready(sans);
            std::thread::sleep(Duration::from_millis(120));
            crate::pages::hardware::hw_data::ensure_hw_loaded();
            crate::pages::hardware::hw_data::ensure_os_short();
        });

    // Windows 首帧前不做 GPU 预热（rune::prewarm_gpu 在 Windows 为空操作；OpenCode 同样在首帧后才起 GPU handover）。

    ctx.set_window_factory(Arc::new(windows::RuneWindowFactory));

    let _ = crate::i18n::current_lang();

    // Pre-create initial AppState so theme settings are known before App configuration.
    let initial_state = AppState::new(ctx.clone());
    let is_dark = initial_state.dark;

    let mut spec = AppSpec::new("新境盒", (1230.0, 771.0), main_init, main_shell_view);
    spec.min_size = Some((1140.0, 715.0));
    // Static family list placeholder (no synchronous font decode); real list applied once background fonts are ready.
    spec.families = (fonts::SANS_FAMILY_LIST, fonts::MONO_FAMILY_LIST);
    spec.poll = Some(app_poll);
    spec.on_key = Some(app_key);
    spec.setup = Some(init_images_waker);

    let is_autostart = std::env::args().any(|a| a == "--autostart");
    nexbox_lib::AUTOSTART_MODE.store(is_autostart, Ordering::SeqCst);

    let ctx_on_ready = ctx.clone();
    let app = App::new_with(spec, move || initial_state)
        .titlebar(rune::Titlebar::new(48.0).controls(false))
        .srgb_blend(true)
        .font_smoothing(rune::FontSmoothing::DirectWrite)
        .compositor(LensCompositor::<AppState>::new())
        .cpu_first(rune::CpuFirst::Auto)
        .prewarm_effects(rune::PrewarmEffects::NONE)
        .color_scheme(if is_dark { rune::ColorScheme::Dark } else { rune::ColorScheme::Light })
        // ResizeSync::On draws synchronously per WM_SIZE onto a 1-buffer DISCARD D3D11 copy swap chain.
        // Off alone still defaults to AutoVsync/Fifo, which leaves compositor_pace disabled and every
        // WM_SIZE unpaced; Mailbox engages Win11 DCompCompositorClock so modal resize coalesces to
        // one draw per vblank tick before layout and ResizeBuffers.
        // Mailbox also paces animation frames to the DWM composition clock (= the panel's refresh),
        // the same cap the React/WebView2 version has (Chromium vsync, no uncapped flags there):
        // poll-driven animations ask for "the next frame" via `wake_after(ZERO)` and land one per tick.
        .resize_sync(rune::ResizeSync::Off)
        .present_mode(rune::wgpu::PresentMode::Mailbox)
        .on_visibility(on_main_visibility)
        // Logs the display refresh rate; with NEXBOX_FRAME_TRACE=1 also per-frame pacing/CPU stats.
        .on_frame_encoded(|e: &rune::FrameEncoded| {
            crate::frame_trace::on_frame_encoded(e);
            crate::shell::splash::note_frame_encoded(e);
            // 还原后的揭幕等待期：数主窗口完整上屏的帧
            if e.outcome() == rune::FrameOutcome::Drawn && e.window().is_none_or(|w| w == "main") {
                if let Ok(mut progress) = MAIN_REVEAL.lock() {
                    if let Some(p) = progress.as_mut() {
                        p.drawn = p.drawn.saturating_add(1);
                    }
                }
            }
        })
        .keep_running()
        // 参考 OpenCode 的 Rune 内存回收模型：把 Rune 的 rest / 持续活动 30s 软清理 / 系统低内存回调接到真实堆回收上。
        // Rune 自带 Windows 堆 trim 是空实现，必须在 App 层调用 HeapOptimizeResources / HeapCompact 才能回收空闲提交页。
        .on_rest(app_on_rest)
        .on_active_trim(app_on_active_trim)
        .on_memory_warning(app_on_memory_warning)
        // 最小化持续超过 `GPU_RELEASE_WHEN_MINIMIZED` 才释放 GPU 设备/交换链/图层池/上传缓冲（节点树与状态保留，
        // 恢复时重建，LensCompositor 按 DeviceKey 自愈）；短时间最小化恢复不重建设备。
        // 长时间最小化还原时第一帧壁纸缺位，由 `restore_cloak_step` 遮蔽到完整帧再揭幕。
        .release_gpu_when_minimized(GPU_RELEASE_WHEN_MINIMIZED)
        .recover_panics(true)
        .on_panic(|_s: &mut AppState, report: &rune::PanicReport, _tx: &mut Tx| {
            log::error!("[Rune Panic] {}", report.details());
            log::logger().flush();
        })
        .on_close_request(on_main_close_request)
        .on_quit(|s: &mut AppState, _tx: &mut Tx| {
            log::info!("[lifecycle] App on_quit fired");
            // 先撤掉单实例的"我在运行"信号：退出途中再启动的进程要成为新实例，不能被转交给一个将死的进程
            #[cfg(windows)]
            crate::bootstrap::remove_single_instance_window();
            crate::tray_menu::close_popup();
            crate::tray::shutdown();
            log::logger().flush();
            cleanup_backend_once(&s.ctx);
            // 释放单实例通道：更新/重启后的下一个进程不必等本进程完全退出就能占位
            rune::release_instance();
        })
        // 再次启动被单实例通道转交到这里（bootstrap::run_entry 的 rune::single_instance）：
        // 把主窗口显示到前台，走托盘点击同一条路径，覆盖 最小化 / 隐藏到托盘 / 节约内存已销毁 三种状态。
        // 不用 Rune 的默认 reopen——它只会还原最小化或被 Rune 隐藏的窗口，不管已销毁的主窗口。
        .on_reopen(|s: &mut AppState, _has_visible_windows: bool, _tx: &mut Tx| {
            crate::tray::show_main_from_tray(&s.ctx);
            true
        })
        // 首帧呈现后标记 splash 已上过屏（同 OpenCode：重活在首帧后/后台线程推进，不在 on_created 阻塞首帧）。
        .on_ready(move |_wh: &rune::WindowHandle| {
            crate::shell::splash::mark_first_frame_presented();
            if !is_autostart {
                nexbox_lib::emit_main_visibility(&ctx_on_ready, true);
            }
            crate::shell::splash::start_background_preload(&ctx_on_ready);
        });
    // Per-stage CPU timings only when tracing: registering the hook makes Rune read a clock at
    // every stage boundary.
    let app = if crate::frame_trace::requested() {
        app.on_frame_stage(crate::frame_trace::on_frame_stage)
    } else {
        app
    };

    windows::set_app_handle(app.handle());

    let mut wspec = WindowSpec::from_app("main", app);
    wspec.options.min_size = Some((1140.0, 715.0));
    wspec.options.resizable = true;
    // 正常启动交给 Rune 原生显示路径（首帧画进隐藏窗口后再亮窗；若首帧含 GPU-only 原语则 DWM cloak 到出帧），
    // 这样既不藏窗等加载，也绝不会亮出未呈现帧的空白窗口。仅自启后台模式保持隐藏。
    wspec.options.visible = !is_autostart;
    if let Some(pos) = nexbox_lib::main_window::read_saved_position(&ctx) {
        if nexbox_lib::main_window::is_on_any_monitor(&ctx, pos) {
            wspec.options.position = Some(pos);
        }
    }

    let ctx_for_created = ctx.clone();
    wspec.on_created = Some(Box::new(move |wh| {
        // 只注册句柄并立刻返回：不在这里手动 show/unminimize（裸 Win32 ShowWindow 会绕过 DWM cloak 闪白屏），
        // 也不在 UI 线程同步跑后端重初始化。
        nexbox_lib::host::install_ui_runtime_guard();
        windows::register_created_window("main", wh, &ctx_for_created);
        // 遮蔽/揭幕状态属于上一个窗口实例，重新创建后作废
        reset_restore_cloak();
        // 会话监控窗口必须归属有消息循环的 UI 线程（接收 WM_QUERYENDSESSION / WM_ENDSESSION），本身创建极快。
        nexbox_lib::display_filter::init_session_watch();
        // 单实例消息窗口同理（接收没提权的第二次启动发来的"显示主窗口"）。
        #[cfg(windows)]
        crate::bootstrap::install_single_instance_window();
        if is_autostart {
            nexbox_lib::emit_main_visibility(&ctx_for_created, false);
        }
        let ctx_bg = ctx_for_created.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("nexbox-backend-init".into())
            .spawn(move || {
                // Let frame 1 splash raster + BitBlt finish first (autostart hidden window doesn't wait on frames).
                let deadline = std::time::Instant::now() + Duration::from_millis(300);
                while !is_autostart
                    && !crate::shell::splash::is_first_frame_presented()
                    && std::time::Instant::now() < deadline
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                init_backend_services_once(&ctx_bg);
            })
        {
            log::error!("[nexbox-rune] failed to spawn backend init thread: {e}");
            init_backend_services_once(&ctx_for_created);
        }
    }));

    log::info!("[nexbox-rune] starting Rune window loop (pure Rust, zero Tauri)");
    rune::run_windows(move |_displays| vec![wspec.boxed()]);
    log::info!("[nexbox-rune] run_windows event loop returned (clean loop exit)");
    log::logger().flush();
}

fn init_images_waker(_s: &mut AppState, waker: Waker) {
    api::set_waker(waker.clone());
    let w = waker.clone();
    nexbox_lib::mcp_server::ui_bridge::set_waker(std::sync::Arc::new(move || w()));
    images::ImgCache::init(waker);
}

// ── Windows 堆空闲页回收（对齐 OpenCode `lib.rs` 的 purge_free_pages / optimize_windows_heaps_bg）──
// 不使用 `EmptyWorkingSet` 伪回收（它只把页赶到页面文件，Private Bytes 不减且恢复时造成缺页卡顿）。
#[cfg(windows)]
static WIN_HEAP_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
/// `u64::MAX` 表示进程内尚未执行过 bg 堆优化，首次调用不受冷却限制。
#[cfg(windows)]
static LAST_WIN_HEAP_BG_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

#[cfg(windows)]
struct WinHeapOpGuard;

#[cfg(windows)]
impl Drop for WinHeapOpGuard {
    fn drop(&mut self) {
        WIN_HEAP_IN_FLIGHT.store(false, Ordering::Release);
    }
}

#[cfg(windows)]
fn try_acquire_win_heap_op() -> Option<WinHeapOpGuard> {
    WIN_HEAP_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()
        .map(|_| WinHeapOpGuard)
}

/// `HeapSetInformation(NULL, HeapOptimizeResources, ...)`：修剪 SegmentHeap/NT 堆前端 LFH/VS 缓存并去提交已释放页。
#[cfg(windows)]
fn optimize_windows_heaps_once() {
    use windows_sys::Win32::System::Memory::{HeapSetInformation, HeapOptimizeResources};
    use windows_sys::Win32::System::SystemServices::{
        HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
    };
    let info = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
        Flags: 0,
    };
    unsafe {
        let _ = HeapSetInformation(
            std::ptr::null_mut(),
            HeapOptimizeResources,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of::<HEAP_OPTIMIZE_RESOURCES_INFORMATION>(),
        );
    }
}

/// `HeapCompact(GetProcessHeap(), 0)`：合并并去提交默认进程堆后端空闲子段。仅在空闲 rest 同步执行。
#[cfg(windows)]
fn compact_process_heap_once() {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapCompact};
    unsafe {
        let heap = GetProcessHeap();
        if !heap.is_null() {
            let _ = HeapCompact(heap, 0);
        }
    }
}

/// 后台线程执行 `HeapOptimizeResources`（默认 85s 冷却 + 单飞锁），不占 UI 线程、不加额外周期唤醒。
/// `force = true` 用于窗口隐藏/最小化、系统内存告警等明确空闲时机，绕过冷却但仍受非阻塞单飞锁保护。
#[cfg(windows)]
fn optimize_windows_heaps_bg_impl(force: bool, with_compact: bool) {
    use std::time::Instant;
    static BOOT: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let now_ms = BOOT.get_or_init(Instant::now).elapsed().as_millis().min(u64::MAX as u128) as u64;
    let prev = LAST_WIN_HEAP_BG_MS.load(Ordering::Relaxed);
    if !force && prev != u64::MAX && now_ms.saturating_sub(prev) < 85_000 {
        return;
    }
    if LAST_WIN_HEAP_BG_MS
        .compare_exchange(prev, now_ms, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    let Some(guard) = try_acquire_win_heap_op() else {
        return;
    };
    if std::thread::Builder::new()
        .name("win-heap-opt".into())
        .spawn(move || {
            let _guard = guard;
            optimize_windows_heaps_once();
            if with_compact {
                // 窗口已不可见时在后台合并默认堆空洞并去提交，不会卡 UI 帧。
                compact_process_heap_once();
            }
        })
        .is_err()
    {
        // spawn 失败时闭包已被 drop（guard 随之释放锁），回滚冷却时间戳避免空等 85s。
        LAST_WIN_HEAP_BG_MS.store(prev, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn optimize_windows_heaps_bg() {
    optimize_windows_heaps_bg_impl(false, false);
}

#[cfg(not(windows))]
fn optimize_windows_heaps_bg() {}

/// 完全空闲 `on_rest` 时的完整堆整理；若后台堆优化正在进行则非阻塞跳过，绝不与后台堆锁叠加。
#[cfg(windows)]
fn purge_free_pages_sync() {
    let Some(_guard) = try_acquire_win_heap_op() else {
        return;
    };
    optimize_windows_heaps_once();
    compact_process_heap_once();
}

#[cfg(not(windows))]
fn purge_free_pages_sync() {}

fn app_on_rest(_s: &mut AppState, _tx: &mut Tx) -> bool {
    // 注意：这里不要调 tx.request_cold_trim()——它会再触发重绘/重新填充缓存，导致每 5s 反复进 rest 抖动；
    // Rune 在进入 on_rest 前已自行完成冷缓存回收，这里只压缩系统堆（Rune Windows 自带堆 trim 是空实现）。
    purge_free_pages_sync();
    false
}

fn app_on_active_trim(_s: &mut AppState, _tx: &mut Tx) -> bool {
    optimize_windows_heaps_bg();
    false
}

fn app_on_memory_warning(_s: &mut AppState, _tx: &mut Tx) -> bool {
    #[cfg(windows)]
    optimize_windows_heaps_bg_impl(true, true);
    #[cfg(not(windows))]
    optimize_windows_heaps_bg();
    false
}

/// 原版最小化行为：`EmptyWorkingSet` 清空当前进程工作集，使最小化后任务管理器内存立刻降到几十 MB。
#[cfg(windows)]
fn trim_own_working_set() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn EmptyWorkingSet(hProcess: *mut core::ffi::c_void) -> i32;
    }
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn trim_own_working_set() {}

/// 主窗口当前是否处于可见（非最小化/隐藏）状态；用于隐藏期间不再后台解码壁纸等大图。
pub(crate) fn is_main_shown() -> bool {
    MAIN_SHOWN.load(Ordering::SeqCst)
}

fn sync_main_concealed_flag() -> bool {
    let c = windows::main_window().is_some_and(|wh| wh.is_concealed());
    MAIN_CONCEALED.store(c, Ordering::SeqCst);
    c
}

fn on_main_visibility(s: &mut AppState, shown: bool, tx: &mut Tx) {
    let _ = sync_main_concealed_flag();
    let was_shown = MAIN_SHOWN.swap(shown, Ordering::SeqCst);
    nexbox_lib::emit_main_visibility(&s.ctx, shown);
    if !shown {
        // 记下最小化时刻：满 GPU 释放时限后由 `restore_cloak_step` 把还看不见的窗口遮住。
        if let Ok(mut since) = MAIN_HIDDEN_SINCE.lock() {
            if since.is_none() {
                *since = Some(std::time::Instant::now());
            }
        }
        let was_revealing = MAIN_REVEAL.lock().map(|mut p| p.take().is_some()).unwrap_or(false);
        // 被遮住的窗口此刻并不处于最小化（被整个盖住或被隐藏到托盘）：没人看得见不完整帧，不必再遮
        let concealed_but_not_minimized = MAIN_CONCEALED.load(Ordering::SeqCst)
            && !windows::main_window().is_some_and(|wh| wh.is_minimized() == Some(true));
        if was_revealing || concealed_but_not_minimized {
            // 还原后等揭幕的途中又被最小化/盖住：同样此刻没人看得见不完整帧，直接揭开并复位。
            reveal_main_window();
        }
        tx.wake_after(CONCEAL_AFTER_MINIMIZED + Duration::from_millis(250));
        // 隐藏/最小化：不再丢弃壁纸/透镜底图/图片缓存（恢复时重新解码路径可能拿到失效句柄导致黑屏，
        // 清图标缓存还会让恢复瞬间图标闪空）；由 EmptyWorkingSet 把这些页压出工作集即可，
        // 任务管理器专用工作集照样能降到几十 MB，恢复时无需重解码、即时显示。
        tx.release_damage_copy();
        #[cfg(windows)]
        optimize_windows_heaps_bg_impl(true, true);
        // 恢复原版“最小化立刻把工作集降到几十 MB”的行为；2.5s 后 GPU 设备已释放，再压一次工作集。
        trim_own_working_set();
        let _ = std::thread::Builder::new()
            .name("nexbox-ws-retrim".into())
            .spawn(|| {
                std::thread::sleep(Duration::from_millis(2500));
                if !is_main_shown() {
                    trim_own_working_set();
                }
            });
    } else if !was_shown {
        // 重新可见：立刻补一帧并强制一次重建重绘，避免隐藏期间被跳过的 MR/动画状态在下次定时器才补上。
        if let Ok(mut since) = MAIN_HIDDEN_SINCE.lock() {
            *since = None;
        }
        if MAIN_CONCEALED.load(Ordering::SeqCst) {
            // 从遮蔽状态还原：GPU 设备正在重建，第一帧里壁纸还在离线上传、画不出来。
            // 保持遮蔽，等连续几帧完整上屏再揭开（`restore_cloak_step` / `on_frame_encoded` 推进）。
            if let Ok(mut progress) = MAIN_REVEAL.lock() {
                *progress = Some(RevealProgress { drawn: 0, since: std::time::Instant::now() });
            }
        }
        MAIN_RESTORED_PENDING.store(true, Ordering::SeqCst);
        tx.wake_after(Duration::ZERO);
    }
}

/// 还原遮蔽状态机，每次轮询推进（最小化期间 Rune 照样跑轮询）。返回 `true` 表示处于揭幕等待期、需要连续重画出帧。
fn restore_cloak_step(tx: &mut Tx) -> bool {
    if !is_main_shown() {
        let concealed = sync_main_concealed_flag();
        // Some(true)=最小化中，Some(false)=已显示且未最小化， None=尚无窗口/被隐藏
        let minimized = windows::main_window().and_then(|wh| wh.is_minimized());
        if concealed && minimized == Some(false) {
            // 窗口已不再最小化但可见性回调还没来：按还原处理进入揭幕等待（有兜底时限，不会一直被遮着）。
            begin_reveal_wait();
        } else if !concealed && minimized == Some(true) {
            // 最小化满 `CONCEAL_AFTER_MINIMIZED`：窗口此刻本来就看不见，把它遮住，等还原后完整帧就绪再揭开。
            // 只对真正最小化的窗口做（被别的窗口整个盖住时 Rune 不释放 GPU，也就不遮）。
            let elapsed = MAIN_HIDDEN_SINCE.lock().ok().and_then(|since| *since).map(|t| t.elapsed());
            if let Some(elapsed) = elapsed {
                if elapsed >= CONCEAL_AFTER_MINIMIZED {
                    if windows::main_window().is_some_and(|wh| wh.set_concealed(true)) {
                        MAIN_CONCEALED.store(true, Ordering::SeqCst);
                        log::info!("[RestoreCloak] 最小化 {elapsed:?}，遮蔽主窗口直到还原后完整帧就绪");
                    }
                } else {
                    // 还没到时限：到点再来看
                    tx.wake_after(CONCEAL_AFTER_MINIMIZED - elapsed + Duration::from_millis(100));
                }
            }
            return false;
        } else {
            return false;
        }
    }
    reveal_wait_step(tx)
}

/// 进入揭幕等待期（已在等待中则不打断计时）。
fn begin_reveal_wait() {
    let mut progress = MAIN_REVEAL.lock().unwrap_or_else(|e| e.into_inner());
    if progress.is_none() {
        *progress = Some(RevealProgress { drawn: 0, since: std::time::Instant::now() });
    }
}

/// 揭幕等待期：连续出帧，等主窗口完整上屏够多帧再揭开。返回 `true` 表示仍在等待、需要重画。
fn reveal_wait_step(tx: &mut Tx) -> bool {
    let revealing = MAIN_REVEAL.lock().map(|p| p.is_some()).unwrap_or(false);
    if !revealing {
        // 不在等待期却还遮着（上一次揭幕失败）：重试
        if sync_main_concealed_flag() {
            reveal_main_window();
        }
        return false;
    }
    let mut progress = MAIN_REVEAL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(p) = progress.as_mut() else { return false };
    tx.wake_after(Duration::from_millis(16));
    let waited = p.since.elapsed();
    let drawn = p.drawn;
    let settled = drawn >= RESTORE_REVEAL_MIN_DRAWN && waited >= RESTORE_REVEAL_MIN_ELAPSED;
    if settled || waited >= RESTORE_REVEAL_MAX_WAIT {
        *progress = None;
        drop(progress);
        reveal_main_window();
        log::info!("[RestoreCloak] 还原后揭幕：完整上屏 {drawn} 帧，等待 {waited:?}");
    }
    true
}

/// 揭开被 `restore_cloak_step` 遮住的主窗口（没遮着时只清等待状态）。
fn reveal_main_window() {
    if let Ok(mut progress) = MAIN_REVEAL.lock() {
        *progress = None;
    }
    if sync_main_concealed_flag() {
        if windows::main_window().is_some_and(|wh| wh.set_concealed(false)) {
            MAIN_CONCEALED.store(false, Ordering::SeqCst);
        } else {
            log::warn!("[RestoreCloak] 揭幕失败，稍后重试");
        }
    }
}

/// 主窗口（重新）创建时调用：遮蔽/揭幕状态随旧窗口实例作废。
fn reset_restore_cloak() {
    MAIN_CONCEALED.store(false, Ordering::SeqCst);
    if let Ok(mut progress) = MAIN_REVEAL.lock() {
        *progress = None;
    }
    if let Ok(mut since) = MAIN_HIDDEN_SINCE.lock() {
        *since = None;
    }
}

fn on_main_close_request(s: &mut AppState, tx: &mut Tx) -> CloseResponse {
    log::info!("[lifecycle] main window close request received");
    if nexbox_lib::main_window::is_main_being_destroyed() {
        return CloseResponse::Close;
    }
    if nexbox_lib::main_window::memory_saving_enabled()
        && nexbox_lib::main_window::destroy_main_window(&s.ctx)
    {
        return CloseResponse::Defer;
    }
    nexbox_lib::main_window::save_current_position(&s.ctx);
    crate::shell::close_dialog::handle_title_close(s);
    tx.instant();
    CloseResponse::Defer
}

fn app_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    crate::shell::main_key_handler(s, ev, tx)
}

fn app_poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    s.now = now;
    nexbox_lib::overlay_panel::set_hardware_ui_active(
        s.route == "/hardware" && MAIN_SHOWN.load(std::sync::atomic::Ordering::SeqCst),
    );
    crate::pages::hardware::perf::set_perf_ui_active(
        s.route == "/hardware" && s.pages.hardware.tab_index == 2,
    );
    if crate::glass::perf_a1() {
        note_main_poll_now(now);
    }
    {
        static GPU_LOG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if now >= 2.0 && !GPU_LOG.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::info!("[Rune] GPU adapter: {}", crate::windows::gpu_adapter_debug());
        }
    }
    if let Ok(dir) = std::env::var("NEXBOX_HOT_DIR") {
        static LAST_ROUTE: std::sync::OnceLock<std::sync::Mutex<String>> = std::sync::OnceLock::new();
        let cell = LAST_ROUTE.get_or_init(|| std::sync::Mutex::new(String::new()));
        if let Ok(mut last) = cell.lock() {
            if *last != s.route {
                *last = s.route.clone();
                let dir = std::path::PathBuf::from(dir);
                let tmp = dir.join("current_route.txt.tmp");
                if std::fs::write(&tmp, &s.route).is_ok() {
                    let _ = std::fs::rename(&tmp, dir.join("current_route.txt"));
                }
            }
        }
    }
    // Live font family switch (`font-context.tsx` --app-font-family), checked at most every 1s.
    {
        use std::sync::atomic::{AtomicU64, Ordering as AOrd};
        static LAST_FONT_CHECK_MS: AtomicU64 = AtomicU64::new(0);
        let wall_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let prev = LAST_FONT_CHECK_MS.load(AOrd::Relaxed);
        if wall_ms.saturating_sub(prev) >= 1000 && LAST_FONT_CHECK_MS.compare_exchange(prev, wall_ms, AOrd::Relaxed, AOrd::Relaxed).is_ok() {
            let cur_key = crate::api::read_setting::<String>("app-font-family").unwrap_or_else(|| "MiSans".to_string());
            let changed_key = match applied_font_key().lock() {
                Ok(g) => *g != cur_key,
                Err(_) => false,
            };
            if changed_key {
                let sans = fonts::sans_list_for_app_font(&cur_key);
                tx.set_font_families(sans, fonts::MONO_FAMILY_LIST);
                if let Ok(mut g) = applied_font_key().lock() { *g = cur_key; }
            }
        }
    }
    {
        static ADS_INIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !ADS_INIT.swap(true, std::sync::atomic::Ordering::SeqCst) {
            crate::comp::ad::ensure_ads_loaded(s);
        }
    }
    let mut changed = false;
    if MAIN_RESTORED_PENDING.swap(false, Ordering::SeqCst) {
        // 恢复可见：强制重建一次（壁纸/合成器纹理在 GPU 设备重建后重新上传），杜绝恢复后黑屏。
        changed = true;
    }
    // 没提权的第二次启动通过单实例消息窗口请求显示主窗口：在这里处理（见 bootstrap::single_instance_proc）
    #[cfg(windows)]
    if crate::bootstrap::SHOW_MAIN_REQUESTED.swap(false, Ordering::SeqCst) {
        crate::tray::show_main_from_tray(&s.ctx);
        changed = true;
    }
    // 揭幕等待期要连续出帧；失败重试也在这里
    if restore_cloak_step(tx) {
        changed = true;
    }
    {
        // `wake_ui` alone doesn't rebuild the view when poll returns false: rebuild once when background
        // static hardware info finishes (or errors) so Home hardware cards populate right after reveal.
        static PREV_HW_DONE: AtomicBool = AtomicBool::new(false);
        let hw_done_now = crate::pages::hardware::hw_data::shared_hw().is_some()
            || crate::pages::hardware::hw_data::hw_error().is_some();
        if PREV_HW_DONE.swap(hw_done_now, Ordering::Relaxed) != hw_done_now && hw_done_now {
            changed = true;
        }
    }
    // Frame-trace attribution: remember which pollers asked for this redraw (`NEXBOX_FRAME_TRACE`).
    use crate::frame_trace::{note_source, src};

    // Sync theme/language/glass from settings.json external edits occasionally (every ~2s).
    // Handled cheaply inside page polls or settings save paths.

    if crate::mcp_bridge::poll(s, tx) {
        changed = true;
        note_source(src::EVENTS);
    }

    let events = api::drain_events(256);
    if !events.is_empty() {
        if crate::glass::perf_a1() {
            // A1: always deliver every event to both handlers/listeners, but only set main `changed`
            // when state read by main-window views actually changed (or a discrete event arrived).
            let mut events_changed = false;
            for (ev_name, payload) in &events {
                let ev_changed = match ev_name.as_str() {
                    "music:position" => {
                        let before = (
                            s.music_playing,
                            s.music_duration_ms,
                            s.pages.music.music.is_playing,
                            s.pages.music.music.duration.to_bits(),
                            s.pages.music.music.current_song.as_ref().map(|c| (c.id.clone(), c.duration)),
                        );
                        handle_global_event(s, ev_name, payload);
                        s.dispatch_event(ev_name, payload);
                        before
                            != (
                                s.music_playing,
                                s.music_duration_ms,
                                s.pages.music.music.is_playing,
                                s.pages.music.music.duration.to_bits(),
                                s.pages.music.music.current_song.as_ref().map(|c| (c.id.clone(), c.duration)),
                            )
                    }
                    "external-player:state" => {
                        let before = (
                            s.pages.music.music.external_track.clone(),
                            s.pages.music.music.external_playing,
                            s.pages.music.music.external_duration_ms,
                        );
                        handle_global_event(s, ev_name, payload);
                        s.dispatch_event(ev_name, payload);
                        before
                            != (
                                s.pages.music.music.external_track.clone(),
                                s.pages.music.music.external_playing,
                                s.pages.music.music.external_duration_ms,
                            )
                    }
                    "island:alive" | "island:snapshot" => {
                        let before_snap = s.island_snapshot.clone();
                        handle_global_event(s, ev_name, payload);
                        s.dispatch_event(ev_name, payload);
                        before_snap != s.island_snapshot
                    }
                    // Outbound self-loop mirror events with zero AppState/backend listeners (verified by
                    // grep: only `emit` sites exist) and vertical-overlay push events consumed solely by
                    // the `vertical-overlay` window's state (rebuilt by its own `.poll` fingerprint).
                    "island:music-progress"
                    | "vertical-overlay-data"
                    | "vertical-overlay-settings"
                    | "nexbox-rune-vo-settings-init"
                    | "nexbox-rune-vo-hw-init"
                    | "desktop-lyrics:unlock-btn"
                    | "desktop-lyrics:time"
                    | "desktop-lyrics:data"
                    | "desktop-lyrics:settings"
                    | "desktop-lyrics:state" => {
                        handle_global_event(s, ev_name, payload);
                        s.dispatch_event(ev_name, payload);
                        false
                    }
                    _ => {
                        handle_global_event(s, ev_name, payload);
                        s.dispatch_event(ev_name, payload);
                        true
                    }
                };
                events_changed |= ev_changed;
            }
            if events_changed {
                changed = true;
                note_source(src::EVENTS);
            }
        } else {
            let only_position = events.iter().all(|(n, _)| n == "music:position");
            for (ev_name, payload) in events {
                handle_global_event(s, &ev_name, &payload);
                s.dispatch_event(&ev_name, &payload);
            }
            let exp_open = s.pages.music.music.expanded_player && s.route == "/music";
            if !(only_position && exp_open) {
                changed = true;
                note_source(src::EVENTS);
            }
        }
    }

    let tagged = api::drain_tagged_results();
    if !tagged.is_empty() {
        for (tag, res) in tagged {
            s.query_results.insert(tag, res);
        }
        changed = true;
        note_source(src::EVENTS);
    }

    let before_toasts = s.toasts.len();
    s.toasts.retain(|t| t.expires_at > now);
    if s.toasts.len() != before_toasts {
        changed = true;
        note_source(src::EVENTS);
    }

    if crate::pages::poll_route(s, now, tx) {
        changed = true;
        note_source(src::ROUTE);
    }
    if s.route != "/music" {
        // 离开音乐页时重置底部播放条入场计时，下次进入重新播放滑入动画。
        s.pages.music.bar_enter_t0 = 0.0;
        let ctx_m = s.ctx.clone();
        let music_ui_tick = if crate::glass::perf_a1() {
            // Desktop lyrics window drives its own 33ms view commits in its window `.poll`; only
            // main-window embedded island still needs `ui_tick` progress rebuilds here.
            s.island_expanded
        } else {
            s.pages.music.music.desktop_lyrics_visible || s.island_expanded
        };
        if s.pages.music.music.poll(&ctx_m, now, tx, music_ui_tick) {
            changed = true;
            note_source(src::MUSIC);
        }
    }

    if crate::pages::music::lyrics_views::poll(s, now, tx) {
        changed = true;
        note_source(src::LYRICS);
    }
    if crate::pages::music::player_modes::mv_overlay::poll(s, now, tx) { changed = true; note_source(src::OTHER); }
    if crate::comp::remote_access::poll(s, now, tx) { changed = true; note_source(src::OTHER); }
    if !crate::glass::perf_a1() && crate::views::vertical_overlay::poll(s, now, tx) { changed = true; note_source(src::OTHER); }
    if crate::views::sensor_monitor::poll(s, now, tx) { changed = true; note_source(src::OTHER); }
    if crate::views::mood::poll(s, now, tx) { changed = true; note_source(src::OTHER); }
    if crate::shell::shell_poll(s, now, tx) { changed = true; }
    crate::shell::island_bridges::init(s);
    if crate::shell::island_bridges::poll(s, now, tx) {
        changed = true;
        note_source(src::ISLAND);
    }
    changed
}

// ── A1: per-window `.poll` hooks for secondary `SharedWindowSpec` windows ──
//
// All Rune window `poll`s run on the UI thread (shared `AppState` lives in `Rc<RefCell<Option<S>>>`).
// Each window host's `now` clock counts from its own `wall_start` (`rune-host` window `init.rs`), so a
// secondary window's raw `now` has a different origin than main `app_poll`'s `now` (the clock behind
// `s.now`, `m.last_position_wall_ms` and `m.dl_lock_poll_at`). `MAIN_POLL_CLOCK` anchors main `now` to
// an `Instant` so secondary polls can derive a smooth clock on main's domain without touching it wrongly.
thread_local! {
    static MAIN_POLL_CLOCK: std::cell::RefCell<Option<(f64, std::time::Instant)>> =
        const { std::cell::RefCell::new(None) };
    static LAST_VO_VIEW_SIG: std::cell::RefCell<Option<(nexbox_lib::overlay_panel::OverlaySettings, bool, String, i64)>> =
        const { std::cell::RefCell::new(None) };
}

fn note_main_poll_now(now: f64) {
    MAIN_POLL_CLOCK.with(|c| *c.borrow_mut() = Some((now, std::time::Instant::now())));
}

fn synced_main_now(fallback: f64) -> f64 {
    MAIN_POLL_CLOCK.with(|c| {
        c.borrow()
            .as_ref()
            .map(|(t0, at)| *t0 + at.elapsed().as_secs_f64())
            .unwrap_or(fallback)
    })
}

/// Mirrors `MusicState::poll`'s lock-hook cursor tracking (`pages/music/store.rs` `poll_lock_hook`) so
/// the desktop-lyrics unlock badge stays fresh on the lyrics window's own wake cadence even when main
/// `app_poll` is idle. Callers apply the shared `dl_lock_poll_at` 200ms gate.
fn poll_dl_lock_hook(m: &mut crate::pages::music::model::MusicState, ctx: &AppContext) {
    let mut inside = false;
    let mut hover = false;
    if let Some(w) = ctx.get_webview_window("desktop-lyrics") {
        if let (Ok(pos), Ok(size), Ok(cur)) = (
            w.outer_position(),
            w.outer_size(),
            nexbox_lib::utils::cursor::get_cursor_position(),
        ) {
            let cw = size.width as i32;
            let ch = size.height as i32;
            inside = cur.x >= pos.x && cur.x <= pos.x + cw && cur.y >= pos.y && cur.y <= pos.y + ch;
            if inside && !m.desktop_lyrics_hide_unlock_btn {
                let uw = cw.min(120).max(0);
                let ux = pos.x + (cw - uw) / 2;
                hover = cur.x >= ux && cur.x <= ux + uw && cur.y >= pos.y && cur.y <= pos.y + 50;
            }
        }
    }
    let visible = inside && !m.desktop_lyrics_hide_unlock_btn;
    let armed = visible;
    let _ = nexbox_lib::utils::lyrics_btn::set_lyrics_unlock_hook_armed(armed);
    if visible != m.desktop_lyrics_unlock_btn_visible || hover != m.desktop_lyrics_unlock_btn_hover {
        m.desktop_lyrics_unlock_btn_visible = visible;
        m.desktop_lyrics_unlock_btn_hover = hover;
        let _ = ctx.emit(
            "desktop-lyrics:unlock-btn",
            serde_json::json!({ "visible": visible, "hover": hover }),
        );
    }
}

/// Own `.poll` of the `"desktop-lyrics"` `SharedWindowSpec` (only attached when `perf_a1()`).
/// Runs `desktop_lyrics::tick` on this window's loop; `tx.local_only()` marks `one.stays_local()` so
/// Rune's `run_frame_poll` / follow-up polls set local `ran = true` (rebuilding ONLY this window's
/// view) without `ran_shared` / `notify_state_changed` bumping the shared revision for main window.
pub(crate) fn desktop_lyrics_window_poll(s: &mut AppState, _win_now: f64, tx: &mut Tx) -> bool {
    let now = synced_main_now(s.now);
    s.now = now;

    // Keep lock-unlock hover state fresh on the lyrics window's own wake cadence; shares
    // `dl_lock_poll_at` with `MusicState::poll` so the 200ms gate is never run twice.
    {
        let m = &mut s.pages.music.music;
        if m.desktop_lyrics_visible && m.desktop_lyrics_locked && now >= m.dl_lock_poll_at {
            m.dl_lock_poll_at = now + 0.2;
            let ctx = s.ctx.clone();
            poll_dl_lock_hook(m, &ctx);
        } else if !m.desktop_lyrics_locked
            && (m.desktop_lyrics_unlock_btn_visible || m.desktop_lyrics_unlock_btn_hover)
        {
            m.desktop_lyrics_unlock_btn_visible = false;
            m.desktop_lyrics_unlock_btn_hover = false;
            let _ = nexbox_lib::utils::lyrics_btn::set_lyrics_unlock_hook_armed(false);
        }
    }

    let locked_before = s.pages.music.music.desktop_lyrics_locked;
    let changed = crate::views::desktop_lyrics::tick(s, now, tx);
    if changed && s.pages.music.music.desktop_lyrics_locked == locked_before {
        // Pure lyrics-window visual update: commit only this window. Lock-state transitions still
        // propagate through shared revision.
        tx.local_only();
    }
    changed
}

/// Own `.poll` of the `"vertical-overlay"` `SharedWindowSpec` (only attached when `perf_a1()`).
/// Runs `views::vertical_overlay::poll` (1s `tick_bucket` clock + position persistence + 250ms self
/// wake while visible) and also diffs every `s.pages.vertical_overlay` field read by its `view`
/// (settings, settings_loaded, hardware) so hardware/settings pushes delivered via main `drain_events`
/// or settings page writes still rebuild this window — locally, never waking main via shared revision.
pub(crate) fn vertical_overlay_window_poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let base_changed = crate::views::vertical_overlay::poll(s, now, tx);
    let st = &s.pages.vertical_overlay;
    let sig = (
        st.settings.clone(),
        st.settings_loaded,
        st.hardware.as_ref().map(|h| format!("{h:?}")).unwrap_or_default(),
        st.tick_bucket,
    );
    let view_data_changed = LAST_VO_VIEW_SIG.with(|c| {
        let mut prev = c.borrow_mut();
        let changed = prev.as_ref().is_some_and(|p| p != &sig);
        *prev = Some(sig);
        changed
    });
    let changed = base_changed || view_data_changed;
    if changed {
        tx.local_only();
    }
    changed
}

fn handle_global_event(s: &mut AppState, event: &str, p: &serde_json::Value) {
    {
        let ctx_c = s.ctx.clone();
        let now_v = s.now;
        s.pages.music.music.handle_backend_event(&ctx_c, event, p, now_v);
    }
    match event {
        "music:position" => {
            if let Some(pos) = p.get("positionMs").or_else(|| p.get("position_ms")).and_then(|v| v.as_u64()) {
                s.music_position_ms = pos;
            }
            if let Some(dur) = p.get("durationMs").or_else(|| p.get("duration_ms")).and_then(|v| v.as_u64()) {
                s.music_duration_ms = dur;
            }
            if let Some(pl) = p.get("playing").and_then(|v| v.as_bool()) {
                s.music_playing = pl;
            }
        }
        "island:snapshot" => {
            s.island_snapshot = p.clone();
        }
        _ => {}
    }
}

static SERVICES_INIT: AtomicBool = AtomicBool::new(false);
static CLEANUP_ONCE: Once = Once::new();

fn is_store_packaged() -> bool {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_lowercase().contains("\\windowsapps\\"))
        .unwrap_or(false)
}

pub fn init_backend_services_once(ctx: &AppContext) {
    if SERVICES_INIT.swap(true, Ordering::SeqCst) {
        return;
    }
    let ctx = ctx.clone();
    log::info!("[nexbox-rune] initializing backend services (native host)");
    nexbox_lib::host::enter_tokio_runtime();

    // Display filter session watch is created on the UI thread in `on_created` (needs its message loop).
    nexbox_lib::community_tools::init_community_download_dir(&ctx);

    nexbox_lib::music_api::audio_proxy::set_app_handle(ctx.clone());
    let ctx_music = ctx.clone();
    nexbox_lib::host::async_rt::spawn(async move {
        nexbox_lib::music_api::init_cookie_cache(&ctx_music).await;
        match nexbox_lib::music_api::audio_proxy::start_audio_proxy().await {
            Ok(port) => log::info!("[MusicAPI] audio proxy started on port {port}"),
            Err(e) => log::error!("[MusicAPI] failed to start audio proxy: {e}"),
        }
    });

    // 托盘提前到慢速外部初始化之前创建（不再调后端 native_tray，避免双托盘图标）；窗口已先亮出，不再出现先托盘后窗口。
    crate::tray::init(&ctx);

    nexbox_lib::nvidia_driver_download::warm_cache_on_startup(&ctx);
    nexbox_lib::remote_access::init(&ctx);
    nexbox_lib::mcp_server::init(&ctx);
    nexbox_lib::sensor::start_sensor_process(&ctx);

    let _ = nexbox_lib::utils::cursor::install_lyrics_move_clamp(&ctx);
    let ctx_stat = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("nexbox-startup-stats".into())
        .spawn(move || {
            nexbox_lib::utils::sys_info::check_and_send_statistics(&ctx_stat);
        });
    nexbox_lib::overlay_panel::start_hardware_poller(ctx.clone());
    nexbox_lib::hardware_report::start_recording();

    macro_rules! spawn_init {
        ($name:ident, $expr:expr) => {{
            let fut = $expr;
            nexbox_lib::host::async_rt::spawn(async move {
                let _ = fut.await;
            });
        }};
    }
    // 非关键初始化任务错峰：避免启动瞬间十几个异步任务（注册表/进程扫描/子进程调用）同时抢占 CPU。
    macro_rules! spawn_init_later {
        ($delay_ms:expr, $expr:expr) => {{
            let fut = $expr;
            let delay_ms: u64 = $delay_ms;
            nexbox_lib::host::async_rt::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                let _ = fut.await;
            });
        }};
    }
    spawn_init_later!(700, nexbox_lib::optimization::init_ace_auto_detect(ctx.clone()));
    spawn_init_later!(900, nexbox_lib::anticheat::init(ctx.clone()));
    {
        let ctx_rules = ctx.clone();
        nexbox_lib::host::async_rt::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            nexbox_lib::cpu_scheduler::apply_all_saved_rules(&ctx_rules).await;
        });
    }
    spawn_init!(game_filter, nexbox_lib::game_filter::init(ctx.clone()));
    spawn_init_later!(500, nexbox_lib::optimization::init_game_start_clean(ctx.clone()));
    spawn_init_later!(400, nexbox_lib::optimization::init_memory_clean_config(ctx.clone()));
    spawn_init!(win_key, nexbox_lib::game_win_key::init(ctx.clone()));
    spawn_init!(proc_opt, nexbox_lib::game_process_optimize::init(ctx.clone()));
    spawn_init!(game_mode, nexbox_lib::game_mode::init(ctx.clone()));

    // 开机自启对账：旧 Run 键迁移为计划任务（onlogon /rl highest），清理重复 Run 键与启动快捷方式；保留正式计划任务。
    nexbox_lib::auto_start::cleanup_legacy_auto_start();
    nexbox_lib::df_stats::restore_cookies_from_disk();
    nexbox_lib::main_window::load_memory_saving_mode(&ctx);

    // Desktop lyrics position clamp + startup settings.
    nexbox_lib::overlay_panel::try_load_persisted_settings(&ctx);

    // Global hotkeys (Native Win32 RegisterHotKey dispatcher via host::native_hotkey).
    init_hotkeys_from_store(&ctx);

    nexbox_lib::external_player::start(ctx.clone());
    nexbox_lib::smtc::start(ctx.clone());
    nexbox_lib::music_player::init(ctx.clone());
    nexbox_lib::media_keys::start(ctx.clone());

    // Desktop lyrics window auto-create if enabled in settings.json.
    let lyrics_enabled = crate::api::read_setting::<bool>("desktop-lyrics-enabled")
        .or_else(|| crate::api::read_setting::<bool>("desktop_lyrics_enabled"))
        .unwrap_or(false);
    if lyrics_enabled {
        let ctx_dl = ctx.clone();
        nexbox_lib::host::async_rt::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            while !crate::shell::splash::is_splash_hidden() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if let Some(w) = ctx_dl.ensure_webview_window("desktop-lyrics") {
                let _ = w.show();
                let _ = w.unminimize();
                nexbox_lib::emit_window_visibility(&ctx_dl, "desktop-lyrics", true);
            }
        });
    }

    // 性能快照（进程采样 + ETW 网络计数）只在硬件页/性能页/进程页需要时才启动，
    // 不在启动时无条件拉起（`hardware/mod.rs`、`perf.rs`、`processes.rs` 已按需懒启动）。

    // 启动瞬态分配（WMI/JSON/字体表解析/初始布局）释放后，空闲堆页默认留在 SegmentHeap 提交段里。
    // 在纯后台线程延迟 ~10s 做一次 `HeapOptimizeResources` 回收提交页：不占 UI 线程、不唤醒 UI、不触发重绘。
    #[cfg(windows)]
    let _ = std::thread::Builder::new()
        .name("nexbox-startup-heap-opt".into())
        .spawn(|| {
            std::thread::sleep(Duration::from_secs(10));
            optimize_windows_heaps_bg();
        });

    // Retry SMTC & media-key HWND binding once main window live handle is registered.
    {
        let ctx_smtc = ctx.clone();
        nexbox_lib::host::async_rt::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            nexbox_lib::smtc::rebind_after_main_window_recreate(ctx_smtc.clone());
            nexbox_lib::media_keys::rebind_main_subclass_if_enabled(&ctx_smtc);
        });
    }

    // Startup crosshair preload & auto-enable (`app-startup-context.tsx` loadCrosshairSettings).
    {
        let ctx_ch = ctx.clone();
        nexbox_lib::host::async_rt::spawn(async move {
            let Ok(store) = ctx_ch.store("settings.json") else { return; };
            let saved_opt = store.get("crosshair-settings");
            let auto_apply = store.get("nexbox_auto_crosshair").and_then(|v| v.as_bool()).unwrap_or(false);
            drop(store);
            if let Some(mut saved) = saved_opt {
                if !saved.is_object() { return; }
                if let Some(obj) = saved.as_object_mut() {
                    obj.insert("enabled".to_string(), serde_json::Value::Bool(false));
                }
                let _ = nexbox_lib::cmd_bridge::invoke(
                    &ctx_ch, None, "update_crosshair_settings", serde_json::json!({ "settings": saved }),
                ).await;
                if auto_apply {
                    let _ = nexbox_lib::cmd_bridge::invoke(&ctx_ch, None, "toggle_crosshair", serde_json::json!({})).await;
                }
            }
        });
    }

    // Startup overlay settings sync & auto-enable (`app-startup-context.tsx` loadOverlaySettings).
    {
        let ctx_ov = ctx.clone();
        nexbox_lib::host::async_rt::spawn(async move {
            let Ok(store) = ctx_ov.store("settings.json") else { return; };
            let saved_opt = store.get("overlay-settings");
            let auto_overlay = store.get("nexbox_auto_overlay").and_then(|v| v.as_bool()).unwrap_or(false);
            drop(store);
            let Some(saved) = saved_opt else { return; };
            if !saved.is_object() { return; }
            let mut merged = serde_json::to_value(nexbox_lib::overlay_panel::OverlaySettings::default()).unwrap_or_else(|_| serde_json::json!({}));
            if let (Some(base), Some(obj)) = (merged.as_object_mut(), saved.as_object()) {
                for (k, v) in obj {
                    base.insert(k.clone(), v.clone());
                }
            }
            let _ = nexbox_lib::cmd_bridge::invoke(
                &ctx_ov, None, "update_overlay_settings", serde_json::json!({ "settings": merged }),
            ).await;
            if auto_overlay {
                let _ = nexbox_lib::cmd_bridge::invoke(
                    &ctx_ov, None, "start_overlay_panel", serde_json::json!({ "settings": merged }),
                ).await;
            }
        });
    }

    // Dynamic island restore is handled as a tracked startup preload task in `shell::splash`
    // (using the authoritative `nexbox_island_external_window` setting and reconciling both true and false).

    // Main position / memory-saving restore.
    nexbox_lib::main_window::restore_position(&ctx);
}

fn init_hotkeys_from_store(ctx: &AppContext) {
    use nexbox_lib::hotkey;
    let overlay_hk = hotkey::load_saved_hotkey(ctx, "overlay-hotkey", "Shift+F10");
    let crosshair_hk = hotkey::load_saved_hotkey(ctx, "crosshair-hotkey", "Shift+F9");
    let filter_hk = hotkey::load_saved_hotkey(ctx, "filter-hotkey", "Shift+F8");
    let autoclicker_hk = hotkey::load_saved_hotkey(ctx, "autoclicker-hotkey", "F8");
    let music_prev_hk = hotkey::load_saved_hotkey(ctx, "music-prev-hotkey", "Alt+[");
    let music_next_hk = hotkey::load_saved_hotkey(ctx, "music-next-hotkey", "Alt+]");
    let music_pp_hk = hotkey::load_saved_hotkey(ctx, "music-playpause-hotkey", "Alt+Space");
    let lyrics_btn_hk = hotkey::load_saved_hotkey(ctx, "lyrics-btn-hotkey", "");
    hotkey::set_hotkeys_enabled(hotkey::load_saved_hotkeys_enabled(ctx));

    hotkey::set_overlay_enabled(hotkey::load_saved_hotkey_enabled(ctx, "overlay-hotkey-enabled", true));
    hotkey::set_crosshair_enabled(hotkey::load_saved_hotkey_enabled(ctx, "crosshair-hotkey-enabled", true));
    hotkey::set_filter_enabled(hotkey::load_saved_hotkey_enabled(ctx, "filter-hotkey-enabled", true));
    hotkey::set_autoclicker_enabled(hotkey::load_saved_hotkey_enabled(ctx, "autoclicker-hotkey-enabled", false));
    hotkey::set_music_prev_enabled(hotkey::load_saved_hotkey_enabled(ctx, "music-prev-hotkey-enabled", true));
    hotkey::set_music_next_enabled(hotkey::load_saved_hotkey_enabled(ctx, "music-next-hotkey-enabled", true));
    hotkey::set_music_playpause_enabled(hotkey::load_saved_hotkey_enabled(ctx, "music-playpause-hotkey-enabled", true));
    hotkey::set_lyric_btn_enabled(hotkey::load_saved_hotkey_enabled(ctx, "lyrics-btn-hotkey-enabled", true));

    let hold_enabled = hotkey::read_settings_value(ctx, "crosshair-hold-enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let hold_key = hotkey::read_settings_value(ctx, "crosshair-hold-key")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "MouseRight".to_string());
    let hold_delay = hotkey::read_settings_value(ctx, "crosshair-hold-delay")
        .and_then(|v| v.as_u64())
        .map(|v| v.min(10_000) as u32)
        .unwrap_or(0);
    nexbox_lib::crosshair_hold::init(ctx, hold_enabled, &hold_key, hold_delay);

    let _ = hotkey::init_overlay(ctx, &overlay_hk);
    let _ = hotkey::init_crosshair(ctx, &crosshair_hk);
    let _ = hotkey::init_filter(ctx, &filter_hk);
    let _ = hotkey::init_autoclicker(ctx, &autoclicker_hk);
    let _ = hotkey::init_music_prev(ctx, &music_prev_hk);
    let _ = hotkey::init_music_next(ctx, &music_next_hk);
    let _ = hotkey::init_music_playpause(ctx, &music_pp_hk);
    let _ = hotkey::init_lyrics_btn_toggle(ctx, &lyrics_btn_hk);
    if !hotkey::is_hotkeys_enabled() {
        hotkey::apply_hotkeys_enabled(ctx, false);
    }
}

pub fn cleanup_backend_once(ctx: &AppContext) {
    let ctx = ctx.clone();
    CLEANUP_ONCE.call_once(move || {
        log::info!("[nexbox-rune] running exit cleanup");
        // 先同步结束所有会占用系统网络状态的模块（游戏联机 / MC 联机共用的 EasyTier 会话与广播、
        // 网卡聚合的 TUN / 代理 / 系统代理接管），避免后续清理阻塞时它们还在系统里残留。
        nexbox_lib::game_tunnel::session::cleanup();
        nexbox_lib::nic_aggregation::shutdown();
        nexbox_lib::utils::lyrics_btn::cleanup();
        nexbox_lib::main_window::save_current_position(&ctx);
        nexbox_lib::sensor::stop_sensor_process(&ctx);
        nexbox_lib::hardware::cleanup_hardware_cache();
        nexbox_lib::overlay_panel::cleanup();
        nexbox_lib::game_win_key::cleanup();
        nexbox_lib::speedtest::cleanup();
        nexbox_lib::game_filter::shutdown();
        nexbox_lib::display_filter::cleanup();
        nexbox_lib::game_mode::shutdown();
        nexbox_lib::vertical_overlay::cleanup(&ctx);
        if let Some(w) = ctx.get_webview_window("overlay-native") {
            let _ = w.destroy();
        }
        nexbox_lib::crosshair::cleanup();
        nexbox_lib::crosshair_hold::cleanup();
        nexbox_lib::mouse_poll::cleanup();
        nexbox_lib::disk_speed_test::cleanup();
        nexbox_lib::autoclicker::cleanup();
        nexbox_lib::audio_eq::cleanup();
        nexbox_lib::tray::cleanup();
        nexbox_lib::hotkey::cleanup(&ctx);
        nexbox_lib::nvapi::cleanup();
        nexbox_lib::hardware_report::stop_recording();
        nexbox_lib::remote_access::shutdown();
        nexbox_lib::mcp_server::shutdown();
        nexbox_lib::website_acceleration::shutdown();
    });
}
