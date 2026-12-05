import { Box, Text, useColorModeValue } from "@chakra-ui/react";
import { useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { useBackground } from "@/contexts/background-context";
import { useThemeColor } from "@/contexts/theme-color-context";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { formatSize } from "@/lib/format-size";
import {
  HISTORY,
  getPerformanceHistory,
  getPerformanceSnapshot,
  startPerformanceStore,
  subscribePerformance,
  type ResourceKey,
} from "@/lib/performance-store";

interface Series {
  data: number[];
  color: string;
}

const CHART_W = 800;
const CHART_H = 220;
const MINI_H = 30;

function formatRate(bps: number): string {
  return bps === 0 ? "0" : `${formatSize(bps)}/s`;
}

function formatUptime(secs: number): string {
  const days = Math.floor(secs / 86400);
  const hours = Math.floor((secs % 86400) / 3600);
  const minutes = Math.floor((secs % 3600) / 60);
  if (days > 0) return `${days} 天 ${hours} 小时 ${minutes} 分`;
  return `${hours} 小时 ${minutes} 分`;
}

function toGb(mb: number): string {
  return (mb / 1024).toFixed(1);
}

/** 迷你图：容器高度固定，数据没到之前也占位，避免卡片高度跳动 */
function MiniChart({ data, color, max }: { data: number[]; color: string; max: number }) {
  const points =
    data.length >= 2
      ? data
          .map((value, index) => {
            const x = (index / (HISTORY - 1)) * 100;
            const y = MINI_H - 2 - (Math.min(value, max) / max) * (MINI_H - 4);
            return `${x},${y}`;
          })
          .join(" ")
      : "";
  return (
    <svg viewBox={`0 0 100 ${MINI_H}`} preserveAspectRatio="none" style={{ width: "100%", height: MINI_H, display: "block" }}>
      {points && (
        <polyline points={points} fill="none" stroke={color} strokeWidth="1.5" vectorEffect="non-scaling-stroke" />
      )}
    </svg>
  );
}

function BigChart({
  series,
  max,
  gridColor,
  labelColor,
}: {
  series: Series[];
  max: number;
  gridColor: string;
  labelColor: string;
}) {
  const rows = 4;
  const paths = series.map((s) => {
    if (s.data.length < 2) return null;
    const pts = s.data.map((value, index) => {
      const x = (index / (HISTORY - 1)) * CHART_W;
      const y = CHART_H - (Math.min(value, max) / max) * CHART_H;
      return `${x},${y}`;
    });
    // 面积只填到最后一个数据点，没有数据的地方不铺阴影
    const lastX = ((s.data.length - 1) / (HISTORY - 1)) * CHART_W;
    return {
      color: s.color,
      line: `M ${pts.join(" L ")}`,
      area: `M ${pts.join(" L ")} L ${lastX},${CHART_H} L 0,${CHART_H} Z`,
    };
  });

  return (
    <Box position="relative">
      <svg viewBox={`0 0 ${CHART_W} ${CHART_H}`} preserveAspectRatio="none" style={{ width: "100%", height: CHART_H, display: "block" }}>
        {Array.from({ length: rows + 1 }).map((_, index) => {
          const y = (index / rows) * CHART_H;
          return (
            <line key={`h-${index}`} x1={0} y1={y} x2={CHART_W} y2={y} stroke={gridColor} strokeWidth="1" vectorEffect="non-scaling-stroke" />
          );
        })}
        {Array.from({ length: 7 }).map((_, index) => {
          const x = (index / 6) * CHART_W;
          return (
            <line key={`v-${index}`} x1={x} y1={0} x2={x} y2={CHART_H} stroke={gridColor} strokeWidth="1" vectorEffect="non-scaling-stroke" />
          );
        })}
        {paths.map((p, index) =>
          p ? (
            <g key={index}>
              <path d={p.area} fill={p.color} opacity={0.12} />
              <path d={p.line} fill="none" stroke={p.color} strokeWidth="1.5" vectorEffect="non-scaling-stroke" />
            </g>
          ) : null,
        )}
      </svg>
      <Text position="absolute" top={0} right={1} fontSize="xs" color={labelColor}>
        {max}
      </Text>
      <Box display="flex" justifyContent="space-between" mt={1}>
        <Text fontSize="xs" color={labelColor}>{HISTORY} 秒</Text>
        <Text fontSize="xs" color={labelColor}>0</Text>
      </Box>
    </Box>
  );
}

export default function PerformancePanel() {
  const { t } = useTranslation();
  const { liquidGlassEnabled } = useBackground();
  const { getActiveColor } = useThemeColor();

  // 采集由应用级 store 负责，这里只订阅；切换页面/页签不会丢历史
  const snap = useSyncExternalStore(subscribePerformance, getPerformanceSnapshot);
  const history = useSyncExternalStore(subscribePerformance, getPerformanceHistory);

  const [selected, setSelected] = useState<ResourceKey>("cpu");

  useEffect(() => {
    startPerformanceStore();
  }, []);

  const textColor = useColorModeValue("gray.800", "#ffffff");
  const subTextColor = useColorModeValue("gray.500", "#9a9a9a");
  const gridColor = useColorModeValue("rgba(0,0,0,0.08)", "rgba(255,255,255,0.1)");
  const cardBg = useColorModeValue("white", "#111111");
  const activeColor = getActiveColor();
  const secondaryColor = useColorModeValue("#3b82f6", "#60a5fa");

  const seriesColors = useMemo(
    () => ({ primary: activeColor, secondary: secondaryColor }),
    [activeColor, secondaryColor],
  );

  const resources = useMemo(() => {
    const cpu = snap?.cpu;
    const memory = snap?.memory;
    const disk = snap?.disk;
    const net = snap?.net;
    const gpu = snap?.gpu;
    const power = snap?.power;
    return [
      {
        key: "cpu" as ResourceKey,
        title: "CPU",
        summary: cpu ? `${cpu.usage?.toFixed(0) ?? "--"}% · ${((cpu.clock_mhz ?? 0) / 1000).toFixed(2)} GHz` : "--",
        series: [{ data: history.cpu[0], color: seriesColors.primary }],
        max: 100,
      },
      {
        key: "memory" as ResourceKey,
        title: t("hardware.performance.memory"),
        summary: memory ? `${toGb(memory.used_mb)} / ${toGb(memory.total_mb)} GB` : "--",
        series: [{ data: history.memory[0], color: seriesColors.primary }],
        max: 100,
      },
      {
        key: "disk" as ResourceKey,
        title: t("hardware.performance.disk"),
        summary: disk ? formatRate(disk.read_bps + disk.write_bps) : "--",
        series: [
          { data: history.disk[0], color: seriesColors.primary },
          { data: history.disk[1], color: seriesColors.secondary },
        ],
        max: Math.max(1024 * 1024, ...history.disk.flat()),
      },
      {
        key: "net" as ResourceKey,
        title: t("hardware.performance.network"),
        summary: net ? `${(net.down_kbs ?? 0).toFixed(1)} KB/s ↓` : "--",
        series: [
          { data: history.net[0], color: seriesColors.primary },
          { data: history.net[1], color: seriesColors.secondary },
        ],
        max: Math.max(100, ...history.net.flat()),
      },
      {
        key: "gpu" as ResourceKey,
        title: t("hardware.performance.gpu"),
        summary: gpu ? `${gpu.usage?.toFixed(0) ?? "--"}% · ${gpu.temp?.toFixed(0) ?? "--"}°C` : "--",
        series: [{ data: history.gpu[0], color: seriesColors.primary }],
        max: 100,
      },
      {
        key: "power" as ResourceKey,
        title: t("hardware.performance.power"),
        summary: power ? `${((power.cpu_watts ?? 0) + (power.gpu_watts ?? 0)).toFixed(1)} W` : "--",
        series: [
          { data: history.power[0], color: seriesColors.primary },
          { data: history.power[1], color: seriesColors.secondary },
        ],
        max: Math.max(50, ...history.power.flat()),
      },
    ];
  }, [snap, history, seriesColors, t]);

  const current = resources.find((r) => r.key === selected) ?? resources[0];

  const stats = useMemo(() => {
    if (!snap) return [];
    switch (selected) {
      case "cpu": {
        const cpu = snap.cpu;
        return [
          { label: t("hardware.performance.usage"), value: `${cpu.usage?.toFixed(0) ?? "--"}%` },
          { label: t("hardware.performance.speed"), value: `${((cpu.clock_mhz ?? 0) / 1000).toFixed(2)} GHz` },
          { label: t("hardware.performance.temperature"), value: cpu.temp != null ? `${cpu.temp.toFixed(0)}°C` : "--" },
          { label: t("hardware.performance.power"), value: cpu.power != null ? `${cpu.power.toFixed(1)} W` : "--" },
          { label: t("hardware.performance.processes"), value: `${cpu.processes}` },
          { label: t("hardware.performance.threads"), value: `${cpu.threads}` },
          { label: t("hardware.performance.handles"), value: `${cpu.handles}` },
          { label: t("hardware.performance.uptime"), value: formatUptime(cpu.uptime_secs) },
          { label: t("hardware.performance.cores"), value: `${cpu.cores}` },
          { label: t("hardware.performance.logical"), value: `${cpu.logical}` },
          {
            label: t("hardware.performance.virtualization"),
            value:
              cpu.virtualization == null
                ? "--"
                : cpu.virtualization
                  ? t("hardware.performance.enabled")
                  : t("hardware.performance.disabled"),
          },
        ];
      }
      case "memory":
        return [
          { label: t("hardware.performance.used"), value: `${toGb(snap.memory.used_mb)} GB` },
          { label: t("hardware.performance.total"), value: `${toGb(snap.memory.total_mb)} GB` },
          { label: t("hardware.performance.available"), value: `${toGb(snap.memory.available_mb)} GB` },
          { label: t("hardware.performance.usage"), value: `${snap.memory.percent.toFixed(0)}%` },
          { label: t("hardware.performance.commit"), value: `${toGb(snap.memory.commit_used_mb)} / ${toGb(snap.memory.commit_total_mb)} GB` },
          { label: t("hardware.performance.workingSet"), value: `${toGb(snap.memory.working_set_total_mb)} GB` },
        ];
      case "disk":
        return [
          { label: t("hardware.performance.read"), value: formatRate(snap.disk.read_bps) },
          { label: t("hardware.performance.write"), value: formatRate(snap.disk.write_bps) },
          { label: t("hardware.performance.temperature"), value: snap.disk.temp != null ? `${snap.disk.temp.toFixed(0)}°C` : "--" },
        ];
      case "net":
        return [
          { label: t("hardware.performance.download"), value: `${(snap.net.down_kbs ?? 0).toFixed(1)} KB/s` },
          { label: t("hardware.performance.upload"), value: `${(snap.net.up_kbs ?? 0).toFixed(1)} KB/s` },
          { label: t("hardware.performance.totalReceived"), value: formatSize(snap.net.total_in_bytes) },
          { label: t("hardware.performance.totalSent"), value: formatSize(snap.net.total_out_bytes) },
        ];
      case "gpu": {
        const gpu = snap.gpu;
        return [
          { label: t("hardware.performance.usage"), value: `${gpu.usage?.toFixed(0) ?? "--"}%` },
          { label: t("hardware.performance.temperature"), value: gpu.temp != null ? `${gpu.temp.toFixed(0)}°C` : "--" },
          { label: t("hardware.performance.power"), value: gpu.power != null ? `${gpu.power.toFixed(1)} W` : "--" },
          { label: t("hardware.performance.speed"), value: gpu.clock_mhz != null ? `${gpu.clock_mhz} MHz` : "--" },
          {
            label: t("hardware.performance.vram"),
            value:
              gpu.vram_used_mb != null && gpu.vram_total_mb != null
                ? `${(gpu.vram_used_mb / 1024).toFixed(1)} / ${(gpu.vram_total_mb / 1024).toFixed(1)} GB`
                : "--",
          },
          { label: t("hardware.performance.fan"), value: gpu.fan_speed != null ? `${gpu.fan_speed} RPM` : "--" },
        ];
      }
      default: {
        const power = snap.power;
        const total = (power.cpu_watts ?? 0) + (power.gpu_watts ?? 0);
        return [
          { label: "CPU", value: power.cpu_watts != null ? `${power.cpu_watts.toFixed(1)} W` : "--" },
          { label: t("hardware.performance.gpu"), value: power.gpu_watts != null ? `${power.gpu_watts.toFixed(1)} W` : "--" },
          { label: t("hardware.performance.sum"), value: `${total.toFixed(1)} W` },
        ];
      }
    }
  }, [snap, selected, t]);

  const shell = (content: React.ReactNode) =>
    liquidGlassEnabled ? (
      <LiquidGlassCard overflow="hidden" position="relative" borderColor="white" p={4}>
        {content}
      </LiquidGlassCard>
    ) : (
      <Box bg={cardBg} borderRadius="3xl" border="1px solid" borderColor="white" overflow="hidden" position="relative" p={4}>
        {content}
      </Box>
    );

  return (
    <Box display="flex" gap={4} alignItems="stretch" flexDirection={{ base: "column", lg: "row" }}>
      <Box w={{ base: "100%", lg: "260px" }} flexShrink={0}>
        {shell(
          <Box display="flex" flexDirection="column" gap={2}>
            {resources.map((resource) => {
              const isSelected = resource.key === selected;
              return (
                <Box
                  key={resource.key}
                  h="92px"
                  px={3}
                  py={2}
                  borderRadius="xl"
                  border="1px solid"
                  borderColor={isSelected ? activeColor : "transparent"}
                  cursor="pointer"
                  onClick={() => setSelected(resource.key)}
                >
                  <Text fontSize="sm" fontWeight="600" color={textColor} noOfLines={1}>
                    {resource.title}
                  </Text>
                  <Text fontSize="xs" color={subTextColor} noOfLines={1} mb={1}>
                    {resource.summary}
                  </Text>
                  <MiniChart
                    data={resource.series[0].data}
                    color={resource.series[0].color}
                    max={resource.max}
                  />
                </Box>
              );
            })}
          </Box>,
        )}
      </Box>

      <Box flex={1} minW={0}>
        {shell(
          <Box>
            <Text fontSize="lg" fontWeight="600" color={textColor} mb={3} noOfLines={1}>
              {current.title}
            </Text>
            <BigChart
              series={current.series}
              max={current.max}
              gridColor={gridColor}
              labelColor={subTextColor}
            />
            <Box
              display="grid"
              gridTemplateColumns={{ base: "repeat(2, 1fr)", md: "repeat(5, 1fr)" }}
              gap={4}
              mt={5}
              minH="132px"
              alignContent="start"
            >
              {stats.map((stat) => (
                <Box key={stat.label}>
                  <Text fontSize="xs" color={subTextColor} noOfLines={1}>
                    {stat.label}
                  </Text>
                  <Text fontSize="lg" fontWeight="600" color={textColor} noOfLines={1}>
                    {stat.value}
                  </Text>
                </Box>
              ))}
            </Box>
          </Box>,
        )}
      </Box>
    </Box>
  );
}
