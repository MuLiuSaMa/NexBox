import { Box, Flex, Text, Heading, VStack, HStack, Badge, Checkbox, Button, Spinner, SimpleGrid, Icon, Progress, Table, Thead, Tbody, Tr, Th, Td, TabPanels, TabPanel, Tooltip, Menu, MenuButton, MenuList, MenuItemOption, MenuOptionGroup, Portal, AlertDialog, AlertDialogOverlay, AlertDialogContent, AlertDialogHeader, AlertDialogBody, AlertDialogFooter } from "@chakra-ui/react";
import { IslandTabs, IslandTabList, IslandTab } from "@/components/ui/island-tabs";
import { useDynamicIsland } from "@/components/ui/dynamic-island";
import { LiquidGlassButton } from "@/components/special/liquid-glass-button";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { localizeWinapp2Name } from "@/config/winapp2-names";
import { useTranslation } from "react-i18next";
import { useState, useEffect, useCallback, useMemo, useRef, memo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  Trash2,
  RefreshCw,
  HardDrive,
  FileText,
  Image,
  AlertTriangle,
  Database,
  Folder,
  File,
  ScanSearch,
  XCircle,
  FolderSearch,
  ShieldCheck,
  Zap,
  Check,
  ChevronDown,
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  FolderOpen,
  Trash,
  Download,
  Bot,
} from "lucide-react";
import { PageBackButton } from "@/components/special/page-back-button";
import { useBackground } from "@/contexts/background-context";
import { useThemeColor } from "@/contexts/theme-color-context";
import { hexToRgba } from "@/lib/color-utils";
import { formatSize } from "@/lib/format-size";
import { useAdaptiveTextColor } from "@/hooks/use-adaptive-text-color";
import AiToolCleanupPanel from "@/components/storage-clean/AiToolCleanupPanel";
import AiCacheFileModal from "@/components/storage-clean/AiCacheFileModal";
import type {
  AiCacheDeleteFailure,
  AiCacheDeleteResult,
  AiCacheEntry,
  AiToolScanResult,
} from "@/types/aiToolCleanup";

import { useColorValue } from "@/hooks/use-color-value";
// ============================================================================
// Types
// ============================================================================

interface CleanItem {
  id: string;
  name: string;
  path: string;
  exists: boolean;
  size_bytes: number;
  requires_admin: boolean;
  description: string;
}

interface QuickScanResult {
  items: CleanItem[];
  total_size: number;
  total_items: number;
  /** 不含需要管理员权限的项:未提权时这些必然清理失败,不该算进"可清理" */
  default_selectable_size: number;
}

interface CleanResult {
  success: boolean;
  message: string;
  freed_bytes: number;
  skipped_files: string[];
}

interface JunkFileInfo {
  path: string;
  name: string;
  size: number;
  original_path?: string | null;
  modified_time: number;
  is_dir: boolean;
  category: string;
}

interface CategoryScanResult {
  category: string;
  display_name: string;
  description: string;
  risk_level: number;
  files: JunkFileInfo[];
  default_select: boolean;
  total_size: number;
  file_count: number;
  /** 跨分类去重时从本分类剔除的字节数 */
  dedup_removed_bytes?: number;
}

interface JunkScanResult {
  categories: CategoryScanResult[];
  total_size: number;
  total_file_count: number;
  scan_duration_ms: number;
  scan_timestamp: number;
  /** 跨分类去重剔除的条目数与字节数(界面据此解释"为什么可清理量变小了") */
  dedup_removed_files?: number;
  dedup_removed_dirs?: number;
  dedup_removed_bytes?: number;
}

interface JunkDeleteResult {
  success_count: number;
  failed_count: number;
  reboot_pending_count: number;
  /** 本次已实际释放;不含待重启删除的部分 */
  freed_size: number;
  /** 重启后才会释放 */
  reboot_pending_size?: number;
  reboot_pending_paths?: string[];
  needs_reboot: boolean;
  failed_files: { path: string; reason: string }[];
}

/** 删除目标:携带扫描时已知的文件大小,避免删除阶段重复 stat */
interface DeleteJunkTarget {
  path: string;
  size: number;
}

/** Winapp2 规则库信息(仿照图吧工具箱的规则库卡片) */
interface Winapp2RuleInfo {
  version: string;
  entry_count: number;
  file_size_bytes: number;
  is_bundled: boolean;
  effective_path: string;
}

interface LargeFileEntry {
  path: string;
  size: number;
  modified: number;
  risk_level: number;
  source_label: string;
}

interface LargeFileScanProgress {
  current_path: string;
  scanned_count: number;
  found_count: number;
  backend: string;
  stage: string;
  message: string;
  elapsed_ms: number;
}

// ============================================================================
// Helpers
// ============================================================================

/** 失败明细弹窗最多渲染的条目数;超出部分用计数说明,避免上万条 DOM 拖垮弹窗 */
const JUNK_FAILURE_DISPLAY_LIMIT = 200;

function formatTime(timestamp: number): string {
  if (!timestamp) return "--";
  const date = new Date(timestamp * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours()
  )}:${pad(date.getMinutes())}`;
}

function getRiskColor(level: number): string {
  switch (level) {
    case 1:
      return "green";
    case 2:
      return "teal";
    case 3:
      return "yellow";
    case 4:
      return "orange";
    case 5:
      return "red";
    default:
      return "gray";
  }
}

// ============================================================================
// 按大小排序(全站共享:快速清理卡片 / 垃圾分类卡片及其文件 / 大文件表格)
// ============================================================================

/** 当前排序方向对应的图标 */
function SizeSortIcon({ desc }: { desc: boolean }) {
  return desc ? <ArrowDownWideNarrow size={14} /> : <ArrowUpNarrowWide size={14} />;
}

/** 快速清理 / 深度清理工具栏使用的下拉排序菜单 */
function SizeSortMenu({
  desc,
  onChange,
  primaryColor,
}: {
  desc: boolean;
  onChange: (desc: boolean) => void;
  primaryColor: string;
}) {
  const { t } = useTranslation();
  return (
    <Menu isLazy>
      <MenuButton
        as={Button}
        size="sm"
        variant="ghost"
        leftIcon={<SizeSortIcon desc={desc} />}
        rightIcon={<ChevronDown size={14} />}
        color={primaryColor}
      >
        {t(desc ? "storageClean.sortSizeDesc" : "storageClean.sortSizeAsc")}
      </MenuButton>
      <MenuList zIndex={1100}>
        <MenuOptionGroup type="radio" value={desc ? "desc" : "asc"} onChange={(v) => onChange(v === "desc")}>
          <MenuItemOption value="desc">{t("storageClean.sortSizeDesc")}</MenuItemOption>
          <MenuItemOption value="asc">{t("storageClean.sortSizeAsc")}</MenuItemOption>
        </MenuOptionGroup>
      </MenuList>
    </Menu>
  );
}

// ============================================================================
// 快速清理 - 单项卡片 (memo 优化:切换勾选时只重渲染受影响的卡片)
// ============================================================================

function getItemIcon(id: string) {
  switch (id) {
    case "temp_user":
    case "temp_system":
      return FileText;
    case "recycle_bin":
      return Trash2;
    case "thumbnail_cache":
      return Image;
    case "prefetch":
      return Database;
    case "wer_archive":
    case "wer_queue":
    case "crash_dumps":
    case "memory_dmp":
    case "minidump":
      return AlertTriangle;
    case "windows_logs":
      return FileText;
    case "thumbs_db":
      return Image;
    default:
      return Folder;
  }
}

interface CleanItemCardProps {
  item: CleanItem;
  isSelected: boolean;
  onToggleSelect: (id: string) => void;
  primaryColor: string;
}

const CleanItemCard = memo(function CleanItemCard({
  item,
  isSelected,
  onToggleSelect,
  primaryColor,
}: CleanItemCardProps) {
  const cm = useColorValue();
  const { t } = useTranslation();
  const { liquidGlassEnabled } = useBackground();
  const headingColor = cm("gray.800", "#ffffff");
  const descColor = cm("gray.500", "#ffffff");
  const pathColor = cm("gray.400", "#666666");
  const hoverBorderBaseColor = cm("gray.300", "#444444");
  const hoverBorderColor = liquidGlassEnabled ? "rgba(255,255,255,0.5)" : hoverBorderBaseColor;
  const IconComponent = getItemIcon(item.id);

  const hasContent = item.exists && item.size_bytes > 0;

  return (
    <LiquidGlassCard
      p={4}
      cursor={hasContent ? "pointer" : "not-allowed"}
      onClick={hasContent ? () => onToggleSelect(item.id) : undefined}
      transition="all 0.2s ease"
      _hover={
        hasContent && !isSelected
          ? {
              borderColor: hoverBorderColor,
            }
          : undefined
      }
      opacity={hasContent ? 1 : 0.45}
      {...(isSelected ? { borderColor: primaryColor } : {})}
    >
      <Flex justify="space-between" align="start">
        <HStack spacing={3}>
          <Checkbox
            isChecked={isSelected}
            onChange={(e) => {
              // 阻止事件冒泡到卡片 onClick,避免复选框被双重切换
              e.stopPropagation();
              onToggleSelect(item.id);
            }}
            isDisabled={!hasContent}
            sx={{
              "& .chakra-checkbox__control": {
                borderColor: isSelected ? primaryColor : undefined,
              },
              "& .chakra-checkbox__control[data-checked]": {
                bg: primaryColor,
                borderColor: primaryColor,
                color: "white",
              },
            }}
          />
          <Box
            w={10}
            h={10}
            borderRadius="lg"
            bg={hasContent ? `${primaryColor}20` : "gray.50"}
            display="flex"
            alignItems="center"
            justifyContent="center"
            color={hasContent ? primaryColor : "gray.400"}
          >
            <IconComponent size={20} />
          </Box>
          <VStack align="start" spacing={0}>
            <Text fontSize="md" fontWeight="semibold" color={headingColor}>
              {t(`storageClean.items.${item.id}.name`)}
            </Text>
            <Text fontSize="xs" color={pathColor}>
              {item.path}
            </Text>
          </VStack>
        </HStack>
        <VStack align="end" spacing={1}>
          {item.requires_admin && (
            <Badge size="sm" colorScheme="orange" variant="subtle" fontSize="xs">
              {t("storageClean.adminRequired")}
            </Badge>
          )}
          <Badge
            size="sm"
            variant="subtle"
            fontSize="xs"
            bg={hasContent ? `${primaryColor}20` : undefined}
            color={hasContent ? primaryColor : undefined}
          >
            {formatSize(item.size_bytes)}
          </Badge>
        </VStack>
      </Flex>
      <Text fontSize="xs" color={descColor} mt={2}>
        {t(`storageClean.items.${item.id}.description`)}
      </Text>
    </LiquidGlassCard>
  );
});

// ============================================================================
// 垃圾清理 - 分类卡片 (memo 优化 + 文件列表仅展开时渲染)
// ============================================================================

interface JunkCategoryCardProps {
  category: CategoryScanResult;
  isSelected: boolean;
  isExpanded: boolean;
  sortDesc: boolean;
  onToggleSelect: (name: string) => void;
  onToggleExpand: (name: string) => void;
  primaryColor: string;
}

const JunkCategoryCard = memo(function JunkCategoryCard({
  category,
  isSelected,
  isExpanded,
  sortDesc,
  onToggleSelect,
  onToggleExpand,
  primaryColor,
}: JunkCategoryCardProps) {
  const cm = useColorValue();
  const { t, i18n } = useTranslation();
  const headingColor = cm("gray.800", "#ffffff");
  const descColor = cm("gray.500", "#ffffff");
  const pathColor = cm("gray.400", "#666666");
  const rowBg = cm("#f7fafc", "#232323");
  const dividerColor = cm("gray.200", "#333333");

  const hasContent = category.file_count > 0;

  // 展开时一次性渲染全部文件会导致界面卡死(如 WindowsTemp 可能上万条)。
  // 每次只渲染前 100 条,点击「加载更多」再追加。
  const PAGE_SIZE = 100;
  const [fileLimit, setFileLimit] = useState(PAGE_SIZE);
  useEffect(() => {
    setFileLimit(PAGE_SIZE);
  }, [category.display_name]);

  // 文件按大小排序后再分页,保证「前 100 条」始终是当前排序方向下最大的文件
  const sortedFiles = useMemo(() => {
    const arr = [...category.files];
    arr.sort((a, b) => (sortDesc ? b.size - a.size : a.size - b.size));
    return arr;
  }, [category.files, sortDesc]);

  const visibleFiles = sortedFiles.slice(0, fileLimit);
  const hasMoreFiles = sortedFiles.length > fileLimit;

  return (
    <LiquidGlassCard
      overflow="hidden"
      transition="all 0.2s ease"
      {...(isSelected ? { borderColor: primaryColor } : {})}
    >
      <Flex justify="space-between" align="start" p={4}>
        <HStack spacing={3} align="start">
          <Checkbox
            isChecked={isSelected}
            onChange={(e) => {
              e.stopPropagation();
              onToggleSelect(category.display_name);
            }}
            isDisabled={!hasContent}
            mt={1}
            sx={{
              "& .chakra-checkbox__control": {
                borderColor: isSelected ? primaryColor : undefined,
              },
              "& .chakra-checkbox__control[data-checked]": {
                bg: primaryColor,
                borderColor: primaryColor,
                color: "white",
              },
            }}
          />
          <VStack align="start" spacing={1}>
            <HStack spacing={2}>
              <Text fontSize="md" fontWeight="semibold" color={headingColor}>
                {localizeWinapp2Name(category.display_name, i18n.language)}
              </Text>
              <Badge
                size="sm"
                colorScheme={getRiskColor(category.risk_level)}
                variant="subtle"
                fontSize="xs"
              >
                {t(`storageClean.risk${category.risk_level}`)}
              </Badge>
            </HStack>
            <Text fontSize="xs" color={descColor}>
              {category.description}
            </Text>
            {hasContent && (
              <Button
                size="xs"
                data-corner="round"
                variant="ghost"
                color={primaryColor}
                mt={1}
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleExpand(category.display_name);
                }}
              >
                {isExpanded
                  ? t("storageClean.junkHideFiles")
                  : `${t("storageClean.junkViewFiles")} (${category.file_count})`}
              </Button>
            )}
          </VStack>
        </HStack>
        <VStack align="end" spacing={1}>
          <Badge
            size="sm"
            variant="subtle"
            fontSize="xs"
            bg={hasContent ? `${primaryColor}20` : undefined}
            color={hasContent ? primaryColor : undefined}
          >
            {formatSize(category.total_size)}
          </Badge>
          <Text fontSize="xs" color={pathColor}>
            {hasContent
              ? t("storageClean.junkFiles", { count: category.file_count })
              : "0 B"}
          </Text>
        </VStack>
      </Flex>

      {/* 仅展开时才挂载文件列表,避免大量 DOM 常驻导致勾选/切换卡顿 */}
      {isExpanded && (
        <Box maxH="320px" overflowY="auto" borderTop="1px solid" borderColor={dividerColor}>
          {visibleFiles.map((file, index) => (
            <Flex
              key={`${file.path}-${index}`}
              justify="space-between"
              align="center"
              bg={index % 2 === 0 ? rowBg : "transparent"}
              px={4}
              py={1.5}
            >
              <VStack align="start" spacing={0} minW={0} flex={1}>
                <Tooltip label={file.path}>
                  <Text fontSize="xs" color={headingColor} isTruncated w="100%">
                    {file.path}
                  </Text>
                </Tooltip>
                <Text fontSize="10px" color={pathColor}>
                  {file.original_path
                    ? `原位置: ${file.original_path}`
                    : formatTime(file.modified_time)}
                </Text>
              </VStack>
              <Text fontSize="xs" color={headingColor} ml={3} flexShrink={0}>
                {formatSize(file.size)}
              </Text>
            </Flex>
          ))}
          {hasMoreFiles && (
            <Button
              size="xs"
              data-corner="round"
              variant="ghost"
              color={primaryColor}
              w="full"
              onClick={() => setFileLimit((limit) => limit + PAGE_SIZE)}
            >
              {t("storageClean.junkLoadMore", {
                count: Math.min(sortedFiles.length - fileLimit, PAGE_SIZE),
              })}
            </Button>
          )}
        </Box>
      )}
    </LiquidGlassCard>
  );
});

// ============================================================================
// 大文件扫描结果表格(memo 化:删除/跳转操作时表格不重渲染,避免卡顿)
// ============================================================================

interface BigFilesTableProps {
  files: LargeFileEntry[];
  sortDesc: boolean;
  revealingPath: string | null;
  onReveal: (path: string) => void;
  onDelete: (file: LargeFileEntry) => void;
  headingColor: string;
  subTextColor: string;
  themeColorHex: string;
  themeColorRgba: (opacity: number) => string;
  sortMenu: React.ReactNode;
}

const BigFilesTable = memo(function BigFilesTable({
  files,
  sortDesc,
  revealingPath,
  onReveal,
  onDelete,
  headingColor,
  subTextColor,
  themeColorHex,
  themeColorRgba,
  sortMenu,
}: BigFilesTableProps) {
  const { t } = useTranslation();

  const sortedFiles = useMemo(() => {
    const arr = [...files];
    arr.sort((a, b) => (sortDesc ? b.size - a.size : a.size - b.size));
    return arr;
  }, [files, sortDesc]);

  return (
    <LiquidGlassCard overflow="hidden">
      <HStack justify="space-between" px={4} py={3}>
        <Text fontSize="sm" fontWeight="bold" color={headingColor}>
          {t("storageClean.bigResults")}
        </Text>
        <HStack spacing={2}>
          {sortMenu}
          <Badge
            variant="subtle"
            fontSize="xs"
            bg={themeColorRgba(0.15)}
            color={themeColorHex}
          >
            {t("storageClean.bigFound", { count: files.length })}
          </Badge>
        </HStack>
      </HStack>
      <Box maxH="480px" overflowY="auto">
        <Table size="sm" variant="simple">
          <Thead>
            <Tr>
              <Th>#</Th>
              <Th>{t("storageClean.bigPath")}</Th>
              <Th isNumeric>{t("storageClean.bigSize")}</Th>
              <Th>{t("storageClean.bigSource")}</Th>
              <Th>{t("storageClean.bigRisk")}</Th>
              <Th>{t("storageClean.bigAction")}</Th>
            </Tr>
          </Thead>
          <Tbody>
            {sortedFiles.map((file, index) => (
              <Tr key={file.path}>
                <Td fontSize="xs" color={subTextColor}>
                  {index + 1}
                </Td>
                <Td fontSize="xs" maxW="300px">
                  <Tooltip label={file.path}>
                    <Text isTruncated color={headingColor}>
                      {file.path}
                    </Text>
                  </Tooltip>
                </Td>
                <Td fontSize="xs" isNumeric fontWeight="semibold" color={headingColor}>
                  {formatSize(file.size)}
                </Td>
                <Td fontSize="xs" color={subTextColor}>
                  {file.source_label}
                </Td>
                <Td>
                  <Badge
                    size="sm"
                    colorScheme={getRiskColor(file.risk_level)}
                    variant="subtle"
                    fontSize="xs"
                  >
                    {t(`storageClean.risk${file.risk_level}`)}
                  </Badge>
                </Td>
                <Td>
                  <HStack spacing={1}>
                    <Tooltip label={t("storageClean.bigReveal")}>
                      <Button
                        size="xs"
                        data-corner="round"
                        variant="ghost"
                        p={1}
                        minW="auto"
                        color={themeColorHex}
                        isLoading={revealingPath === file.path}
                        onClick={() => onReveal(file.path)}
                      >
                        <FolderOpen size={14} />
                      </Button>
                    </Tooltip>
                    <Tooltip label={t("storageClean.bigDelete")}>
                      <Button
                        size="xs"
                        data-corner="round"
                        variant="ghost"
                        p={1}
                        minW="auto"
                        color="red.400"
                        _hover={{ bg: "red.50", color: "red.500" }}
                        _dark={{ _hover: { bg: "red.900", color: "red.300" } }}
                        onClick={() => onDelete(file)}
                      >
                        <Trash size={14} />
                      </Button>
                    </Tooltip>
                  </HStack>
                </Td>
              </Tr>
            ))}
          </Tbody>
        </Table>
      </Box>
    </LiquidGlassCard>
  );
});

// ============================================================================
// 主页面
// ============================================================================

export default function StorageCleanPage() {
  const cm = useColorValue();
  const { t } = useTranslation();
  const toast = useDynamicIsland("disk");
  const { config: themeConfig, getContrastTextColor } = useThemeColor();

  const adaptiveTitle = useAdaptiveTextColor();
  const headingColor = cm("gray.900", "#ffffff");
  const subTextColor = cm("gray.500", "#ffffff");

  const themeColorHex = themeConfig.primaryColor;
  const themeColorRgba = (opacity: number) => hexToRgba(themeColorHex, opacity);

  // 使用提示框改为跟随主题色
  const tipTitleColor = themeConfig.primaryColor;
  const tipTextColor = cm("gray.600", "rgba(200,200,200,0.85)");
  const selectBg = cm("#ffffff", "#1e2024");

  const [tabIndex, setTabIndex] = useState(0);

  // ---------- 按大小排序(三个页签共享,默认由大到小) ----------
  const [sortDesc, setSortDesc] = useState(true);

  // ---------- 快速清理 ----------
  const [scanResult, setScanResult] = useState<QuickScanResult | null>(null);
  const [isScanning, setIsScanning] = useState(false);
  const [isCleaning, setIsCleaning] = useState(false);
  const [selectedItems, setSelectedItems] = useState<Set<string>>(new Set());

  // ---------- 垃圾清理(深度清理) ----------
  const [junkResult, setJunkResult] = useState<JunkScanResult | null>(null);
  const [junkScanning, setJunkScanning] = useState(false);
  const [junkCleaning, setJunkCleaning] = useState(false);
  const [selectedCategories, setSelectedCategories] = useState<Set<string>>(new Set());
  const [expandedCategories, setExpandedCategories] = useState<Set<string>>(new Set());
  /** 最近一次深度清理的失败明细;目录改逐文件删除后失败数会变多,必须能查到原因 */
  const [junkFailures, setJunkFailures] = useState<{ path: string; reason: string }[]>([]);
  const [junkFailureDialogOpen, setJunkFailureDialogOpen] = useState(false);

  // ---------- AI 工具清理 ----------
  const [aiResult, setAiResult] = useState<AiToolScanResult | null>(null);
  const [aiScanning, setAiScanning] = useState(false);
  const [aiDeleting, setAiDeleting] = useState(false);
  /** 选中的缓存目录路径 */
  const [aiSelected, setAiSelected] = useState<Set<string>>(new Set());
  /** 当前展开的工具(手风琴:同时只展开一个) */
  const [aiExpandedTool, setAiExpandedTool] = useState<string | null>(null);
  const [aiConfirmOpen, setAiConfirmOpen] = useState(false);
  const [aiFailures, setAiFailures] = useState<AiCacheDeleteFailure[]>([]);
  /** 刚把可清理项删光了:与"从没扫到过"是两回事,文案要区分 */
  const [aiJustCleared, setAiJustCleared] = useState(false);
  /** 正在查看明细的缓存目录;null 表示弹窗关闭 */
  const [aiViewDir, setAiViewDir] = useState<{ path: string; name: string } | null>(null);

  // ---------- Winapp2 规则库(仿照图吧工具箱) ----------
  const [ruleInfo, setRuleInfo] = useState<Winapp2RuleInfo | null>(null);
  const [updatingRules, setUpdatingRules] = useState(false);
  const [ruleUpdateMsg, setRuleUpdateMsg] = useState("");

  // ---------- 大文件扫描 ----------
  const [drives, setDrives] = useState<string[]>([]);
  const [selectedDrive, setSelectedDrive] = useState("");
  const [bigScanning, setBigScanning] = useState(false);
  const [bigProgress, setBigProgress] = useState<LargeFileScanProgress | null>(null);
  const [bigResults, setBigResults] = useState<LargeFileEntry[]>([]);

  // 扫描去重:进行中的请求复用同一 Promise;自动扫描仅在首次挂载时触发一次,
  // 避免 StrictMode 双执行/依赖重建导致对后端重复发起全量扫描
  const scanInFlight = useRef<Promise<void> | null>(null);
  const autoScanDone = useRef(false);

  const doScan = useCallback(async () => {
    if (scanInFlight.current) return scanInFlight.current;
    const run = (async () => {
      setIsScanning(true);
      try {
        const result = await invoke<QuickScanResult>("scan_storage_items");
        setScanResult(result);
        const defaultSelected = new Set(
          result.items
            .filter((item) => item.exists && item.size_bytes > 0 && !item.requires_admin)
            .map((item) => item.id)
        );
        setSelectedItems(defaultSelected);
      } catch (error) {
        console.error("Failed to scan storage items:", error);
        toast({
          title: t("storageClean.scanError") || "扫描失败",
          description: String(error),
          status: "error",
          duration: 3000,
          isClosable: true,
        });
      }
      setIsScanning(false);
    })();
    scanInFlight.current = run;
    try {
      await run;
    } finally {
      scanInFlight.current = null;
    }
  }, [t, toast]);

  useEffect(() => {
    if (autoScanDone.current) return;
    autoScanDone.current = true;
    doScan();
  }, [doScan]);

  // 垃圾扫描同样做 in-flight 去重 + 自动只跑一次
  const junkScanInFlight = useRef<Promise<void> | null>(null);
  const autoJunkScanDone = useRef(false);

  const doJunkScan = useCallback(async () => {
    if (junkScanInFlight.current) return junkScanInFlight.current;
    const run = (async () => {
      setJunkScanning(true);
      try {
        const result = await invoke<JunkScanResult>("scan_junk_categories", {});
        setJunkResult(result);
        const defaultSelected = new Set(
          result.categories
            .filter(
              (category) =>
                (category.file_count > 0) && category.default_select
            )
            .map((category) => category.display_name)
        );
        setSelectedCategories(defaultSelected);
      } catch (error) {
        console.error("Failed to scan junk files:", error);
        toast({
          title: t("storageClean.scanError") || "扫描失败",
          description: String(error),
          status: "error",
          duration: 3000,
          isClosable: true,
        });
      }
      setJunkScanning(false);
    })();
    junkScanInFlight.current = run;
    try {
      await run;
    } finally {
      junkScanInFlight.current = null;
    }
  }, [t, toast]);

  // 进入页面自动扫描垃圾文件,无需手动点击
  useEffect(() => {
    if (autoJunkScanDone.current) return;
    autoJunkScanDone.current = true;
    doJunkScan();
  }, [doJunkScan]);

  // ---------- 稳定回调(memo 卡片依赖,避免每次渲染重建) ----------
  const handleToggleItem = useCallback((id: string) => {
    setSelectedItems((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }, []);

  const handleToggleJunkCategory = useCallback((name: string) => {
    setSelectedCategories((prev) => {
      const next = new Set(prev);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  }, []);

  const handleToggleJunkExpand = useCallback((name: string) => {
    setExpandedCategories((prev) => {
      const next = new Set(prev);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  }, []);

  const handleSelectAllQuick = useCallback(() => {
    if (scanResult) {
      const allIds = scanResult.items
        .filter((item) => item.exists && item.size_bytes > 0)
        .map((item) => item.id);
      setSelectedItems(new Set(allIds));
    }
  }, [scanResult]);

  const handleDeselectAllQuick = useCallback(() => {
    setSelectedItems(new Set());
  }, []);

  const handleJunkSelectAll = useCallback(() => {
    if (junkResult) {
      setSelectedCategories(
        new Set(junkResult.categories.filter((c) => c.file_count > 0).map((c) => c.display_name))
      );
    }
  }, [junkResult]);

  const handleJunkDeselectAll = useCallback(() => {
    setSelectedCategories(new Set());
  }, []);

  const handleClean = async () => {
    if (selectedItems.size === 0) {
      toast({
        title: t("storageClean.noItemSelected"),
        status: "warning",
        duration: 2000,
        isClosable: true,
      });
      return;
    }

    setIsCleaning(true);
    try {
      const result = await invoke<CleanResult>("clean_storage_items", {
        itemIds: Array.from(selectedItems),
      });

      if (result.success) {
        toast({
          title: t("storageClean.cleanSuccess", { size: formatSize(result.freed_bytes) }),
          description:
            result.skipped_files.length > 0
              ? t("storageClean.skippedFiles", { count: result.skipped_files.length })
              : undefined,
          status: "success",
          duration: 4000,
          isClosable: true,
        });
      } else {
        toast({
          title: t("storageClean.cleanError"),
          description: result.message,
          status: "error",
          duration: 3000,
          isClosable: true,
        });
      }
    } catch (error) {
      console.error("Failed to clean storage items:", error);
      toast({
        title: t("storageClean.cleanError"),
        description: String(error),
        status: "error",
        duration: 3000,
        isClosable: true,
      });
    }
    setIsCleaning(false);

    await doScan();
  };

  const handleJunkClean = async () => {
    if (!junkResult || selectedCategories.size === 0) {
      toast({
        title: t("storageClean.junkNoSelection"),
        status: "warning",
        duration: 2000,
        isClosable: true,
      });
      return;
    }

    const targets: DeleteJunkTarget[] = [];
    for (const category of junkResult.categories) {
      if (selectedCategories.has(category.display_name)) {
        for (const file of category.files) {
          targets.push({ path: file.path, size: file.size });
        }
      }
    }
    if (targets.length === 0) {
      toast({
        title: t("storageClean.junkNoSelection"),
        status: "warning",
        duration: 2000,
        isClosable: true,
      });
      return;
    }

    setJunkCleaning(true);
    try {
      const result = await invoke<JunkDeleteResult>("delete_junk_files", { targets });
      const parts: string[] = [];
      if (result.freed_size > 0) {
        parts.push(t("storageClean.junkCleanSuccess", { size: formatSize(result.freed_size) }));
      }
      if (result.reboot_pending_count > 0) {
        // 待重启删除的空间当下并没有释放,必须和已释放分开报,否则用户会以为清干净了
        parts.push(
          t("storageClean.junkRebootPending", {
            count: result.reboot_pending_count,
            size: formatSize(result.reboot_pending_size ?? 0),
          })
        );
      }
      toast({
        title: parts.join("，") || t("storageClean.cleanSuccess", { size: "0 B" }),
        description:
          result.failed_count > 0
            ? t("storageClean.junkCleanFailed", { count: result.failed_count })
            : undefined,
        status:
          result.failed_count > 0 || result.reboot_pending_count > 0 ? "warning" : "success",
        duration: 5000,
        isClosable: true,
      });
      // 失败明细存下来供弹窗展示:目录改逐文件删除后失败数会变多,
      // 只给一个计数用户无法判断"是没删掉还是没东西可删"。
      setJunkFailures(result.failed_files);
    } catch (error) {
      console.error("Failed to delete junk files:", error);
      toast({
        title: t("storageClean.cleanError"),
        description: String(error),
        status: "error",
        duration: 3000,
        isClosable: true,
      });
    }
    setJunkCleaning(false);

    await doJunkScan();
  };

  // ---------- AI 工具清理 ----------
  // 进入页面不自动扫描:快速/深度清理已在首屏自动跑,三个扫描并发会拖慢首屏。
  const aiScanInFlight = useRef<Promise<void> | null>(null);
  const aiCancelRef = useRef<HTMLButtonElement>(null);
  const junkFailureCloseRef = useRef<HTMLButtonElement>(null);

  /**
   * @param preserveCleared 删除后的自动重扫要保留"刚清空"标记,
   *   否则空结果会先闪一帧"没有发现可清理的缓存"再变成完成态。
   */
  const runAiScan = useCallback(
    async (preserveCleared: boolean) => {
      if (aiScanInFlight.current) return aiScanInFlight.current;
      const run = (async () => {
        if (!preserveCleared) setAiJustCleared(false);
        setAiScanning(true);
        try {
          const next = await invoke<AiToolScanResult>("scan_ai_tool_caches");
          setAiResult(next);
          // 重扫后旧勾选可能指向已不存在的目录,全部清掉最安全
          setAiSelected(new Set());
          setAiExpandedTool(null);
        } catch (error) {
          console.error("Failed to scan AI tool caches:", error);
          toast({
            title: t("storageClean.aiTools.scanError"),
            description: String(error),
            status: "error",
            duration: 3000,
            isClosable: true,
          });
        }
        setAiScanning(false);
      })();
      aiScanInFlight.current = run;
      try {
        await run;
      } finally {
        aiScanInFlight.current = null;
      }
    },
    [t, toast]
  );

  const handleAiScan = useCallback(() => {
    void runAiScan(false);
  }, [runAiScan]);

  const handleAiToggleExpand = useCallback((toolId: string) => {
    setAiExpandedTool((prev) => (prev === toolId ? null : toolId));
  }, []);

  const handleAiToggleEntry = useCallback((path: string) => {
    setAiSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }, []);

  const handleAiToggleGroup = useCallback((paths: string[]) => {
    setAiSelected((prev) => {
      const next = new Set(prev);
      const allSelected = paths.every((path) => next.has(path));
      paths.forEach((path) => (allSelected ? next.delete(path) : next.add(path)));
      return next;
    });
  }, []);

  const handleAiSelectAll = useCallback(() => {
    if (!aiResult) return;
    setAiSelected(
      new Set(aiResult.groups.flatMap((group) => group.entries.map((entry) => entry.path)))
    );
  }, [aiResult]);

  const handleAiDeselectAll = useCallback(() => {
    setAiSelected(new Set());
  }, []);

  const handleAiOpenFolder = useCallback(
    (path: string) => {
      // 复用大文件的"在资源管理器中定位":它对不存在的路径会打开父目录,正好适用
      invoke("reveal_large_file", { path }).catch((error) => {
        console.error("Failed to reveal AI cache folder:", error);
        toast({
          title: t("storageClean.bigRevealError"),
          description: String(error),
          status: "error",
          duration: 3000,
          isClosable: true,
        });
      });
    },
    [t, toast]
  );

  const aiSelectedSize = useMemo(() => {
    if (!aiResult) return 0;
    return aiResult.groups
      .flatMap((group) => group.entries)
      .filter((entry) => aiSelected.has(entry.path))
      .reduce((sum, entry) => sum + entry.size, 0);
  }, [aiResult, aiSelected]);

  const handleAiDelete = async () => {
    setAiConfirmOpen(false);
    if (aiSelected.size === 0) return;

    setAiDeleting(true);
    try {
      const result = await invoke<AiCacheDeleteResult>("delete_ai_tool_caches", {
        paths: Array.from(aiSelected),
      });
      setAiFailures(result.failed);

      // 三种结果分开报:工具开着时缓存文件被占用是常态,
      // 只报"已删除 N 个"会让人以为清干净了,实际占用一点没降。
      if (result.failed.length === 0) {
        toast({
          title: t("storageClean.aiTools.deletedTitle", { count: result.deleted }),
          description: t("storageClean.aiTools.deletedDesc"),
          status: "success",
          duration: 4000,
          isClosable: true,
        });
      } else if (result.deleted === 0) {
        toast({
          title: t("storageClean.aiTools.deleteFailed"),
          description: t("storageClean.aiTools.deleteFailedDesc"),
          status: "error",
          duration: 4000,
          isClosable: true,
        });
      } else {
        toast({
          title: t("storageClean.aiTools.deletePartialTitle", {
            success: result.deleted,
            failed: result.failed.length,
          }),
          description: t("storageClean.aiTools.deletePartialDesc"),
          status: "warning",
          duration: 5000,
          isClosable: true,
        });
      }

      // 标记要在重扫之前落下:删干净后列表为空,等重扫回来再置位会先闪一帧空状态
      if (result.deleted > 0) setAiJustCleared(true);
      await runAiScan(result.deleted > 0);
    } catch (error) {
      console.error("Failed to delete AI tool caches:", error);
      toast({
        title: t("storageClean.aiTools.deleteFailed"),
        description: String(error),
        status: "error",
        duration: 4000,
        isClosable: true,
      });
    }
    setAiDeleting(false);
  };

  // ---------- Winapp2 规则库更新逻辑(仿照图吧工具箱) ----------
  // 挂载时拉取当前规则库信息
  useEffect(() => {
    invoke<Winapp2RuleInfo>("get_winapp2_rule_info")
      .then(setRuleInfo)
      .catch((error) => console.error("Failed to get rule info:", error));
  }, []);

  // 监听规则库更新进度事件
  useEffect(() => {
    let unlisten: UnlistenFn | undefined;
    const setup = async () => {
      unlisten = await listen<{ message: string }>("winapp2-update:progress", (event) => {
        setRuleUpdateMsg(event.payload.message);
      });
    };
    setup();
    return () => {
      unlisten?.();
    };
  }, []);

  const handleUpdateRules = async () => {
    setUpdatingRules(true);
    setRuleUpdateMsg("");
    const oldVersion = ruleInfo?.version;
    try {
      const result = await invoke<Winapp2RuleInfo>("update_winapp2_rules");
      setRuleInfo(result);
      toast({
        title:
          result.version === oldVersion && !result.is_bundled
            ? t("storageClean.ruleDbLatest")
            : t("storageClean.ruleDbUpdated", { version: result.version || "--" }),
        status: "success",
        duration: 3000,
        isClosable: true,
      });
      await doJunkScan();
    } catch (error) {
      console.error("Failed to update rule database:", error);
      toast({
        title: t("storageClean.ruleDbUpdateFailed"),
        description: String(error),
        status: "error",
        duration: 4000,
        isClosable: true,
      });
    }
    setUpdatingRules(false);
    setRuleUpdateMsg("");
  };

  // ---------- 大文件扫描逻辑 ----------
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const result = await invoke<string[]>("get_drive_list");
        if (!cancelled) {
          setDrives(result);
          if (result.length > 0) setSelectedDrive(result[0]);
        }
      } catch (error) {
        console.error("Failed to get drive list:", error);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlistenProgress: UnlistenFn | undefined;
    let unlistenCancelled: UnlistenFn | undefined;

    const setup = async () => {
      const p = await listen<LargeFileScanProgress>("large-file-scan:progress", (event) => {
        if (!cancelled) setBigProgress(event.payload);
      });
      const c = await listen("large-file-scan:cancelled", () => {
        if (!cancelled) {
          setBigScanning(false);
          toast({
            title: t("storageClean.bigCancelTip"),
            status: "info",
            duration: 2000,
            isClosable: true,
          });
        }
      });
      if (cancelled) {
        p();
        c();
      } else {
        unlistenProgress = p;
        unlistenCancelled = c;
      }
    };
    setup();

    return () => {
      cancelled = true;
      unlistenProgress?.();
      unlistenCancelled?.();
    };
  }, [t, toast]);

  const handleBigScan = async () => {
    if (!selectedDrive) {
      toast({
        title: t("storageClean.bigDriveRequired"),
        status: "warning",
        duration: 2000,
        isClosable: true,
      });
      return;
    }
    setBigScanning(true);
    setBigProgress(null);
    setBigResults([]);
    try {
      const result = await invoke<LargeFileEntry[]>("scan_large_files", {
        driveLetter: selectedDrive,
      });
      setBigResults(result);
    } catch (error) {
      console.error("Failed to scan large files:", error);
      toast({
        title: t("storageClean.bigScanError"),
        description: String(error),
        status: "error",
        duration: 3000,
        isClosable: true,
      });
    }
    setBigScanning(false);
  };

  const handleBigCancel = async () => {
    try {
      await invoke("cancel_large_file_scan");
    } catch (error) {
      console.error("Failed to cancel large file scan:", error);
    }
  };

  // 大文件操作:跳转到文件位置
  const [revealingPath, setRevealingPath] = useState<string | null>(null);
  const handleRevealFile = useCallback(async (path: string) => {
    setRevealingPath(path);
    try {
      await invoke("reveal_large_file", { path });
    } catch (error) {
      console.error("Failed to reveal file:", error);
      toast({
        title: t("storageClean.bigRevealError"),
        description: String(error),
        status: "error",
        duration: 3000,
        isClosable: true,
      });
    }
    setRevealingPath(null);
  }, [t, toast]);

  // 大文件操作:强制删除(需弹窗确认)
  const [deleteTarget, setDeleteTarget] = useState<LargeFileEntry | null>(null);
  const [deleting, setDeleting] = useState(false);
  const cancelDeleteRef = useRef<HTMLButtonElement>(null);
  const handleDeleteFile = useCallback((file: LargeFileEntry) => {
    setDeleteTarget(file);
  }, []);
  const handleConfirmDelete = async () => {
    if (!deleteTarget) return;
    setDeleting(true);
    try {
      const result = await invoke<JunkDeleteResult>("delete_large_file", {
        paths: [deleteTarget.path],
      });
      if (result.freed_size > 0) {
        toast({
          title: t("storageClean.bigDeleteSuccess", {
            size: formatSize(result.freed_size),
          }),
          status: "success",
          duration: 3000,
          isClosable: true,
        });
      } else if (result.failed_count > 0) {
        toast({
          title: t("storageClean.bigDeleteFailed"),
          description:
            result.failed_files.map((f) => f.reason).join("; ") || String(result.failed_count),
          status: "error",
          duration: 4000,
          isClosable: true,
        });
      }
      // 从结果列表中移除已删除的文件
      setBigResults((prev) => prev.filter((f) => f.path !== deleteTarget.path));
    } catch (error) {
      console.error("Failed to delete file:", error);
      toast({
        title: t("storageClean.bigDeleteError"),
        description: String(error),
        status: "error",
        duration: 3000,
        isClosable: true,
      });
    }
    setDeleting(false);
    setDeleteTarget(null);
  };

  // 隐藏无内容(0B)的卡片:快速清理项 / 垃圾分类;并按选中方向按大小排序(默认由大到小)
  const quickItems = useMemo(() => {
    if (!scanResult) return [];
    return scanResult.items
      .filter((item) => item.exists && item.size_bytes > 0)
      .sort((a, b) => (sortDesc ? b.size_bytes - a.size_bytes : a.size_bytes - b.size_bytes));
  }, [scanResult, sortDesc]);

  const junkCategories = useMemo(() => {
    if (!junkResult) return [];
    return junkResult.categories
      .filter((c) => c.file_count > 0)
      .sort((a, b) => (sortDesc ? b.total_size - a.total_size : a.total_size - b.total_size));
  }, [junkResult, sortDesc]);

  const selectedSize = scanResult
    ? scanResult.items
        .filter((item) => selectedItems.has(item.id))
        .reduce((sum, item) => sum + item.size_bytes, 0)
    : 0;

  const junkSelectedSize = junkResult
    ? junkResult.categories
        .filter((c) => selectedCategories.has(c.display_name))
        .reduce((sum, c) => sum + c.total_size, 0)
    : 0;

  const content = (
    <VStack align="stretch" spacing={6} pt={8}>
      <HStack justifyContent="space-between" alignItems="center" w="full" position="relative">
        <PageBackButton />
        <Heading
          position="absolute"
          left="50%"
          transform="translateX(-50%)"
          size="lg"
          color={adaptiveTitle.text}
          textShadow={adaptiveTitle.shadow}
          fontWeight="700"
          whiteSpace="nowrap"
        >
          {t("storageClean.title")}
        </Heading>
        {/* 快速清理主操作按钮固定右上角,不再放在底部 */}
        {tabIndex === 0 && (
          <HStack spacing={2}>
            <LiquidGlassButton
              size="sm"
              leftIcon={isCleaning ? <Spinner size="sm" /> : <Trash2 size={15} />}
              onClick={handleClean}
              isLoading={isCleaning}
              loadingText={t("storageClean.cleaning")}
              disabled={isScanning || selectedItems.size === 0}
              bg={themeConfig.primaryColor}
              color={getContrastTextColor()}
              _hover={{ bg: themeConfig.primaryColor, filter: "brightness(0.9)" }}
              _active={{ bg: themeConfig.primaryColor, filter: "brightness(0.8)" }}
            >
              {t("storageClean.cleanButton")}
            </LiquidGlassButton>
            <Button
              size="sm"
              variant="outline"
              leftIcon={<RefreshCw size={15} />}
              onClick={doScan}
              isLoading={isScanning}
              borderColor={themeConfig.primaryColor}
              color={themeConfig.primaryColor}
            >
              {t("storageClean.scanButton")}
            </Button>
          </HStack>
        )}
        {/* 深度清理(垃圾清理)主操作按钮固定右上角,不再放在底部 */}
        {tabIndex === 1 && (
          <HStack spacing={2}>
            <LiquidGlassButton
              size="sm"
              leftIcon={junkCleaning ? <Spinner size="sm" /> : <Trash2 size={15} />}
              onClick={handleJunkClean}
              isLoading={junkCleaning}
              loadingText={t("storageClean.junkCleaning")}
              disabled={junkScanning || selectedCategories.size === 0}
              bg={themeConfig.primaryColor}
              color={getContrastTextColor()}
              _hover={{ bg: themeConfig.primaryColor, filter: "brightness(0.9)" }}
              _active={{ bg: themeConfig.primaryColor, filter: "brightness(0.8)" }}
            >
              {t("storageClean.junkCleanButton")}
            </LiquidGlassButton>
            <Button
              size="sm"
              variant="outline"
              leftIcon={<ScanSearch size={15} />}
              onClick={doJunkScan}
              isLoading={junkScanning}
              borderColor={themeConfig.primaryColor}
              color={themeConfig.primaryColor}
            >
              {t("storageClean.junkScanButton")}
            </Button>
          </HStack>
        )}
        {/* AI 工具清理主操作按钮同样固定右上角 */}
        {tabIndex === 2 && (
          <HStack spacing={2}>
            <LiquidGlassButton
              size="sm"
              leftIcon={aiDeleting ? <Spinner size="sm" /> : <Trash2 size={15} />}
              onClick={() => setAiConfirmOpen(true)}
              isLoading={aiDeleting}
              loadingText={t("storageClean.aiTools.deleting")}
              disabled={aiScanning || aiSelected.size === 0}
              bg={themeConfig.primaryColor}
              color={getContrastTextColor()}
              _hover={{ bg: themeConfig.primaryColor, filter: "brightness(0.9)" }}
              _active={{ bg: themeConfig.primaryColor, filter: "brightness(0.8)" }}
            >
              {t("storageClean.aiTools.delete")}
            </LiquidGlassButton>
            <Button
              size="sm"
              variant="outline"
              leftIcon={<RefreshCw size={15} />}
              onClick={handleAiScan}
              isLoading={aiScanning}
              borderColor={themeConfig.primaryColor}
              color={themeConfig.primaryColor}
            >
              {t("storageClean.aiTools.scan")}
            </Button>
          </HStack>
        )}
      </HStack>

      <IslandTabs index={tabIndex} onChange={setTabIndex} isLazy>
        <IslandTabList mb={4}>
          <IslandTab icon={<Zap size={15} />}>
            {t("storageClean.tabQuick")}
          </IslandTab>
          <IslandTab icon={<Trash2 size={15} />}>
            {t("storageClean.tabJunk")}
          </IslandTab>
          <IslandTab icon={<Bot size={15} />}>
            {t("storageClean.tabAiTools")}
          </IslandTab>
          <IslandTab icon={<FolderSearch size={15} />}>
            {t("storageClean.tabBigFiles")}
          </IslandTab>
        </IslandTabList>

        <TabPanels>
          {/* ================= 快速清理 ================= */}
          <TabPanel px={0} pt={0}>
            <VStack align="stretch" spacing={6}>
              {scanResult && (
                <LiquidGlassCard
                  p={4}>
                  <SimpleGrid columns={3} spacing={4}>
                    <VStack align="center">
                      <Icon as={HardDrive} color={themeConfig.primaryColor} boxSize={6} />
                      <Text fontSize="sm" color={subTextColor}>
                        {t("storageClean.cleanableSize")}
                      </Text>
                      <Text fontSize="lg" fontWeight="bold" color={headingColor}>
                        {formatSize(scanResult.default_selectable_size)}
                      </Text>
                      {/* 未提权时管理员项必然清理失败,不能混进"可清理"里,否则清完对不上 */}
                      {scanResult.total_size > scanResult.default_selectable_size && (
                        <Text fontSize="xs" color={subTextColor} textAlign="center">
                          {t("storageClean.adminSizeNote", {
                            size: formatSize(
                              scanResult.total_size - scanResult.default_selectable_size
                            ),
                          })}
                        </Text>
                      )}
                    </VStack>
                    <VStack align="center">
                      <Icon as={Folder} color={themeConfig.primaryColor} boxSize={6} />
                      <Text fontSize="sm" color={subTextColor}>
                        {t("storageClean.itemsFound")}
                      </Text>
                      <Text fontSize="lg" fontWeight="bold" color={headingColor}>
                        {scanResult.total_items}
                      </Text>
                    </VStack>
                    <VStack align="center">
                      <Icon as={Trash2} color={themeConfig.primaryColor} boxSize={6} />
                      <Text fontSize="sm" color={subTextColor}>
                        {t("storageClean.selectedSize")}
                      </Text>
                      <Text fontSize="lg" fontWeight="bold" color={headingColor}>
                        {formatSize(selectedSize)}
                      </Text>
                    </VStack>
                  </SimpleGrid>
                </LiquidGlassCard>
              )}

              <HStack spacing={2}>
                <Button
                  size="sm"
                  variant="outline"
                  onClick={handleSelectAllQuick}
                  borderColor={themeConfig.primaryColor}
                  color={themeConfig.primaryColor}
                >
                  {t("storageClean.selectAll")}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={handleDeselectAllQuick}
                  color={themeConfig.primaryColor}
                >
                  {t("storageClean.deselectAll")}
                </Button>
                <SizeSortMenu
                  desc={sortDesc}
                  onChange={setSortDesc}
                  primaryColor={themeConfig.primaryColor}
                />
              </HStack>

              {isScanning ? (
                <VStack py={8}>
                  <Spinner size="lg" color={themeColorHex} />
                  <Text color={subTextColor}>{t("storageClean.scanning")}</Text>
                </VStack>
              ) : quickItems.length > 0 ? (
                <SimpleGrid columns={{ base: 1, md: 2 }} spacing={3}>
                  {quickItems.map((item) => (
                    <CleanItemCard
                      key={item.id}
                      item={item}
                      isSelected={selectedItems.has(item.id)}
                      onToggleSelect={handleToggleItem}
                      primaryColor={themeConfig.primaryColor}
                    />
                  ))}
                </SimpleGrid>
              ) : (
                !isScanning && (
                  <VStack py={8} spacing={3}>
                    <Trash2 size={40} color={subTextColor} />
                    <Text color={subTextColor}>{t("storageClean.junkEmpty")}</Text>
                  </VStack>
                )
              )}
            </VStack>
          </TabPanel>

          {/* ================= 深度清理 ================= */}
          <TabPanel px={0} pt={0}>
            <VStack align="stretch" spacing={6}>
              {junkResult && (
                <LiquidGlassCard
                  p={4}>
                  <SimpleGrid columns={3} spacing={4}>
                    <VStack align="center">
                      <Icon as={Trash2} color={themeConfig.primaryColor} boxSize={6} />
                      <Text fontSize="sm" color={subTextColor}>
                        {t("storageClean.totalScanned")}
                      </Text>
                      <Text fontSize="lg" fontWeight="bold" color={headingColor}>
                        {formatSize(junkResult.total_size)}
                      </Text>
                    </VStack>
                    <VStack align="center">
                      <Icon as={File} color={themeConfig.primaryColor} boxSize={6} />
                      <Text fontSize="sm" color={subTextColor}>
                        {t("storageClean.junkFileTotal")}
                      </Text>
                      <Text fontSize="lg" fontWeight="bold" color={headingColor}>
                        {junkResult.total_file_count}
                      </Text>
                    </VStack>
                    <VStack align="center">
                      <Icon as={ShieldCheck} color={themeConfig.primaryColor} boxSize={6} />
                      <Text fontSize="sm" color={subTextColor}>
                        {t("storageClean.selectedSize")}
                      </Text>
                      <Text fontSize="lg" fontWeight="bold" color={headingColor}>
                        {formatSize(junkSelectedSize)}
                      </Text>
                    </VStack>
                  </SimpleGrid>
                </LiquidGlassCard>
              )}

              {/* 口径说明:去重剔除量 + 逻辑大小与磁盘占用的差异,都要让用户看得见 */}
              {junkResult && (
                <VStack align="stretch" spacing={1}>
                  {(junkResult.dedup_removed_bytes ?? 0) > 0 && (
                    <Text fontSize="xs" color={subTextColor}>
                      {t("storageClean.dedupNote", {
                        count:
                          (junkResult.dedup_removed_files ?? 0) +
                          (junkResult.dedup_removed_dirs ?? 0),
                        size: formatSize(junkResult.dedup_removed_bytes ?? 0),
                      })}
                    </Text>
                  )}
                  <Text fontSize="xs" color={subTextColor}>
                    {t("storageClean.sizeNote")}
                  </Text>
                  {junkFailures.length > 0 && (
                    <HStack spacing={2} pt={1}>
                      <Text fontSize="xs" color="orange.400">
                        {t("storageClean.junkCleanFailed", { count: junkFailures.length })}
                      </Text>
                      <Button
                        size="xs"
                        variant="link"
                        color={themeConfig.primaryColor}
                        onClick={() => setJunkFailureDialogOpen(true)}
                      >
                        {t("storageClean.junkFailedDetailButton")}
                      </Button>
                    </HStack>
                  )}
                </VStack>
              )}

              {/* 全选/取消全选 与 规则库更新 同行(规则库在右侧) */}
              <HStack justify="space-between" align="center" w="full" spacing={3} flexWrap="wrap">
                <HStack spacing={2}>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={handleJunkSelectAll}
                    borderColor={themeConfig.primaryColor}
                    color={themeConfig.primaryColor}
                  >
                    {t("storageClean.selectAll")}
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={handleJunkDeselectAll}
                    color={themeConfig.primaryColor}
                  >
                    {t("storageClean.deselectAll")}
                  </Button>
                  <SizeSortMenu
                    desc={sortDesc}
                    onChange={setSortDesc}
                    primaryColor={themeConfig.primaryColor}
                  />
                </HStack>
                <HStack spacing={2} align="center">
                  <Text fontSize="xs" color={subTextColor}>
                    {ruleInfo
                      ? t("storageClean.ruleDbInfo", {
                          version: ruleInfo.version || "--",
                          count: ruleInfo.entry_count,
                          source: ruleInfo.is_bundled
                            ? t("storageClean.ruleDbSourceBundled")
                            : t("storageClean.ruleDbSourceUpdated"),
                        })
                      : t("storageClean.ruleDbFetching")}
                  </Text>
                  <Button
                    size="sm"
                    leftIcon={updatingRules ? <Spinner size="sm" /> : <Download size={14} />}
                    onClick={handleUpdateRules}
                    isLoading={updatingRules}
                    loadingText={t("storageClean.ruleDbUpdating")}
                    isDisabled={!ruleInfo}
                    borderColor={themeConfig.primaryColor}
                    color={themeConfig.primaryColor}
                    variant="outline"
                  >
                    {t("storageClean.ruleDbUpdateButton")}
                  </Button>
                </HStack>
              </HStack>
              {ruleUpdateMsg && (
                <Text fontSize="10px" color={themeConfig.primaryColor} alignSelf="flex-end">
                  {ruleUpdateMsg}
                </Text>
              )}

              {junkScanning ? (
                <VStack py={8}>
                  <Spinner size="lg" color={themeColorHex} />
                  <Text color={subTextColor}>{t("storageClean.junkScanning")}</Text>
                </VStack>
              ) : junkCategories.length > 0 ? (
                <SimpleGrid columns={{ base: 1, md: 2 }} spacing={3}>
                  {junkCategories.map((category) => (
                    <JunkCategoryCard
                      key={category.display_name}
                      category={category}
                      isSelected={selectedCategories.has(category.display_name)}
                      isExpanded={expandedCategories.has(category.display_name)}
                      sortDesc={sortDesc}
                      onToggleSelect={handleToggleJunkCategory}
                      onToggleExpand={handleToggleJunkExpand}
                      primaryColor={themeConfig.primaryColor}
                    />
                  ))}
                </SimpleGrid>
              ) : (
                !junkScanning && (
                  <VStack py={8} spacing={3}>
                    <ScanSearch size={40} color={subTextColor} />
                    <Text color={subTextColor}>{t("storageClean.junkEmpty")}</Text>
                  </VStack>
                )
              )}
            </VStack>
          </TabPanel>

          {/* ================= AI 工具清理 ================= */}
          <TabPanel px={0} pt={0}>
            <AiToolCleanupPanel
              result={aiResult}
              scanning={aiScanning}
              selectedPaths={aiSelected}
              expandedTool={aiExpandedTool}
              failures={aiFailures}
              justCleared={aiJustCleared}
              primaryColor={themeConfig.primaryColor}
              onScan={handleAiScan}
              onToggleExpand={handleAiToggleExpand}
              onToggleEntry={handleAiToggleEntry}
              onToggleGroup={handleAiToggleGroup}
              onViewFiles={(entry: AiCacheEntry) =>
                setAiViewDir({ path: entry.path, name: entry.name })
              }
              onOpenFolder={handleAiOpenFolder}
              onSelectAll={handleAiSelectAll}
              onDeselectAll={handleAiDeselectAll}
            />
          </TabPanel>

          {/* ================= 大文件扫描 ================= */}
          <TabPanel px={0} pt={0}>
            <VStack align="stretch" spacing={6}>
              <LiquidGlassCard
                p={4}>
                {/* 磁盘选择 + 开始扫描 同一行,按钮紧贴选择框右侧 */}
                <HStack spacing={3} alignItems="end" flexWrap="wrap">
                  <VStack align="start" spacing={2}>
                    <Text fontSize="sm" color={subTextColor}>
                      {t("storageClean.bigDrive")}
                    </Text>
                    {/* 磁盘选择:ChakraUI Menu,带磁碟图标 + 单选对勾 + 主题色 */}
                    <Menu isLazy>
                      <MenuButton
                        as={Button}
                        size="sm"
                        w="150px"
                        leftIcon={<HardDrive size={15} color={themeColorHex} />}
                        rightIcon={<ChevronDown size={14} color={subTextColor} />}
                        isDisabled={bigScanning || drives.length === 0}
                        bg={selectBg}
                        border="1px solid"
                        borderColor={themeColorRgba(0.35)}
                        borderRadius="lg"
                        textAlign="left"
                        fontWeight="medium"
                        color={headingColor}
                        _hover={{ borderColor: themeColorHex, bg: themeColorRgba(0.08) }}
                        _active={{ bg: themeColorRgba(0.15) }}
                      >
                        {selectedDrive || "--"}
                      </MenuButton>
                      <Portal>
                        <MenuList
                          w="150px"
                          minW="150px"
                          bg={selectBg}
                          borderColor={themeColorRgba(0.3)}
                          maxH="260px"
                          overflowY="auto"
                          zIndex={9999}
                        >
                          <MenuOptionGroup
                            type="radio"
                            value={selectedDrive}
                            onChange={(value) => setSelectedDrive(value as string)}
                          >
                            {drives.map((drive) => (
                              <MenuItemOption
                                key={drive}
                                value={drive}
                                icon={<Check size={14} color={themeColorHex} />}
                                _selected={{ bg: themeColorRgba(0.12), color: themeColorHex, fontWeight: "600" }}
                                _hover={{ bg: themeColorRgba(0.08) }}
                                fontSize="sm"
                              >
                                {drive}
                              </MenuItemOption>
                            ))}
                          </MenuOptionGroup>
                        </MenuList>
                      </Portal>
                    </Menu>
                  </VStack>
                  <HStack spacing={2}>
                    <Button
                      size="sm"
                      leftIcon={bigScanning ? <Spinner size="sm" /> : <ScanSearch size={15} />}
                      onClick={handleBigScan}
                      disabled={bigScanning || !selectedDrive}
                      bg={themeConfig.primaryColor}
                      color={getContrastTextColor()}
                      _hover={{ bg: themeConfig.primaryColor, filter: "brightness(0.9)" }}
                      _active={{ bg: themeConfig.primaryColor, filter: "brightness(0.8)" }}
                    >
                      {bigScanning ? t("storageClean.bigScanning") : t("storageClean.bigScanButton")}
                    </Button>
                    {bigScanning && (
                      <Button
                        size="sm"
                        leftIcon={<XCircle size={15} />}
                        onClick={handleBigCancel}
                        variant="outline"
                        colorScheme="red"
                      >
                        {t("storageClean.bigCancelButton")}
                      </Button>
                    )}
                  </HStack>
                </HStack>

                {bigProgress && bigScanning && (
                  <VStack align="stretch" spacing={2} mt={4}>
                    <HStack justify="space-between">
                      <Text fontSize="xs" color={subTextColor} isTruncated>
                        {bigProgress.current_path}
                      </Text>
                      <Text fontSize="xs" color={subTextColor} flexShrink={0}>
                        {t("storageClean.bigScanned", { count: bigProgress.scanned_count })}
                      </Text>
                    </HStack>
                    <Progress
                      size="xs"
                      value={bigProgress.found_count > 0 ? 100 : 35}
                      isIndeterminate={bigProgress.found_count === 0}
                      sx={{ "& > div": { bg: themeColorHex } }}
                      bg={themeColorRgba(0.15)}
                    />
                    <Text fontSize="xs" color={subTextColor}>
                      {t("storageClean.bigFound", { count: bigProgress.found_count })}
                    </Text>
                  </VStack>
                )}
              </LiquidGlassCard>

              {bigResults.length > 0 ? (
                <BigFilesTable
                  files={bigResults}
                  sortDesc={sortDesc}
                  revealingPath={revealingPath}
                  onReveal={handleRevealFile}
                  onDelete={handleDeleteFile}
                  headingColor={headingColor}
                  subTextColor={subTextColor}
                  themeColorHex={themeColorHex}
                  themeColorRgba={themeColorRgba}
                  sortMenu={
                    <SizeSortMenu
                      desc={sortDesc}
                      onChange={setSortDesc}
                      primaryColor={themeColorHex}
                    />
                  }
                />
              ) : (
                !bigScanning && (
                  <VStack py={8} spacing={3}>
                    <FolderSearch size={40} color={subTextColor} />
                    <Text color={subTextColor}>{t("storageClean.bigEmpty")}</Text>
                  </VStack>
                )
              )}
            </VStack>
          </TabPanel>
        </TabPanels>
      </IslandTabs>

      {/* 大文件强制删除确认弹窗 */}
      <AlertDialog
        isOpen={!!deleteTarget}
        onClose={() => {
          if (!deleting) setDeleteTarget(null);
        }}
        leastDestructiveRef={cancelDeleteRef}
        isCentered
      >
        <AlertDialogOverlay />
        <AlertDialogContent bg={selectBg} borderColor={themeColorRgba(0.3)}>
          <AlertDialogHeader fontSize="md" fontWeight="bold" color={headingColor}>
            {t("storageClean.bigDeleteConfirmTitle")}
          </AlertDialogHeader>
          <AlertDialogBody>
            <VStack align="start" spacing={2}>
              <Text fontSize="sm" color={subTextColor}>
                {t("storageClean.bigDeleteConfirmDesc")}
              </Text>
              {deleteTarget && (
                <Box
                  w="full"
                  p={2}
                  borderRadius="md"
                  bg={themeColorRgba(0.08)}
                  border="1px solid"
                  borderColor={themeColorRgba(0.25)}
                >
                  <Text fontSize="xs" color={headingColor} wordBreak="break-all">
                    {deleteTarget.path}
                  </Text>
                  <Text fontSize="xs" color={themeColorHex} mt={1} fontWeight="600">
                    {formatSize(deleteTarget.size)}
                  </Text>
                </Box>
              )}
              <Text fontSize="xs" color="red.400" fontWeight="500">
                {t("storageClean.bigDeleteConfirmWarn")}
              </Text>
            </VStack>
          </AlertDialogBody>
          <AlertDialogFooter>
            <Button
              ref={cancelDeleteRef}
              size="sm"
              onClick={() => setDeleteTarget(null)}
              disabled={deleting}
              color={subTextColor}
            >
              {t("common.cancel")}
            </Button>
            <Button
              size="sm"
              ml={3}
              leftIcon={deleting ? <Spinner size="sm" /> : <Trash size={14} />}
              onClick={handleConfirmDelete}
              isLoading={deleting}
              loadingText={t("storageClean.bigDeleting")}
              bg="red.500"
              color="#fff"
              _hover={{ bg: "red.600" }}
              _active={{ bg: "red.700" }}
            >
              {t("storageClean.bigDeleteConfirmButton")}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      {/* AI 工具缓存删除确认:删目录不可逆,必须让用户看到删的是哪些再确认 */}
      <AlertDialog
        isOpen={aiConfirmOpen}
        onClose={() => {
          if (!aiDeleting) setAiConfirmOpen(false);
        }}
        leastDestructiveRef={aiCancelRef}
        isCentered
      >
        <AlertDialogOverlay />
        <AlertDialogContent bg={selectBg} borderColor={themeColorRgba(0.3)}>
          <AlertDialogHeader fontSize="md" fontWeight="bold" color={headingColor}>
            {t("storageClean.aiTools.confirmTitle", { count: aiSelected.size })}
          </AlertDialogHeader>
          <AlertDialogBody>
            <VStack align="start" spacing={2}>
              <Text fontSize="sm" color={subTextColor}>
                {t("storageClean.aiTools.confirmDesc", { size: formatSize(aiSelectedSize) })}
              </Text>
              <Text fontSize="xs" color="red.400" fontWeight="500">
                {t("storageClean.aiTools.confirmWarning")}
              </Text>
            </VStack>
          </AlertDialogBody>
          <AlertDialogFooter>
            <Button
              ref={aiCancelRef}
              size="sm"
              onClick={() => setAiConfirmOpen(false)}
              disabled={aiDeleting}
              color={subTextColor}
            >
              {t("common.cancel")}
            </Button>
            <Button
              size="sm"
              ml={3}
              leftIcon={aiDeleting ? <Spinner size="sm" /> : <Trash2 size={14} />}
              onClick={handleAiDelete}
              isLoading={aiDeleting}
              loadingText={t("storageClean.aiTools.deleting")}
              bg="red.500"
              color="#fff"
              _hover={{ bg: "red.600" }}
              _active={{ bg: "red.700" }}
            >
              {t("storageClean.aiTools.delete")}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      {/* 深度清理失败明细:目录改逐文件删除后失败数会变多,只给计数无法判断原因 */}
      <AlertDialog
        isOpen={junkFailureDialogOpen}
        onClose={() => setJunkFailureDialogOpen(false)}
        leastDestructiveRef={junkFailureCloseRef}
        isCentered
        scrollBehavior="inside"
      >
        <AlertDialogOverlay />
        <AlertDialogContent bg={selectBg} borderColor={themeColorRgba(0.3)} maxW="40rem">
          <AlertDialogHeader fontSize="md" fontWeight="bold" color={headingColor}>
            {t("storageClean.junkFailedDetailTitle", { count: junkFailures.length })}
          </AlertDialogHeader>
          <AlertDialogBody>
            <VStack align="stretch" spacing={2} maxH="24em" overflowY="auto">
              {/* 失败条目可能上万,只渲染前 200 条,剩下的用计数说明,不静默丢弃 */}
              {junkFailures.slice(0, JUNK_FAILURE_DISPLAY_LIMIT).map((failure) => (
                <Box key={failure.path}>
                  <Text fontSize="xs" color={headingColor} wordBreak="break-all">
                    {failure.path}
                  </Text>
                  <Text fontSize="xs" color={subTextColor}>
                    {failure.reason}
                  </Text>
                </Box>
              ))}
              {junkFailures.length > JUNK_FAILURE_DISPLAY_LIMIT && (
                <Text fontSize="xs" color="orange.400">
                  {t("storageClean.junkFailedMore", { count: JUNK_FAILURE_DISPLAY_LIMIT })}
                </Text>
              )}
            </VStack>
          </AlertDialogBody>
          <AlertDialogFooter>
            <Button ref={junkFailureCloseRef} size="sm" onClick={() => setJunkFailureDialogOpen(false)}>
              {t("storageClean.aiTools.close")}
            </Button>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <AiCacheFileModal
        isOpen={aiViewDir !== null}
        dirPath={aiViewDir?.path ?? null}
        dirName={aiViewDir?.name ?? ""}
        onClose={() => setAiViewDir(null)}
      />

      <LiquidGlassCard p={5}>
        <HStack mb={3}>
          <Text fontSize="sm" fontWeight="bold" color={tipTitleColor}>
            {t("storageClean.tip.title")}
          </Text>
        </HStack>
        <VStack align="start" spacing={2} pl={1}>
          <Text fontSize="xs" color={tipTextColor} lineHeight="tall">
            {t("storageClean.tip.description")}
          </Text>
          <Text fontSize="xs" color={tipTextColor} lineHeight="tall">
            {t("storageClean.tip.note1")}
          </Text>
          <Text fontSize="xs" color={tipTextColor} lineHeight="tall">
            {t("storageClean.tip.note2")}
          </Text>
        </VStack>
      </LiquidGlassCard>
    </VStack>
  );

  return content;
}
