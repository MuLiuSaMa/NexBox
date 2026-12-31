// NexBox Lane A 示例插件：多文件模块化 + ui.virtualList 虚拟列表 + view.Memo 局部缓存
const ui = require("@rune/ui");
const cards = require("@self/cards");

const data = cards.all();
let version = 0;
let headerVersion = 0;

const state = {
  selected: 0,
  expandedId: -1,
};

function render(view) {
  const selectedItem = data[state.selected] || data[0];

  return ui.col({ key: "perf-root", w: "full", h: "full", fill: "bg" }, [
    // 静态说明头部用 Memo 缓存：列表滚动/选中变化时不会重复构建这块节点树
    view.Memo("perf-header", 1, () =>
      ui.col({ w: "full", px: 16, pt: 14, pb: 10, gap: 6 }, [
        ui.text("优化速查卡 · 虚拟列表（200 项）", { size: 17, weight: "semibold" }),
        ui.text("点击任意行展开/收起；修改 cards.js 里的文字保存即可热更新", {
          size: 12,
          color: "text-secondary",
        }),
      ])
    ),

    ui.box({ w: "full", h: 1, fill: "separator" }),

    ui.row({ w: "full", h: 34, px: 16, gap: 10, align: "center" }, [
      ui.text(`当前选中 #${selectedItem.id} · ${selectedItem.tag}`, { size: 12, color: ui.hex("#0EA5E9") }),
      ui.spacer(),
      ui.row(
        {
          key: "prev-btn",
          px: 10,
          py: 4,
          radius: 6,
          fill: "control-off",
          onPress() {
            state.selected = (state.selected + data.length - 1) % data.length;
            version += 1;
          },
        },
        [ui.text("上一项", { size: 11 })]
      ),
      ui.row(
        {
          key: "next-btn",
          px: 10,
          py: 4,
          radius: 6,
          fill: "control-off",
          onPress() {
            state.selected = (state.selected + 1) % data.length;
            version += 1;
          },
        },
        [ui.text("下一项", { size: 11 })]
      ),
    ]),

    ui.virtualList({
      key: "perf-list",
      w: "full",
      grow: 1,
      count: data.length,
      estimatedRowHeight: 38,
      version,
      renderRow(i) {
        const item = data[i];
        return cards.cardRow(item, state.expandedId === item.id, () => {
          state.selected = i;
          state.expandedId = state.expandedId === item.id ? -1 : item.id;
          version += 1;
          headerVersion += 1;
        });
      },
    }),
  ]);
}

module.exports = {
  render,
  saveHotState() {
    return { selected: state.selected, expandedId: state.expandedId };
  },
  loadHotState(saved) {
    if (saved && typeof saved === "object") {
      if (typeof saved.selected === "number") state.selected = saved.selected;
      if (typeof saved.expandedId === "number") state.expandedId = saved.expandedId;
    }
    version += 1;
  },
};
