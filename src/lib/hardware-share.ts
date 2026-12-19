import type { SpecItem } from "@/components/HardwareDetailModal";

export type HardwareShareIcon =
  | "cpu"
  | "gpu"
  | "ram"
  | "motherboard"
  | "storage"
  | "sound"
  | "network"
  | "monitor";

export interface HardwareShareSection {
  title: string;
  icon?: HardwareShareIcon;
  specs: SpecItem[];
}

const ICON_PATHS: Record<HardwareShareIcon, string[]> = {
  cpu: [
    "M9 2v2",
    "M15 2v2",
    "M9 20v2",
    "M15 20v2",
    "M2 9h2",
    "M2 15h2",
    "M20 9h2",
    "M20 15h2",
    "M5 5h14v14H5z",
    "M9 9h6v6H9z",
  ],
  gpu: [
    "M3 5h18v11H3z",
    "M6 19v2",
    "M18 19v2",
    "M7 9h10v4H7z",
    "M10 11h4",
  ],
  ram: [
    "M3 7h18v9H3z",
    "M7 16v3",
    "M11 16v3",
    "M15 16v3",
    "M19 16v3",
    "M7 10h10v3H7z",
  ],
  motherboard: [
    "M4 4h16v16H4z",
    "M8 8h4v4H8z",
    "M16 8h.01",
    "M8 16h.01",
    "M16 16h4",
    "M12 8V4",
    "M8 12H4",
  ],
  storage: [
    "M3 6h18v12H3z",
    "M7 15h.01",
    "M11 15h7",
    "M7 10h10",
  ],
  sound: [
    "M4 9h4l5-4v14l-5-4H4z",
    "M16 9a4 4 0 0 1 0 6",
    "M19 6a8 8 0 0 1 0 12",
  ],
  network: [
    "M5 12a10 10 0 0 1 14 0",
    "M2 8a15 15 0 0 1 20 0",
    "M8.5 16a5 5 0 0 1 7 0",
    "M12 20h.01",
  ],
  monitor: [
    "M3 4h18v12H3z",
    "M8 20h8",
    "M12 16v4",
  ],
};

export function formatHardwarePlainText(sections: HardwareShareSection[]): string {
  return sections
    .filter((section) => section.specs.length > 0)
    .map((section) => {
      const header = `========== ${section.title} ==========`;
      const maxLabelLen = Math.max(...section.specs.map((spec) => spec.label.length));
      const body = section.specs
        .map((spec) => `  ${spec.label.padEnd(maxLabelLen)} : ${spec.value}`)
        .join("\n");
      return `${header}\n${body}`;
    })
    .join("\n\n");
}

function escapeMarkdown(value: string): string {
  return value.replace(/\r?\n/g, " ").replace(/([\\`*_[\]{}|])/g, "\\$1");
}

export function formatHardwareMarkdown(
  title: string,
  sections: HardwareShareSection[],
  timestamp: string,
): string {
  const blocks = [`# ${title}`, `> ${timestamp}`];
  for (const section of sections) {
    if (section.specs.length === 0) continue;
    blocks.push(`## ${section.title}`);
    blocks.push(
      section.specs
        .map((spec) => `- **${spec.label}**: ${escapeMarkdown(spec.value)}`)
        .join("\n"),
    );
  }
  return blocks.join("\n\n");
}

function wrapCanvasText(
  ctx: CanvasRenderingContext2D,
  text: string,
  maxWidth: number,
): string[] {
  const lines: string[] = [];
  for (const paragraph of String(text).split(/\r?\n/)) {
    if (!paragraph) {
      lines.push("");
      continue;
    }
    let line = "";
    for (const char of paragraph) {
      const candidate = line + char;
      if (line && ctx.measureText(candidate).width > maxWidth) {
        lines.push(line);
        line = char;
      } else {
        line = candidate;
      }
    }
    lines.push(line || " ");
  }
  return lines.length > 0 ? lines : [" "];
}

async function loadShareLogo(dark: boolean): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => resolve(null);
    image.src = dark ? "/logo/NBW.webp" : "/logo/NBB.webp";
  });
}

function roundRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  width: number,
  height: number,
  radius: number,
) {
  const r = Math.min(radius, width / 2, height / 2);
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + width, y, x + width, y + height, r);
  ctx.arcTo(x + width, y + height, x, y + height, r);
  ctx.arcTo(x, y + height, x, y, r);
  ctx.arcTo(x, y, x + width, y, r);
  ctx.closePath();
}

function drawSectionIcon(
  ctx: CanvasRenderingContext2D,
  icon: HardwareShareIcon,
  x: number,
  y: number,
  size: number,
  palette: { iconBg: string; iconBorder: string; iconColor: string },
) {
  roundRectPath(ctx, x, y, size, size, 11);
  ctx.fillStyle = palette.iconBg;
  ctx.fill();
  ctx.strokeStyle = palette.iconBorder;
  ctx.lineWidth = 1;
  ctx.stroke();

  const inner = 22;
  const scale = inner / 24;
  ctx.save();
  ctx.translate(x + (size - inner) / 2, y + (size - inner) / 2);
  ctx.scale(scale, scale);
  ctx.strokeStyle = palette.iconColor;
  ctx.fillStyle = palette.iconColor;
  ctx.lineWidth = 2;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  for (const pathData of ICON_PATHS[icon] ?? ICON_PATHS.cpu) {
    ctx.stroke(new Path2D(pathData));
  }
  ctx.restore();
}

export async function renderHardwareShareImage(options: {
  title: string;
  subtitle: string;
  footer: string;
  sections: HardwareShareSection[];
  dark: boolean;
}): Promise<string> {
  const { title, subtitle, footer, sections, dark } = options;
  const logo = await loadShareLogo(dark);
  const palette = dark
    ? {
        background: "#000000",
        accent: "#ffffff",
        title: "#ffffff",
        subtitle: "#a3a3a3",
        panel: "#0d0d0d",
        panelBorder: "#262626",
        sectionTitle: "#ffffff",
        label: "#a3a3a3",
        value: "#f5f5f5",
        footer: "#737373",
        iconBg: "#1a1a1a",
        iconBorder: "#333333",
        iconColor: "#ffffff",
      }
    : {
        background: "#ffffff",
        accent: "#000000",
        title: "#000000",
        subtitle: "#666666",
        panel: "#fafafa",
        panelBorder: "#e5e5e5",
        sectionTitle: "#000000",
        label: "#737373",
        value: "#171717",
        footer: "#8a8a8a",
        iconBg: "#f0f0f0",
        iconBorder: "#dcdcdc",
        iconColor: "#111111",
      };

  const width = 1560;
  const padding = 52;
  const columnGap = 24;
  const innerWidth = width - padding * 2;
  const columnWidth = (innerWidth - columnGap) / 2;
  const sectionPadding = 24;
  const sectionHeaderHeight = 52;
  const labelWidth = 192;
  const valueGap = 18;
  const contentWidth = columnWidth - sectionPadding * 2;
  const valueWidth = contentWidth - labelWidth - valueGap;
  const rowGap = 10;
  const lineHeight = 27;
  const headerHeight = 148;
  const sectionGap = 20;
  const footerHeight = 44;
  const fontFamily =
    getComputedStyle(document.body).fontFamily || "system-ui, sans-serif";
  const labelFont = `500 18px ${fontFamily}`;
  const valueFont = `500 18px ${fontFamily}`;

  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建图片画布");

  const prepared = sections
    .filter((section) => section.specs.length > 0)
    .map((section) => {
      const rows = section.specs.map((spec) => {
        ctx.font = labelFont;
        const labelLines = wrapCanvasText(ctx, spec.label, labelWidth);
        ctx.font = valueFont;
        const valueLines = wrapCanvasText(ctx, spec.value, valueWidth);
        const lineCount = Math.max(labelLines.length, valueLines.length);
        return { spec, labelLines, valueLines, height: lineCount * lineHeight };
      });
      const rowsHeight =
        rows.reduce((total, row) => total + row.height, 0) +
        Math.max(0, rows.length - 1) * rowGap;
      const panelHeight =
        sectionPadding * 2 + sectionHeaderHeight + rowsHeight;
      return { ...section, rows, panelHeight };
    });

  const columns: Array<{ sections: typeof prepared; height: number }> = [
    { sections: [], height: 0 },
    { sections: [], height: 0 },
  ];
  for (const section of prepared) {
    const column = columns[0].height <= columns[1].height ? columns[0] : columns[1];
    if (column.sections.length > 0) column.height += sectionGap;
    column.sections.push(section);
    column.height += section.panelHeight;
  }

  const totalHeight =
    padding +
    headerHeight +
    Math.max(columns[0].height, columns[1].height) +
    footerHeight +
    padding;

  canvas.width = width;
  canvas.height = Math.ceil(totalHeight);

  ctx.fillStyle = palette.background;
  ctx.fillRect(0, 0, width, canvas.height);

  ctx.textBaseline = "top";
  ctx.fillStyle = palette.accent;
  roundRectPath(ctx, padding, padding + 4, 6, 36, 3);
  ctx.fill();

  ctx.fillStyle = palette.title;
  ctx.font = `700 34px ${fontFamily}`;
  ctx.fillText(title, padding + 20, padding);
  ctx.fillStyle = palette.subtitle;
  ctx.font = `400 16px ${fontFamily}`;
  ctx.fillText(subtitle, padding + 20, padding + 48);

  if (logo) {
    const logoSize = 52;
    ctx.drawImage(logo, width - padding - logoSize, padding - 4, logoSize, logoSize);
  } else {
    ctx.textAlign = "right";
    ctx.fillStyle = palette.title;
    ctx.font = `700 26px ${fontFamily}`;
    ctx.fillText("NexBox", width - padding, padding + 2);
    ctx.textAlign = "left";
  }

  columns.forEach((column, columnIndex) => {
    const x = padding + columnIndex * (columnWidth + columnGap);
    let y = padding + headerHeight;
    for (const section of column.sections) {
      roundRectPath(ctx, x, y, columnWidth, section.panelHeight, 20);
      ctx.fillStyle = palette.panel;
      ctx.fill();
      ctx.strokeStyle = palette.panelBorder;
      ctx.lineWidth = 1;
      ctx.stroke();

      const contentX = x + sectionPadding;
      drawSectionIcon(
        ctx,
        section.icon ?? "cpu",
        contentX,
        y + sectionPadding,
        38,
        palette,
      );
      ctx.fillStyle = palette.sectionTitle;
      ctx.font = `700 22px ${fontFamily}`;
      ctx.fillText(section.title, contentX + 50, y + sectionPadding + 6);

      let rowY = y + sectionPadding + sectionHeaderHeight;
      for (const row of section.rows) {
        ctx.font = labelFont;
        ctx.fillStyle = palette.label;
        row.labelLines.forEach((line, index) => {
          ctx.fillText(line, contentX, rowY + index * lineHeight);
        });
        ctx.font = valueFont;
        ctx.fillStyle = palette.value;
        row.valueLines.forEach((line, index) => {
          ctx.fillText(
            line,
            contentX + labelWidth + valueGap,
            rowY + index * lineHeight,
          );
        });
        rowY += row.height + rowGap;
      }
      y += section.panelHeight + sectionGap;
    }
  });

  ctx.fillStyle = palette.footer;
  ctx.font = `400 14px ${fontFamily}`;
  ctx.fillText(footer, padding, canvas.height - padding - 18);

  return canvas.toDataURL("image/png");
}
