import { Box, Text, useColorModeValue } from "@chakra-ui/react";
import { AppWindow, ArrowDown, ArrowUp, ChevronRight } from "lucide-react";
import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { useProcessIcons } from "@/hooks/use-process-icons";
import { useBackground } from "@/contexts/background-context";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { formatSize } from "@/lib/format-size";
import { startPerformanceStore } from "@/lib/performance-store";

interface ProcessDetail {
  pid: number;
  parent_pid: number;
  name: string;
  exe_path: string;
  cpu_percent: number;
  memory_bytes: number;
  disk_read_bps: number;
  disk_write_bps: number;
  net_tx_bps: number;
  net_rx_bps: number;
  threads: number;
  status: string;
}

type SortKey = "name" | "cpu" | "memory" | "diskRead" | "diskWrite" | "net" | "threads";

interface Aggregates {
  cpu: number;
  memory: number;
  diskRead: number;
  diskWrite: number;
  netTx: number;
  netRx: number;
  threads: number;
}

interface ProcessGroup extends Aggregates {
  name: string;
  processes: ProcessDetail[];
}

interface RowModel extends Aggregates {
  key: string;
  /** 渲染结果的签名：值没变就不重绘这一行 */
  sig: string;
  name: string;
  pid: number;
  count: number;
  expandable: boolean;
  expanded: boolean;
  indented: boolean;
  exePath: string;
}

interface RowColors {
  textColor: string;
  subTextColor: string;
  rowBorderColor: string;
  hoverBg: string;
  hotBg: string;
}

const GRID_TEMPLATE = "minmax(260px, 1fr) 96px 124px 116px 116px 196px 84px";

/** 高占用单元格着色阈值（线程列不着色） */
const HOT = {
  cpu: 3,
  memory: 400 * 1024 * 1024,
  disk: 1024 * 1024,
  net: 100 * 1024,
};

function formatCpu(value: number): string {
  return value === 0 ? "0%" : `${value.toFixed(1)}%`;
}

function formatMemory(bytes: number): string {
  const mb = bytes / 1024 / 1024;
  return `${mb.toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} MB`;
}

function formatRate(bps: number): string {
  return bps === 0 ? "0" : `${formatSize(bps)}/s`;
}

function sortValue(values: Aggregates, key: SortKey): number {
  switch (key) {
    case "cpu":
      return values.cpu;
    case "memory":
      return values.memory;
    case "diskRead":
      return values.diskRead;
    case "diskWrite":
      return values.diskWrite;
    case "net":
      return values.netTx + values.netRx;
    case "threads":
      return values.threads;
    default:
      return 0;
  }
}

function toAggregates(proc: ProcessDetail): Aggregates {
  return {
    cpu: proc.cpu_percent,
    memory: proc.memory_bytes,
    diskRead: proc.disk_read_bps,
    diskWrite: proc.disk_write_bps,
    netTx: proc.net_tx_bps,
    netRx: proc.net_rx_bps,
    threads: proc.threads,
  };
}

function makeRow(
  key: string,
  name: string,
  proc: ProcessDetail,
  count: number,
  expanded: boolean,
  indented: boolean,
  values: Aggregates,
): RowModel {
  return {
    key,
    sig: [
      name,
      proc.pid,
      count,
      count > 1,
      expanded,
      indented,
      formatCpu(values.cpu),
      formatMemory(values.memory),
      formatRate(values.diskRead),
      formatRate(values.diskWrite),
      formatRate(values.netTx),
      formatRate(values.netRx),
      values.threads,
    ].join("|"),
    name,
    pid: proc.pid,
    count,
    expandable: count > 1,
    expanded,
    indented,
    exePath: proc.exe_path,
    ...values,
  };
}

/** 进程采样器由应用级性能 store 常驻启动，这里只负责读列表 */

const ProcessRow = memo(
  function ProcessRow({
    row,
    iconSrc,
    colors,
    onToggle,
  }: {
    row: RowModel;
    iconSrc: string | undefined;
    colors: RowColors;
    onToggle: (name: string) => void;
  }) {
    return (
      <Box
        display="grid"
        gridTemplateColumns={GRID_TEMPLATE}
        alignItems="center"
        py={2}
        borderBottom="1px solid"
        borderColor={colors.rowBorderColor}
        // 限制每行的布局/样式影响范围，刷新时只重排变化的行
        sx={{ contain: "layout style" }}
        _hover={{ bg: colors.hoverBg }}
        transition="background 0.15s"
      >
        <Box px={4} minW={0}>
          <Box display="flex" alignItems="center" gap={2} minW={0} pl={row.indented ? 6 : 0}>
            {row.expandable ? (
              <Box
                as="button"
                display="inline-flex"
                alignItems="center"
                justifyContent="center"
                w={4}
                h={4}
                flexShrink={0}
                color={colors.subTextColor}
                transform={row.expanded ? "rotate(90deg)" : undefined}
                transition="transform 0.15s"
                onClick={() => onToggle(row.name)}
              >
                <ChevronRight size={14} />
              </Box>
            ) : (
              <Box w={4} h={4} flexShrink={0} />
            )}
            <Box
              w={6}
              h={6}
              borderRadius="md"
              display="flex"
              alignItems="center"
              justifyContent="center"
              flexShrink={0}
              overflow="hidden"
            >
              {iconSrc ? (
                <img
                  src={iconSrc}
                  alt=""
                  style={{ width: "100%", height: "100%", objectFit: "contain" }}
                  loading="lazy"
                />
              ) : (
                <AppWindow size={15} color={colors.subTextColor} />
              )}
            </Box>
            <Box minW={0}>
              <Text fontSize="sm" color={colors.textColor} fontWeight="500" noOfLines={1}>
                {row.count > 1 ? `${row.name} (${row.count})` : row.name}
              </Text>
              <Text fontSize="xs" color={colors.subTextColor} noOfLines={1}>
                PID {row.pid}
              </Text>
            </Box>
            {row.expandable && (
              <Box
                ml="auto"
                minW={5}
                h={5}
                px={1.5}
                borderRadius="full"
                data-corner="round"
                display="inline-flex"
                alignItems="center"
                justifyContent="center"
                bg={colors.hoverBg}
                color={colors.subTextColor}
                fontSize="xs"
                flexShrink={0}
              >
                {row.count}
              </Box>
            )}
          </Box>
        </Box>

        <Box
          px={3}
          display="flex"
          alignItems="center"
          justifyContent="flex-end"
          bg={row.cpu >= HOT.cpu ? colors.hotBg : undefined}
        >
          <Text fontSize="sm" color={colors.textColor}>{formatCpu(row.cpu)}</Text>
        </Box>
        <Box
          px={3}
          display="flex"
          alignItems="center"
          justifyContent="flex-end"
          bg={row.memory >= HOT.memory ? colors.hotBg : undefined}
        >
          <Text fontSize="sm" color={colors.textColor}>{formatMemory(row.memory)}</Text>
        </Box>
        <Box
          px={3}
          display="flex"
          alignItems="center"
          justifyContent="flex-end"
          bg={row.diskRead >= HOT.disk ? colors.hotBg : undefined}
        >
          <Text fontSize="sm" color={colors.textColor}>{formatRate(row.diskRead)}</Text>
        </Box>
        <Box
          px={3}
          display="flex"
          alignItems="center"
          justifyContent="flex-end"
          bg={row.diskWrite >= HOT.disk ? colors.hotBg : undefined}
        >
          <Text fontSize="sm" color={colors.textColor}>{formatRate(row.diskWrite)}</Text>
        </Box>
        <Box
          px={3}
          display="flex"
          alignItems="center"
          justifyContent="flex-end"
          gap={3}
          bg={row.netTx + row.netRx >= HOT.net ? colors.hotBg : undefined}
        >
          <Text fontSize="sm" color={colors.textColor}>{formatRate(row.netTx)}</Text>
          <Text fontSize="sm" color={colors.textColor}>{formatRate(row.netRx)}</Text>
        </Box>
        <Box px={3} display="flex" alignItems="center" justifyContent="flex-end">
          <Text fontSize="sm" color={colors.textColor}>{row.threads}</Text>
        </Box>
      </Box>
    );
  },
  (prev, next) =>
    prev.row.sig === next.row.sig &&
    prev.iconSrc === next.iconSrc &&
    prev.colors === next.colors,
);

export default function ProcessDetailPanel() {
  const { t } = useTranslation();
  const { liquidGlassEnabled } = useBackground();
  const { icons, ensureIcons } = useProcessIcons();

  const [processes, setProcesses] = useState<ProcessDetail[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [sortKey, setSortKey] = useState<SortKey>("memory");
  const [sortDesc, setSortDesc] = useState(true);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const scrollingRef = useRef(false);
  const pendingRef = useRef<ProcessDetail[] | null>(null);

  const cardBg = useColorModeValue("white", "#111111");
  const textColor = useColorModeValue("gray.800", "#ffffff");
  const subTextColor = useColorModeValue("gray.500", "#9a9a9a");
  const hotBg = useColorModeValue("rgba(239,68,68,0.16)", "rgba(239,68,68,0.28)");
  const rowBorderSolid = useColorModeValue("gray.100", "#222222");
  const rowBorderGlass = useColorModeValue("rgba(255,255,255,0.22)", "rgba(255,255,255,0.08)");
  const hoverBgSolid = useColorModeValue("gray.50", "#1a1a1a");
  const hoverBgGlass = useColorModeValue("rgba(255,255,255,0.18)", "rgba(255,255,255,0.06)");
  const groupBgSolid = useColorModeValue("gray.50", "#1c1c1c");

  const rowBorderColor = liquidGlassEnabled ? rowBorderGlass : rowBorderSolid;
  const hoverBg = liquidGlassEnabled ? hoverBgGlass : hoverBgSolid;
  // 玻璃下分组标题行完全透明：再叠一层半透明会比重叠两层更亮，看起来就跟卡片不是同一块玻璃
  const groupHeaderBg = liquidGlassEnabled ? "transparent" : groupBgSolid;

  const colors = useMemo<RowColors>(
    () => ({ textColor, subTextColor, rowBorderColor, hoverBg, hotBg }),
    [textColor, subTextColor, rowBorderColor, hoverBg, hotBg],
  );

  useEffect(() => {
    let cancelled = false;
    let scrollTimer: number | undefined;
    startPerformanceStore();

    const apply = (list: ProcessDetail[]) => {
      setProcesses(list);
      setLoaded(true);
      ensureIcons(list.map((p) => p.exe_path));
    };

    const flushPending = () => {
      const pending = pendingRef.current;
      if (!pending) return;
      pendingRef.current = null;
      apply(pending);
    };

    // 滚动中不重绘：数据先攒着，等滚动停下再应用，避免每秒刷新插进滚动帧里掉帧
    const onScroll = () => {
      scrollingRef.current = true;
      if (scrollTimer) window.clearTimeout(scrollTimer);
      scrollTimer = window.setTimeout(() => {
        scrollingRef.current = false;
        flushPending();
      }, 150);
    };
    window.addEventListener("scroll", onScroll, { capture: true, passive: true });

    const tick = () => {
      invoke<ProcessDetail[]>("get_process_detail_list")
        .then((list) => {
          if (cancelled) return;
          if (scrollingRef.current) {
            pendingRef.current = list;
            return;
          }
          apply(list);
        })
        .catch(() => {});
    };
    tick();
    const timer = setInterval(tick, 1000);

    return () => {
      cancelled = true;
      clearInterval(timer);
      if (scrollTimer) window.clearTimeout(scrollTimer);
      window.removeEventListener("scroll", onScroll, { capture: true });
    };
  }, [ensureIcons]);

  const groups = useMemo(() => {
    const map = new Map<string, ProcessGroup>();
    for (const proc of processes) {
      const existing = map.get(proc.name);
      if (existing) {
        existing.processes.push(proc);
        existing.cpu += proc.cpu_percent;
        existing.memory += proc.memory_bytes;
        existing.diskRead += proc.disk_read_bps;
        existing.diskWrite += proc.disk_write_bps;
        existing.netTx += proc.net_tx_bps;
        existing.netRx += proc.net_rx_bps;
        existing.threads += proc.threads;
      } else {
        map.set(proc.name, {
          name: proc.name,
          processes: [proc],
          cpu: proc.cpu_percent,
          memory: proc.memory_bytes,
          diskRead: proc.disk_read_bps,
          diskWrite: proc.disk_write_bps,
          netTx: proc.net_tx_bps,
          netRx: proc.net_rx_bps,
          threads: proc.threads,
        });
      }
    }

    const list = Array.from(map.values());
    if (sortKey === "name") {
      list.sort((a, b) => a.name.localeCompare(b.name));
      return sortDesc ? list.reverse() : list;
    }
    list.sort((a, b) => sortValue(a, sortKey) - sortValue(b, sortKey));
    return sortDesc ? list.reverse() : list;
  }, [processes, sortKey, sortDesc]);

  const rows = useMemo(() => {
    const out: RowModel[] = [];
    for (const group of groups) {
      const isExpanded = expanded.has(group.name);
      out.push(
        makeRow(group.name, group.name, group.processes[0], group.processes.length, isExpanded, false, group),
      );
      if (!isExpanded) continue;
      const children = [...group.processes].sort((a, b) => {
        const diff = sortValue(toAggregates(a), sortKey) - sortValue(toAggregates(b), sortKey);
        return sortDesc ? -diff : diff;
      });
      for (const proc of children) {
        out.push(makeRow(`${group.name}-${proc.pid}`, proc.name, proc, 1, false, true, toAggregates(proc)));
      }
    }
    return out;
  }, [groups, expanded, sortKey, sortDesc]);

  const handleSort = useCallback((key: SortKey) => {
    setSortKey((prevKey) => {
      if (prevKey === key) {
        setSortDesc((prev) => !prev);
        return prevKey;
      }
      setSortDesc(key !== "name");
      return key;
    });
  }, []);

  const toggleGroup = useCallback((name: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  }, []);

  const headerColumns: { key: SortKey; label: string }[] = [
    { key: "name", label: t("hardware.processes.name") },
    { key: "cpu", label: "CPU" },
    { key: "memory", label: t("hardware.processes.memory") },
    { key: "diskRead", label: t("hardware.processes.diskRead") },
    { key: "diskWrite", label: t("hardware.processes.diskWrite") },
    { key: "net", label: t("hardware.processes.network") },
    { key: "threads", label: t("hardware.processes.threads") },
  ];

  const content = (
    <Box overflowX="auto">
      <Box minW="980px">
        <Box
          display="grid"
          gridTemplateColumns={GRID_TEMPLATE}
          alignItems="center"
          py={2}
          borderBottom="1px solid"
          borderColor={rowBorderColor}
        >
          {headerColumns.map((column, index) => (
            <Box
              key={column.key}
              px={index === 0 ? 4 : 3}
              display="flex"
              alignItems="center"
              justifyContent={index === 0 ? "flex-start" : "flex-end"}
              gap={1}
              color={subTextColor}
              fontSize="sm"
              cursor="pointer"
              _hover={{ color: textColor }}
              transition="color 0.15s"
              onClick={() => handleSort(column.key)}
            >
              <Text as="span">{column.label}</Text>
              {sortKey === column.key &&
                (sortDesc ? <ArrowDown size={12} /> : <ArrowUp size={12} />)}
            </Box>
          ))}
        </Box>

        <Box
          display="flex"
          alignItems="center"
          justifyContent="space-between"
          px={4}
          py={2}
          bg={groupHeaderBg}
          borderBottom="1px solid"
          borderColor={rowBorderColor}
        >
          <Text fontSize="sm" fontWeight="600" color={textColor}>
            {t("hardware.processes.apps", { count: groups.length })}
          </Text>
          <Text fontSize="sm" color={subTextColor}>
            {t("hardware.processes.summary", {
              cpu: formatCpu(groups.reduce((sum, g) => sum + g.cpu, 0)),
              memory: formatMemory(groups.reduce((sum, g) => sum + g.memory, 0)),
            })}
          </Text>
        </Box>

        {rows.length === 0 ? (
          <Text fontSize="sm" color={subTextColor} textAlign="center" py={8}>
            {loaded ? t("hardware.processes.empty") : t("hardware.processes.loading")}
          </Text>
        ) : (
          rows.map((row) => (
            <ProcessRow
              key={row.key}
              row={row}
              iconSrc={icons[row.exePath]}
              colors={colors}
              onToggle={toggleGroup}
            />
          ))
        )}
      </Box>
    </Box>
  );

  if (liquidGlassEnabled) {
    return (
      <LiquidGlassCard overflow="hidden" position="relative" borderColor="white">
        {content}
      </LiquidGlassCard>
    );
  }

  return (
    <Box
      bg={cardBg}
      borderRadius="3xl"
      border="1px solid"
      borderColor="white"
      overflow="hidden"
      position="relative"
    >
      {content}
    </Box>
  );
}
