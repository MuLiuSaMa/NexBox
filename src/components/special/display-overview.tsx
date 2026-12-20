import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Box,
  Button,
  Grid,
  HStack,
  Popover,
  PopoverArrow,
  PopoverBody,
  PopoverContent,
  PopoverTrigger,
  Text,
  VStack,
  useColorModeValue,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { ChevronDown, CircleQuestionMark, Monitor, RefreshCw, Sparkles, Sun } from "lucide-react";
import { CustomSelect } from "@/components/special/custom-select";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { useThemeColor } from "@/contexts/theme-color-context";

/** 对应 Rust `display_overview.rs` 的 serde camelCase 结构 */

type Chromaticity = [number, number];

interface EdidInfo {
  valid: boolean;
  manufacturer: string;
  productId: string;
  model: string | null;
  serial: string | null;
  year: number | null;
  week: number | null;
  modelYear: boolean;
  versionMajor: number;
  versionMinor: number;
  gamma: number | null;
  digital: boolean;
  colorModes: string[];
  rangeHz: [number, number] | null;
  adaptiveSyncHz: [number, number] | null;
  wideColor: string[];
  hdrFormats: string[];
  hdrPq: boolean;
  issue: "invalid" | "incomplete" | "checksum" | null;
}

interface GamutResult {
  name: string;
  coverage: number;
  areaRatio: number;
  points: Chromaticity[];
}

interface HdrInfo {
  queried: boolean;
  legacy: boolean;
  hdrSupported: boolean;
  activeMode: number;
  encoding: number;
  bitsPerChannel: number;
}

interface OverviewWarning {
  code: string;
  detail: string | null;
}

interface DisplayOverviewData {
  deviceName: string;
  interfaceId: string;
  name: string;
  primary: boolean;
  mirrored: boolean;
  width: number;
  height: number;
  hasMode: boolean;
  modeWidth: number;
  modeHeight: number;
  refreshHz: number;
  scalePercent: number | null;
  nativeWidth: number | null;
  nativeHeight: number | null;
  connectionKind: string;
  physicalConnector: string;
  physicalWidthCm: number | null;
  physicalHeightCm: number | null;
  sizeInches: number | null;
  dpiX: number | null;
  dpiY: number | null;
  primaries: Chromaticity[];
  whitePoint: Chromaticity | null;
  gamuts: GamutResult[];
  profilePath: string;
  edid: EdidInfo;
  hdr: HdrInfo;
  maxLuminanceNits: number | null;
  maxAverageFullFrameLuminanceNits: number | null;
  minLuminanceNits: number | null;
  warnings: OverviewWarning[];
}

// ===== CIE 1931 xy 色度图 =====

/** CIE 1931 2° 光谱轨迹，390–700 nm 每 10 nm 采样 */
const LOCUS: Chromaticity[] = [
  [0.1738, 0.0049], [0.1733, 0.0048], [0.1726, 0.0048], [0.1714, 0.0051], [0.1689, 0.0069],
  [0.1644, 0.0109], [0.1566, 0.0177], [0.144, 0.0297], [0.1241, 0.0578], [0.0913, 0.1327],
  [0.0454, 0.295], [0.0082, 0.5384], [0.0139, 0.7502], [0.0743, 0.8338], [0.1547, 0.8059],
  [0.2296, 0.7543], [0.3016, 0.6923], [0.3731, 0.6245], [0.4441, 0.5547], [0.5125, 0.4866],
  [0.5752, 0.4242], [0.627, 0.3725], [0.6658, 0.334], [0.6915, 0.3083], [0.7079, 0.292],
  [0.719, 0.2809], [0.726, 0.274], [0.73, 0.27], [0.732, 0.268], [0.7334, 0.2666],
  [0.734, 0.266], [0.7347, 0.2653],
];

const CHART_SIZE = 400;
const CHART_LEFT = 40;
const CHART_TOP = 20;

/** xy 色度坐标 → SVG 坐标（x 范围 0–0.8，y 范围 0–0.9） */
function chartPoint(p: Chromaticity): [number, number] {
  return [CHART_LEFT + (p[0] / 0.8) * CHART_SIZE, CHART_TOP + CHART_SIZE - (p[1] / 0.9) * CHART_SIZE];
}

let locusImageCache: string | null = null;

/** 按 CIE 1931 xy 逐像素换算 sRGB 颜色，生成光谱轨迹内的彩色底图（懒加载缓存） */
function locusImageUrl(): string {
  if (locusImageCache) return locusImageCache;
  const canvas = document.createElement("canvas");
  canvas.width = CHART_SIZE;
  canvas.height = CHART_SIZE;
  const ctx = canvas.getContext("2d");
  if (!ctx) return "";
  const image = ctx.createImageData(CHART_SIZE, CHART_SIZE);
  const data = image.data;
  for (let y = 0; y < CHART_SIZE; y++) {
    for (let x = 0; x < CHART_SIZE; x++) {
      const cx = (x / CHART_SIZE) * 0.8;
      const cy = (1 - y / CHART_SIZE) * 0.9;
      let inside = false;
      for (let i = 0, j = LOCUS.length - 1; i < LOCUS.length; j = i++) {
        const [xi, yi] = LOCUS[i];
        const [xj, yj] = LOCUS[j];
        if (yi > cy !== yj > cy && cx < ((xj - xi) * (cy - yi)) / (yj - yi) + xi) inside = !inside;
      }
      if (!inside || cy <= 0) continue;
      const X = cx / cy;
      const Z = (1 - cx - cy) / cy;
      const r = 3.2406 * X - 1.5372 - 0.4986 * Z;
      const g = -0.9689 * X + 1.8758 + 0.0415 * Z;
      const b = 0.0557 * X - 0.204 + 1.057 * Z;
      const max = Math.max(1, r, g, b);
      const gamma = (v: number) => {
        const c = Math.min(1, Math.max(0, v / max));
        return Math.round(255 * (c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055));
      };
      const offset = (y * CHART_SIZE + x) * 4;
      data[offset] = gamma(r);
      data[offset + 1] = gamma(g);
      data[offset + 2] = gamma(b);
      data[offset + 3] = 255;
    }
  }
  ctx.putImageData(image, 0, 0);
  locusImageCache = canvas.toDataURL("image/png");
  return locusImageCache;
}

const REFERENCE_TRIANGLE_COLORS: Record<string, string> = {
  "sRGB": "#FFFFFF",
  "DCI-P3": "#FFFF00",
  "NTSC (1953)": "#00FFFF",
};

function ChromaticityChart({
  primaries,
  whitePoint,
  gamuts,
}: {
  primaries: Chromaticity[];
  whitePoint: Chromaticity | null;
  gamuts: GamutResult[];
}) {
  const [image] = useState(locusImageUrl);
  const gridColor = useColorModeValue("rgba(0,0,0,0.16)", "rgba(255,255,255,0.16)");
  const labelColor = useColorModeValue("rgba(0,0,0,0.55)", "rgba(255,255,255,0.6)");

  const toPoints = (points: Chromaticity[]) =>
    points
      .map((p) => {
        const [x, y] = chartPoint(p);
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");

  const referenceTriangles = gamuts
    .filter((g) => REFERENCE_TRIANGLE_COLORS[g.name])
    .map((g) => ({ name: g.name, color: REFERENCE_TRIANGLE_COLORS[g.name], points: g.points }));

  const validPrimaries = primaries.length === 3;
  const white = whitePoint && whitePoint[0] > 0 && whitePoint[1] > 0 ? chartPoint(whitePoint) : null;

  return (
    <Box w="100%" maxW="340px" mx="auto">
      <svg
        viewBox="0 0 460 460"
        width="100%"
        height="100%"
        role="img"
        aria-label="CIE 1931 xy"
        style={{ display: "block", pointerEvents: "none" }}
      >
        {image && <image href={image} x={CHART_LEFT} y={CHART_TOP} width={CHART_SIZE} height={CHART_SIZE} />}

        {Array.from({ length: 10 }, (_, i) => {
          const y = CHART_TOP + CHART_SIZE - (i / 9) * CHART_SIZE;
          return (
            <g key={`h${i}`}>
              <line x1={CHART_LEFT} x2={CHART_LEFT + CHART_SIZE} y1={y} y2={y} stroke={gridColor} strokeWidth={0.5} />
              <text x={CHART_LEFT - 6} y={y + 4} textAnchor="end" fontSize={11} fill={labelColor}>
                {(i / 10).toFixed(1)}
              </text>
            </g>
          );
        })}

        {Array.from({ length: 9 }, (_, i) => {
          const x = CHART_LEFT + (i / 8) * CHART_SIZE;
          return (
            <g key={`v${i}`}>
              <line x1={x} x2={x} y1={CHART_TOP} y2={CHART_TOP + CHART_SIZE} stroke={gridColor} strokeWidth={0.5} />
              <text x={x} y={CHART_TOP + CHART_SIZE + 18} textAnchor="middle" fontSize={11} fill={labelColor}>
                {(i / 10).toFixed(1)}
              </text>
            </g>
          );
        })}

        {referenceTriangles.map((tri) => (
          <polygon
            key={tri.name}
            points={toPoints(tri.points)}
            fill="none"
            stroke={tri.color}
            strokeWidth={1.5}
            strokeDasharray="4 3"
          />
        ))}

        {validPrimaries && (
          <polygon points={toPoints(primaries)} fill="none" stroke="#FF1493" strokeWidth={3} />
        )}

        {white && <circle cx={white[0]} cy={white[1]} r={4} fill="#FFFFFF" stroke="#000000" strokeWidth={1} />}
      </svg>
    </Box>
  );
}

// ===== 文案格式化（结构化数据 → 本地化文本）=====

const K = "screenTest.overview";

function formatNitsValue(v: number): string {
  return Number(v.toFixed(4)).toString();
}

function modeText(d: DisplayOverviewData, t: TFunction): string {
  return d.hasMode ? `${d.modeWidth} × ${d.modeHeight} · ${d.refreshHz} Hz` : t(`${K}.values.notProvided`);
}

function scaleText(d: DisplayOverviewData, t: TFunction): string {
  return d.scalePercent != null ? `${d.scalePercent}%` : t(`${K}.values.notProvided`);
}

function connectorLabel(d: DisplayOverviewData, t: TFunction): string {
  switch (d.physicalConnector) {
    case "hdmi":
      return "HDMI";
    case "dvi":
      return "DVI";
    case "displayPort":
      return "DisplayPort";
    case "hd15":
      return t(`${K}.values.connectorVga`);
    case "analogTv":
      return t(`${K}.values.connectorAnalogTv`);
    case "lvds":
      return "LVDS";
    case "sdi":
      return "SDI";
    default:
      return t(`${K}.values.connectorUnknown`);
  }
}

function connectionText(d: DisplayOverviewData, t: TFunction): string {
  if (d.connectionKind === "internal") return t(`${K}.values.internalPanel`);
  if (!d.connectionKind) return t(`${K}.values.notProvided`);
  return `${connectorLabel(d, t)} · ${t(`${K}.values.externalDisplay`)}`;
}

function sizeText(d: DisplayOverviewData, t: TFunction): string {
  if (d.sizeInches == null || d.physicalWidthCm == null || d.physicalHeightCm == null) {
    return t(`${K}.values.notProvided`);
  }
  return t(`${K}.values.inches`, {
    inches: d.sizeInches.toFixed(1),
    width: d.physicalWidthCm.toFixed(1),
    height: d.physicalHeightCm.toFixed(1),
  });
}

function dpiText(d: DisplayOverviewData, t: TFunction): string {
  if (d.dpiX == null || d.dpiY == null) return t(`${K}.values.notProvided`);
  return t(`${K}.values.ppi`, { x: d.dpiX.toFixed(1), y: d.dpiY.toFixed(1) });
}

function dateText(edid: EdidInfo, t: TFunction): string {
  if (edid.year == null) return t(`${K}.values.notProvided`);
  if (edid.modelYear) return t(`${K}.values.dateModelYear`, { year: edid.year });
  if (edid.week != null) return t(`${K}.values.dateWeek`, { year: edid.year, week: edid.week });
  return t(`${K}.values.dateYear`, { year: edid.year });
}

function colorModesText(edid: EdidInfo, t: TFunction): string {
  if (edid.colorModes.length === 0) return t(`${K}.values.notProvided`);
  return edid.colorModes.map((m) => (m === "Analog" ? t(`${K}.values.analogSignal`) : m)).join(" / ");
}

function rangeText(edid: EdidInfo, t: TFunction): string {
  if (!edid.rangeHz) return t(`${K}.values.notProvided`);
  return t(`${K}.values.rangeHz`, { min: edid.rangeHz[0], max: edid.rangeHz[1] });
}

function vrrText(edid: EdidInfo, t: TFunction): string {
  if (!edid.adaptiveSyncHz) return t(`${K}.values.adaptiveSyncUndeclared`);
  return t(`${K}.values.freeSync`, { min: edid.adaptiveSyncHz[0], max: edid.adaptiveSyncHz[1] });
}

function hdrStatusText(hdr: HdrInfo, t: TFunction): string {
  if (!hdr.queried) return t(`${K}.values.hdrUnavailable`);
  if (hdr.legacy) {
    return t(`${K}.values.legacyColor`, {
      support: hdr.hdrSupported ? t(`${K}.values.supported`) : t(`${K}.values.notReportedSupported`),
      active: hdr.activeMode !== 0 ? t(`${K}.values.enabled`) : t(`${K}.values.disabled`),
    });
  }
  if (!hdr.hdrSupported) return t(`${K}.values.hdrUnsupported`);
  return hdr.activeMode === 2 ? t(`${K}.values.hdrOn`) : t(`${K}.values.hdrOff`);
}

function encodingName(encoding: number, t: TFunction): string {
  switch (encoding) {
    case 0:
      return "RGB";
    case 1:
      return "YCbCr 4:4:4";
    case 2:
      return "YCbCr 4:2:2";
    case 3:
      return "YCbCr 4:2:0";
    default:
      return t(`${K}.values.unknownEncoding`);
  }
}

function signalText(hdr: HdrInfo, t: TFunction): string {
  if (!hdr.queried) return t(`${K}.values.notProvided`);
  return t(`${K}.values.signal`, {
    encoding: encodingName(hdr.encoding, t),
    bits: hdr.bitsPerChannel,
  });
}

function nitsText(v: number | null, t: TFunction): string {
  if (v == null) return t(`${K}.values.notProvided`);
  return t(`${K}.values.nits`, { value: formatNitsValue(v) });
}

const HDR_TIERS = [400, 500, 600, 1000, 1400, 2000];

function hdrTierText(peak: number | null, t: TFunction): string {
  if (peak == null) return t(`${K}.values.hdrTierUnknown`);
  let tier: number | null = null;
  for (const candidate of HDR_TIERS) {
    if (peak >= candidate) tier = candidate;
  }
  if (tier == null) return t(`${K}.values.hdrTierUnknown`);
  return t(`${K}.values.hdrTierKnown`, { tier });
}

function gamutSummary(gamuts: GamutResult[], t: TFunction): string {
  const srgb = gamuts.find((g) => g.name === "sRGB");
  const p3 = gamuts.find((g) => g.name === "DCI-P3");
  if (!srgb || !p3 || !Number.isFinite(srgb.coverage) || !Number.isFinite(p3.coverage)) {
    return t(`${K}.summary.noData`);
  }
  const vars = { srgb: srgb.coverage.toFixed(1), p3: p3.coverage.toFixed(1) };
  if (srgb.coverage >= 98 && p3.coverage >= 95) return t(`${K}.summary.wide`, vars);
  if (srgb.coverage >= 98) return t(`${K}.summary.standard`, vars);
  if (srgb.coverage >= 90) return t(`${K}.summary.most`, vars);
  return t(`${K}.summary.limited`, vars);
}

const GAMUT_EXPLAIN_KEYS: Record<string, string> = {
  "sRGB": "srgb",
  "DCI-P3": "dciP3",
  "Adobe RGB": "adobeRgb",
  "NTSC (1953)": "ntsc1953",
  "Rec.2020": "rec2020",
};

function warningText(w: OverviewWarning, t: TFunction): string {
  const detail = w.detail ?? "";
  switch (w.code) {
    case "invalidEdid":
      return t(`${K}.warnings.invalidEdid`);
    case "incompleteEdid":
      return t(`${K}.warnings.incompleteEdid`);
    case "checksumEdid":
      return t(`${K}.warnings.checksumEdid`);
    case "monitorDescribeFailed":
      return t(`${K}.warnings.monitorDescribeFailed`, { error: detail });
    case "invalidPrimaries":
      return t(`${K}.warnings.invalidPrimaries`);
    case "profileFailed":
      return t(`${K}.warnings.profileFailed`, { error: detail });
    default:
      return detail || w.code;
  }
}

function monitorSummary(d: DisplayOverviewData, t: TFunction): string {
  const parts: string[] = [];
  if (d.primary) parts.push(t(`${K}.primary`));
  parts.push(d.name || t(`${K}.unknownMonitor`));
  parts.push(modeText(d, t));
  parts.push(`${t(`${K}.scale`)} ${scaleText(d, t)}`);
  return parts.join(" · ");
}

interface InfoRow {
  label: string;
  value: string;
}

function coordText(p: Chromaticity | null | undefined, fallback: string): string {
  return p ? `x ${p[0].toFixed(4)} · y ${p[1].toFixed(4)}` : fallback;
}

function buildSpecRows(d: DisplayOverviewData, t: TFunction): InfoRow[] {
  const np = t(`${K}.values.notProvided`);
  return [
    {
      label: t(`${K}.labels.manufacturerProduct`),
      value: `${d.edid.manufacturer || np} / ${d.edid.productId || np}`,
    },
    { label: t(`${K}.labels.connection`), value: connectionText(d, t) },
    { label: t(`${K}.labels.screenSize`), value: sizeText(d, t) },
    { label: t(`${K}.labels.pixelDensity`), value: dpiText(d, t) },
    { label: t(`${K}.labels.refreshRange`), value: rangeText(d.edid, t) },
  ];
}

function buildAllRows(d: DisplayOverviewData, t: TFunction): InfoRow[] {
  const e = d.edid;
  const np = t(`${K}.values.notProvided`);
  const nd = t(`${K}.values.notDeclared`);
  return [
    {
      label: t(`${K}.labels.manufacturerProduct`),
      value: `${e.manufacturer || np} / ${e.productId || np}`,
    },
    { label: t(`${K}.labels.model`), value: e.model ?? np },
    { label: t(`${K}.labels.serial`), value: e.serial ?? np },
    { label: t(`${K}.labels.manufactureDate`), value: dateText(e, t) },
    { label: t(`${K}.labels.edidVersion`), value: e.valid ? `${e.versionMajor}.${e.versionMinor}` : np },
    {
      label: t(`${K}.labels.nativeResolution`),
      value: d.nativeWidth != null && d.nativeHeight != null ? `${d.nativeWidth} × ${d.nativeHeight}` : np,
    },
    { label: t(`${K}.labels.connection`), value: connectionText(d, t) },
    { label: t(`${K}.labels.screenSize`), value: sizeText(d, t) },
    { label: t(`${K}.labels.pixelDensity`), value: dpiText(d, t) },
    { label: t(`${K}.labels.red`), value: coordText(d.primaries[0], np) },
    { label: t(`${K}.labels.green`), value: coordText(d.primaries[1], np) },
    { label: t(`${K}.labels.blue`), value: coordText(d.primaries[2], np) },
    { label: t(`${K}.labels.white`), value: coordText(d.whitePoint, np) },
    { label: t(`${K}.labels.colorModes`), value: colorModesText(e, t) },
    { label: t(`${K}.labels.gamma`), value: e.gamma != null ? e.gamma.toFixed(2) : np },
    { label: t(`${K}.labels.refreshRange`), value: rangeText(e, t) },
    { label: t(`${K}.labels.variableRefresh`), value: vrrText(e, t) },
    { label: t(`${K}.labels.wideColor`), value: e.wideColor.length > 0 ? e.wideColor.join(" / ") : nd },
  ];
}

function buildHdrRows(d: DisplayOverviewData, t: TFunction): InfoRow[] {
  const e = d.edid;
  const nd = t(`${K}.values.notDeclared`);
  const rows: InfoRow[] = [
    {
      label: d.hdr.queried && d.hdr.legacy ? t(`${K}.labels.advancedColorStatus`) : t(`${K}.labels.hdrStatus`),
      value: hdrStatusText(d.hdr, t),
    },
  ];
  if (d.hdr.queried) {
    rows.push({ label: t(`${K}.labels.outputSignal`), value: signalText(d.hdr, t) });
  }
  rows.push(
    { label: t(`${K}.labels.hdrFormats`), value: e.hdrFormats.length > 0 ? e.hdrFormats.join(" / ") : nd },
    { label: t(`${K}.labels.peakBrightness`), value: nitsText(d.maxLuminanceNits, t) },
    { label: t(`${K}.labels.fullFrameBrightness`), value: nitsText(d.maxAverageFullFrameLuminanceNits, t) },
    { label: t(`${K}.labels.minBrightness`), value: nitsText(d.minLuminanceNits, t) },
    { label: t(`${K}.labels.displayHdrTier`), value: hdrTierText(d.maxLuminanceNits, t) },
  );
  return rows;
}

// ===== 视图 =====

function InfoRowView({ row, labelColor, valueColor }: { row: InfoRow; labelColor: string; valueColor: string }) {
  return (
    <HStack align="flex-start" spacing={4}>
      <Text fontSize="sm" color={labelColor} w="136px" flexShrink={0} lineHeight="1.5">
        {row.label}
      </Text>
      <Text fontSize="sm" color={valueColor} flex={1} minW={0} lineHeight="1.5" wordBreak="break-word" userSelect="text">
        {row.value}
      </Text>
    </HStack>
  );
}

function GamutHelp({ name, t, subColor }: { name: string; t: TFunction; subColor: string }) {
  const textColor = useColorModeValue("gray.800", "#f2f2f2");
  const explainKey = GAMUT_EXPLAIN_KEYS[name];
  const explanation = explainKey ? t(`${K}.gamutExplain.${explainKey}`) : t(`${K}.gamutExplain.generic`);
  return (
    <Popover trigger="hover" placement="right" openDelay={120} closeDelay={80} gutter={8}>
      <PopoverTrigger>
        <Box
          as="span"
          display="inline-flex"
          alignItems="center"
          color={subColor}
          cursor="help"
          _hover={{ color: textColor }}
          aria-label={t(`${K}.gamutHelpTitle`, { name })}
        >
          <CircleQuestionMark size={14} />
        </Box>
      </PopoverTrigger>
      <PopoverContent w="320px" maxW="85vw" borderRadius="2xl" boxShadow="xl" _focus={{ outline: "none" }}>
        <PopoverArrow />
        <PopoverBody p={4}>
          <Text fontSize="sm" fontWeight="bold" color={textColor} mb={1.5}>
            {name}
          </Text>
          <Text fontSize="sm" color={textColor} lineHeight="1.7">
            {explanation}
          </Text>
          <Text fontSize="xs" color={subColor} mt={3} whiteSpace="pre-line" lineHeight="1.6">
            {t(`${K}.gamutHelpNote`)}
          </Text>
        </PopoverBody>
      </PopoverContent>
    </Popover>
  );
}

export function DisplayOverview() {
  const { t } = useTranslation();
  const { getActiveColor } = useThemeColor();
  const activeColor = getActiveColor();

  const textColor = useColorModeValue("gray.800", "#f2f2f2");
  const subColor = useColorModeValue("gray.500", "#8c8c8c");
  const cardBorder = useColorModeValue("gray.200", "#303030");
  const subtleBg = useColorModeValue("rgba(0,0,0,0.03)", "rgba(255,255,255,0.04)");
  const hoverBg = useColorModeValue("rgba(0,0,0,0.06)", "rgba(255,255,255,0.08)");
  const warnBg = useColorModeValue("orange.50", "rgba(214,158,46,0.12)");
  const warnColor = useColorModeValue("orange.700", "orange.200");

  const [displays, setDisplays] = useState<DisplayOverviewData[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [paramsOpen, setParamsOpen] = useState(false);
  const [hdrOpen, setHdrOpen] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await invoke<DisplayOverviewData[]>("get_display_overview");
      setDisplays(list);
      setSelectedIndex((prev) => (prev < list.length ? prev : 0));
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const selected = displays[selectedIndex] ?? null;

  const options = useMemo(
    () => displays.map((d, i) => ({ value: String(i), label: monitorSummary(d, t) })),
    [displays, t],
  );

  const specRows = useMemo(() => (selected ? buildSpecRows(selected, t) : []), [selected, t]);
  const allRows = useMemo(() => (selected ? buildAllRows(selected, t) : []), [selected, t]);
  const hdrRows = useMemo(() => (selected ? buildHdrRows(selected, t) : []), [selected, t]);

  const handleOpenDisplaySettings = useCallback(() => {
    invoke("open_system_browser", { url: "ms-settings:display" }).catch((e) => {
      console.error("open display settings failed:", e);
    });
  }, []);

  if (error && displays.length === 0) {
    return (
      <Text fontSize="sm" color="red.400">
        {t(`${K}.loadFailed`, { error })}
      </Text>
    );
  }

  if (loading && displays.length === 0) {
    return (
      <Text fontSize="sm" color={subColor}>
        {t(`${K}.loading`)}
      </Text>
    );
  }

  if (!selected) {
    return (
      <Text fontSize="sm" color={subColor}>
        {t(`${K}.noDisplays`)}
      </Text>
    );
  }

  const hdrSummary = [hdrStatusText(selected.hdr, t), selected.hdr.queried ? signalText(selected.hdr, t) : null]
    .filter(Boolean)
    .join("  ·  ");

  return (
    <VStack align="stretch" spacing={4}>
      {/* 显示器切换 + 刷新 */}
      <HStack spacing={2} align="center">
        <Box flex={1} maxW="480px">
          <CustomSelect
            value={String(selectedIndex)}
            onChange={(v) => setSelectedIndex(Number(v))}
            options={options}
            width="100%"
            placeholder={t(`${K}.selectMonitor`)}
          />
        </Box>
        <Button
          size="sm"
          variant="outline"
          borderRadius="xl"
          leftIcon={<RefreshCw size={14} />}
          isLoading={loading}
          onClick={() => void load()}
        >
          {t(`${K}.refresh`)}
        </Button>
      </HStack>

      {error && displays.length > 0 && (
        <Text fontSize="sm" color="red.400">
          {t(`${K}.loadFailed`, { error })}
        </Text>
      )}

      {/* 当前显示器标题卡 */}
      <LiquidGlassCard p={5}>
        <HStack spacing={4} align="center">
          <Box color={activeColor} flexShrink={0}>
            <Monitor size={40} strokeWidth={1.5} />
          </Box>
          <VStack align="start" spacing={1} flex={1} minW={0}>
            <Text fontSize="xl" fontWeight="bold" color={textColor} lineHeight="1.3">
              {selected.name || t(`${K}.unknownMonitor`)}
            </Text>
            <Text fontSize="sm" color={subColor}>
              {selected.primary ? `${t(`${K}.primary`)} · ` : ""}
              {modeText(selected, t)}
            </Text>
          </VStack>
          <VStack align="end" spacing={0.5} flexShrink={0}>
            <Text fontSize="xs" color={subColor}>
              {t(`${K}.scale`)}
            </Text>
            <Text fontSize="md" fontWeight="bold" color={textColor}>
              {scaleText(selected, t)}
            </Text>
          </VStack>
        </HStack>
      </LiquidGlassCard>

      {selected.warnings.length > 0 && (
        <Box bg={warnBg} color={warnColor} px={4} py={3} borderRadius="xl">
          <VStack align="start" spacing={1}>
            {selected.warnings.map((w, i) => (
              <Text key={i} fontSize="sm">
                {warningText(w, t)}
              </Text>
            ))}
          </VStack>
        </Box>
      )}

      <Grid templateColumns={{ base: "1fr", lg: "minmax(0, 1fr) minmax(0, 1fr)" }} gap={4} alignItems="start">
        {/* 左列：规格 / HDR */}
        <VStack align="stretch" spacing={4}>
          <LiquidGlassCard p={5}>
            <VStack align="stretch" spacing={4}>
              <Box>
                <Text fontSize="lg" fontWeight="bold" color={textColor}>
                  {t(`${K}.specsTitle`)}
                </Text>
                <Text fontSize="xs" color={subColor} mt={0.5}>
                  {t(`${K}.specsSubtitle`)}
                </Text>
              </Box>

              <VStack align="stretch" spacing={2.5}>
                {specRows.map((row, i) => (
                  <InfoRowView key={i} row={row} labelColor={subColor} valueColor={textColor} />
                ))}
              </VStack>

              <Box border="1px solid" borderColor={cardBorder} borderRadius="xl" overflow="hidden">
                <Box
                  role="button"
                  tabIndex={0}
                  px={3}
                  py={2.5}
                  bg={subtleBg}
                  cursor="pointer"
                  _hover={{ bg: hoverBg }}
                  transition="background 0.15s"
                  onClick={() => setParamsOpen((o) => !o)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setParamsOpen((o) => !o);
                    }
                  }}
                >
                  <HStack justify="space-between" align="center">
                    <Text fontSize="sm" fontWeight="semibold" color={textColor}>
                      {t(`${K}.allParams`)}
                    </Text>
                    <ChevronDown
                      size={16}
                      color={subColor}
                      style={{
                        transform: paramsOpen ? "rotate(180deg)" : "rotate(0deg)",
                        transition: "transform 0.2s",
                        flexShrink: 0,
                      }}
                    />
                  </HStack>
                </Box>
                {paramsOpen && (
                  <VStack align="stretch" spacing={2.5} px={3} py={3} borderTop="1px solid" borderColor={cardBorder}>
                    {allRows.map((row, i) => (
                      <InfoRowView key={i} row={row} labelColor={subColor} valueColor={textColor} />
                    ))}
                  </VStack>
                )}
              </Box>
            </VStack>
          </LiquidGlassCard>

          <LiquidGlassCard p={5}>
            <VStack align="stretch" spacing={hdrOpen ? 4 : 0}>
              <Box
                role="button"
                tabIndex={0}
                cursor="pointer"
                onClick={() => setHdrOpen((o) => !o)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    setHdrOpen((o) => !o);
                  }
                }}
              >
                <HStack spacing={3} align="center">
                  <Sun size={24} color={activeColor} style={{ flexShrink: 0 }} />
                  <Box flex={1} minW={0}>
                    <Text fontSize="md" fontWeight="bold" color={textColor}>
                      {t(`${K}.hdrTitle`)}
                    </Text>
                    <Text fontSize="xs" color={subColor} mt={0.5}>
                      {hdrSummary}
                    </Text>
                  </Box>
                  <ChevronDown
                    size={16}
                    color={subColor}
                    style={{
                      transform: hdrOpen ? "rotate(180deg)" : "rotate(0deg)",
                      transition: "transform 0.2s",
                      flexShrink: 0,
                    }}
                  />
                </HStack>
              </Box>

              {hdrOpen && (
                <>
                  <VStack align="stretch" spacing={2.5}>
                    {hdrRows.map((row, i) => (
                      <InfoRowView key={i} row={row} labelColor={subColor} valueColor={textColor} />
                    ))}
                  </VStack>
                  <Text fontSize="xs" color={subColor} lineHeight="1.6">
                    {t(`${K}.hdrNote`)}
                  </Text>
                  <HStack>
                    <Button size="sm" variant="outline" borderRadius="xl" onClick={handleOpenDisplaySettings}>
                      {t(`${K}.openDisplaySettings`)}
                    </Button>
                  </HStack>
                </>
              )}
            </VStack>
          </LiquidGlassCard>
        </VStack>

        {/* 右列：一句话看懂 + 色域表现 */}
        <VStack align="stretch" spacing={4}>
          <LiquidGlassCard p={5}>
            <VStack align="stretch" spacing={2}>
              <HStack spacing={2}>
                <Sparkles size={16} color={activeColor} />
                <Text fontSize="sm" fontWeight="bold" color={textColor}>
                  {t(`${K}.summaryTitle`)}
                </Text>
              </HStack>
              <Text fontSize="sm" color={textColor} lineHeight="1.7">
                {gamutSummary(selected.gamuts, t)}
              </Text>
              <Text fontSize="xs" color={subColor}>
                {t(`${K}.summaryNote`)}
              </Text>
            </VStack>
          </LiquidGlassCard>

          <LiquidGlassCard p={5}>
            <VStack align="stretch" spacing={4}>
              <HStack justify="space-between" align="center">
                <Text fontSize="lg" fontWeight="bold" color={textColor}>
                  {t(`${K}.gamutTitle`)}
                </Text>
                <Text fontSize="xs" color={subColor}>
                  {t(`${K}.gamutChartLabel`)}
                </Text>
              </HStack>

            <ChromaticityChart primaries={selected.primaries} whitePoint={selected.whitePoint} gamuts={selected.gamuts} />

            <Text fontSize="xs" color={subColor}>
              {t(`${K}.gamutLegend`)}
            </Text>

            <Box>
              <Box
                display="grid"
                gridTemplateColumns="1fr 76px 76px"
                columnGap={2}
                pb={2}
                borderBottom="1px solid"
                borderColor={cardBorder}
              >
                <Text fontSize="xs" color={subColor}>
                  {t(`${K}.gamutReference`)}
                </Text>
                <Text fontSize="xs" color={subColor} textAlign="right">
                  {t(`${K}.gamutCoverage`)}
                </Text>
                <Text fontSize="xs" color={subColor} textAlign="right">
                  {t(`${K}.gamutArea`)}
                </Text>
              </Box>

              {selected.gamuts.length === 0 ? (
                <Text fontSize="sm" color={subColor} py={3}>
                  {t(`${K}.gamutNoData`)}
                </Text>
              ) : (
                <VStack align="stretch" spacing={0}>
                  {selected.gamuts.map((g) => (
                    <Box
                      key={g.name}
                      display="grid"
                      gridTemplateColumns="1fr 76px 76px"
                      columnGap={2}
                      alignItems="center"
                      py={2.5}
                      borderBottom="1px solid"
                      borderColor={cardBorder}
                    >
                      <HStack spacing={1.5} minW={0}>
                        <Text fontSize="sm" color={textColor}>
                          {g.name}
                        </Text>
                        <GamutHelp name={g.name} t={t} subColor={subColor} />
                      </HStack>
                      <Text fontSize="sm" color={textColor} textAlign="right" style={{ fontVariantNumeric: "tabular-nums" }}>
                        {g.coverage.toFixed(1)}%
                      </Text>
                      <Text fontSize="sm" color={textColor} textAlign="right" style={{ fontVariantNumeric: "tabular-nums" }}>
                        {g.areaRatio.toFixed(1)}%
                      </Text>
                    </Box>
                  ))}
                </VStack>
              )}
            </Box>

            <Text fontSize="xs" color={subColor}>
              {t(`${K}.gamutFootnote`)}
            </Text>
          </VStack>
        </LiquidGlassCard>
        </VStack>
      </Grid>
    </VStack>
  );
}
