// NexBox Lane A 示例插件：热重载状态保留测试台
// ============================================================================
// 怎么玩：
//   1. 先点击几次 “+1 计数”，切换一下颜色标签，观察状态变化；
//   2. 保持工作台窗口开着，直接修改下面的 CODE_TAG（例如改成 "v1.0.1-已热更新"）
//      或者修改任意按钮文案，然后 Ctrl+S 保存本文件；
//   3. 界面会在毫秒级变成新文字，而你的计数器数字、选中的标签完全保留！
//   —— 这就是 opencode Lane A 的核心体验：改 UI 不再重编 Rust、不重链 exe、不重启进程。
// ============================================================================

const ui = require("@rune/ui");

// >>> 试试改这一行文字然后保存！
const CODE_TAG = "v1.0.0 初始版本（改我试试）";

const PALETTES = [
  { name: "天蓝", color: "#0EA5E9" },
  { name: "翠绿", color: "#10B981" },
  { name: "琥珀", color: "#F59E0B" },
  { name: "品红", color: "#EC4899" },
];

const state = {
  count: 0,
  paletteIdx: 0,
  clicksThisSession: 0,
  note: "这段文字由 JS 状态驱动",
};

// 热重载版本计数（存在模块作用域外的闭包不会跨 VM 保留，因此用 state 字段持久保存）
state.hotReloads = state.hotReloads || 0;

function card(props, children) {
  return ui.col(
    {
      pad: 16,
      gap: 10,
      radius: 12,
      fill: "card",
      border: "card-border",
      borderWidth: 1,
      w: "full",
      ...props,
    },
    children,
  );
}

function btn(key, label, onPress, primary) {
  return ui.row(
    {
      key,
      px: 14,
      py: 8,
      radius: 8,
      fill: primary ? ui.hex("#0EA5E9") : "control-off",
      hover: primary ? ui.hex("#0284C7") : "hover",
      pressScale: 0.96,
      onPress,
    },
    [
      ui.text(label, {
        size: 13,
        weight: "medium",
        color: primary ? ui.hex("#FFFFFF") : "text",
      }),
    ],
  );
}

function render(view) {
  const pal = PALETTES[state.paletteIdx % PALETTES.length];

  return ui.col({ key: "root", w: "full", h: "full", pad: 20, gap: 14, fill: "bg", scrollY: true }, [
    ui.row({ w: "full", gap: 10, align: "center" }, [
      ui.text("热重载状态测试台", { size: 20, weight: "semibold" }),
      ui.spacer(),
      ui.text(CODE_TAG, { size: 12, mono: true, color: ui.hex("#0EA5E9") }),
    ]),

    card({}, [
      ui.text("当前计数（热重载后保持不变）", { size: 12, color: "text-secondary" }),
      ui.text(String(state.count), { size: 48, weight: "semibold", color: ui.hex(pal.color) }),
      ui.row({ w: "full", gap: 8, align: "center" }, [
        btn("minus", "-10", () => { state.count -= 10; }),
        btn("dec", "-1", () => { state.count -= 1; }),
        btn("inc", "+1", () => { state.count += 1; }, true),
        btn("plus10", "+10", () => { state.count += 10; }),
        ui.spacer(),
        btn("reset-count", "重置计数", () => { state.count = 0; }),
      ]),
    ]),

    card({}, [
      ui.text("主题色标签（同样跨热重载保留）", { size: 13, weight: "medium" }),
      ui.row({ w: "full", gap: 8 }, PALETTES.map((p, i) =>
        ui.row(
          {
            key: "pal-" + i,
            px: 12,
            py: 6,
            radius: 16,
            fill: i === state.paletteIdx ? ui.hex(p.color) : "control-off",
            onPress() { state.paletteIdx = i; },
          },
          [
            ui.text(p.name, {
              size: 12,
              color: i === state.paletteIdx ? ui.hex("#FFFFFF") : "text",
            }),
          ],
        )
      )),
    ]),

    card({}, [
      ui.text("热重载工作原理", { size: 13, weight: "semibold" }),
      ui.text(
        "本插件运行在 Rune 原生沙箱 VM（Psychoscript）中，渲染出来的是原生 Rune 组件而不是网页。" +
        "保存 JS 文件时，宿主直接把磁盘上的新代码编译进新 VM，调用旧 VM 的 saveHotState() 并把结果传给新 VM 的 loadHotState(saved)，" +
        "整个 Rust 进程完全不用重新编译、不重新链接、不重启窗口。",
        { size: 12, color: "text-secondary", maxLines: 0 },
      ),
    ]),
  ]);
}

module.exports = {
  render,
  saveHotState() {
    // 每次热重载触发一次计数，方便肉眼确认 loadHotState 被调用过
    state.hotReloads += 1;
    return {
      count: state.count,
      paletteIdx: state.paletteIdx,
      note: state.note,
      hotReloads: state.hotReloads,
    };
  },
  loadHotState(saved) {
    if (saved && typeof saved === "object") {
      if (typeof saved.count === "number") state.count = saved.count;
      if (typeof saved.paletteIdx === "number") state.paletteIdx = saved.paletteIdx;
      if (typeof saved.note === "string") state.note = saved.note;
      if (typeof saved.hotReloads === "number") state.hotReloads = saved.hotReloads;
    }
  },
};
