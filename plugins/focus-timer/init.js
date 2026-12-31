// NexBox Lane A 示例插件：带后台异步定时任务的专注番茄钟
// 演示重点：
// 1. task.spawn + await task.wait 在 JS VM 里跑后台协程，宿主 Rust 侧只需每帧调用 script.poll(now, tx)；
// 2. 热重载时旧 VM 的协程句柄会随旧 VM 废弃，因此在 loadHotState() 中根据 saved.running 自动重启协程，
//    倒计时完全不被热重载打断——边倒计时边改界面样式，时间照走！

const ui = require("@rune/ui");

const MODES = {
  focus: { label: "专注 25 分钟", seconds: 25 * 60, accent: "#0EA5E9" },
  short: { label: "短休息 5 分钟", seconds: 5 * 60, accent: "#10B981" },
  long: { label: "长休息 15 分钟", seconds: 15 * 60, accent: "#A78BFA" },
};

const state = {
  mode: "focus",
  remaining: MODES.focus.seconds,
  running: false,
  completed: 0,
};

let timerHandle = null;

function fmtTime(sec) {
  const s = Math.max(0, Math.floor(sec));
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

function stopLoop() {
  if (timerHandle) {
    try { task.cancel(timerHandle); } catch (_) {}
    timerHandle = null;
  }
}

function startLoop() {
  stopLoop();
  timerHandle = task.spawn(async () => {
    while (state.running && state.remaining > 0) {
      await task.wait(1.0);
      if (!state.running) break;
      state.remaining = Math.max(0, state.remaining - 1);
      if (state.remaining === 0) {
        state.running = false;
        state.completed += 1;
      }
    }
    timerHandle = null;
  });
}

function setMode(m) {
  state.mode = m;
  state.running = false;
  stopLoop();
  state.remaining = MODES[m].seconds;
}

function btn(key, label, onPress, accent) {
  return ui.row(
    {
      key,
      px: 16,
      py: 8,
      radius: 8,
      fill: accent || "control-off",
      hover: "hover",
      pressScale: 0.97,
      onPress,
    },
    [
      ui.text(label, {
        size: 13,
        weight: "medium",
        color: accent ? ui.hex("#FFFFFF") : "text",
      }),
    ],
  );
}

function render() {
  const cfg = MODES[state.mode];
  const total = cfg.seconds;
  const doneRatio = Math.min(1, Math.max(0, (total - state.remaining) / total));

  return ui.col({ key: "timer-root", w: "full", h: "full", pad: 24, gap: 18, fill: "bg" }, [
    ui.text("专注番茄钟", { size: 20, weight: "semibold" }),

    ui.row({ w: "full", gap: 8 }, Object.keys(MODES).map((k) =>
      ui.row(
        {
          key: "mode-" + k,
          px: 12,
          py: 6,
          radius: 8,
          fill: state.mode === k ? ui.hex(MODES[k].accent) : "control-off",
          onPress() { setMode(k); },
        },
        [
          ui.text(MODES[k].label, {
            size: 12,
            color: state.mode === k ? ui.hex("#FFFFFF") : "text",
          }),
        ],
      )
    )),

    ui.col(
      {
        w: "full",
        pad: 28,
        gap: 16,
        radius: 16,
        fill: "card",
        border: "card-border",
        borderWidth: 1,
        align: "center",
        center: true,
      },
      [
        ui.text(state.running ? "进行中" : (state.remaining === 0 ? "已完成" : "已暂停"),
          { size: 13, color: "text-secondary" }),
        ui.text(fmtTime(state.remaining), { size: 64, weight: "semibold", color: ui.hex(cfg.accent), mono: true }),
        ui.box({ w: "100%", h: 8, radius: 4, fill: "separator" }, [
          ui.box({ w: `${Math.round(doneRatio * 100)}%`, h: "100%", radius: 4, fill: ui.hex(cfg.accent) }),
        ]),
        ui.row({ w: "full", gap: 10, align: "center" }, [
          ui.spacer(),
          btn("toggle", state.running ? "暂停" : "开始", () => {
            state.running = !state.running;
            if (state.running) {
              if (state.remaining <= 0) state.remaining = cfg.seconds;
              startLoop();
            } else {
              stopLoop();
            }
          }, ui.hex(cfg.accent)),
          btn("reset", "重置", () => {
            state.running = false;
            stopLoop();
            state.remaining = cfg.seconds;
          }),
          ui.spacer(),
        ]),
      ],
    ),

    ui.text(`已完成轮次: ${state.completed} · 试着在计时中修改本文件保存，计时不会中断`, {
      size: 12,
      color: "text-secondary",
    }),
  ]);
}

module.exports = {
  render,
  saveHotState() {
    stopLoop();
    return {
      mode: state.mode,
      remaining: state.remaining,
      running: state.running,
      completed: state.completed,
    };
  },
  loadHotState(saved) {
    if (saved && typeof saved === "object") {
      if (saved.mode && MODES[saved.mode]) state.mode = saved.mode;
      if (typeof saved.remaining === "number") state.remaining = saved.remaining;
      if (typeof saved.running === "boolean") state.running = saved.running;
      if (typeof saved.completed === "number") state.completed = saved.completed;
    }
    if (state.running) {
      startLoop();
    }
  },
};
