// 子模块：数据与卡片渲染函数。热重载时 `require("@self/cards")` 也会使用最新保存的内容。
const ui = require("@rune/ui");

const TITLES = [
  "关闭 Windows 游戏 DVR 后台录制",
  "开启硬件加速 GPU 调度 (HAGS)",
  "设置电源计划为高性能 / 卓越性能",
  "禁用全屏优化的兼容性取舍",
  "NVIDIA 低延迟模式设为超高",
  "AMD Anti-Lag 配置建议",
  "关闭非必要 Sysmain 预读取",
  "内存完整性（VBS/HVCI）性能影响",
  "游戏模式与窗口化优化开关",
  "禁用 USB 选择性暂停防止外设掉帧",
];

function all() {
  const out = [];
  for (let i = 0; i < 200; i += 1) {
    out.push({
      id: i + 1,
      title: `${TITLES[i % TITLES.length]} #${i + 1}`,
      score: (i * 37) % 100,
      tag: i % 3 === 0 ? "系统" : (i % 3 === 1 ? "显卡" : "外设"),
    });
  }
  return out;
}

function cardRow(item, expanded, onPress) {
  const bars = ui.box({ w: 120, h: 5, radius: 3, fill: "separator" }, [
    ui.box({ w: item.score, h: 5, radius: 3, fill: ui.hex("#0EA5E9") }),
  ]);

  return ui.col(
    {
      key: `card-${item.id}`,
      w: "full",
      px: 14,
      py: 8,
      gap: 4,
      onPress,
      fill: expanded ? "control-off" : null,
      hover: "hover",
    },
    [
      ui.row({ w: "full", gap: 10, align: "center" }, [
        ui.text(item.tag, { size: 11, color: ui.hex("#0EA5E9"), w: 36 }),
        ui.text(item.title, { size: 13, grow: 1, truncate: true }),
        bars,
        ui.text(`${item.score}%`, { size: 11, mono: true, w: 40, color: "text-secondary" }),
      ]),
      expanded
        ? ui.text(
            "这里是展开详情：在 cards.js 里直接修改这段文案并保存，外层卡片列表无需改动也会通过 version 信号局部刷新。",
            { size: 12, color: "text-secondary", maxLines: 0 },
          )
        : null,
    ],
  );
}

module.exports = { all, cardRow };
