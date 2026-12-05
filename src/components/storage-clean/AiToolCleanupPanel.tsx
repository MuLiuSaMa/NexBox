/**
 * AI 工具清理 Tab 的内容区。
 *
 * 状态与命令调用留在页面里(右上角按钮按页签条件渲染),这里只负责展示与交互。
 */
import {
  Box,
  Button,
  HStack,
  Icon,
  SimpleGrid,
  Spinner,
  Text,
  VStack,
} from "@chakra-ui/react";
import { useTranslation } from "react-i18next";
import { Bot, Check, HardDrive, RefreshCw, ShieldCheck } from "lucide-react";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import AiToolGroupCard from "@/components/storage-clean/AiToolGroupCard";
import { formatSize } from "@/lib/format-size";
import { useColorValue } from "@/hooks/use-color-value";
import type {
  AiCacheDeleteFailure,
  AiCacheEntry,
  AiToolScanResult,
} from "@/types/aiToolCleanup";

interface AiToolCleanupPanelProps {
  result: AiToolScanResult | null;
  scanning: boolean;
  selectedPaths: Set<string>;
  expandedTool: string | null;
  failures: AiCacheDeleteFailure[];
  justCleared: boolean;
  primaryColor: string;
  onScan: () => void;
  onToggleExpand: (toolId: string) => void;
  onToggleEntry: (path: string) => void;
  onToggleGroup: (paths: string[]) => void;
  onViewFiles: (entry: AiCacheEntry) => void;
  onOpenFolder: (path: string) => void;
  onSelectAll: () => void;
  onDeselectAll: () => void;
}

export default function AiToolCleanupPanel({
  result,
  scanning,
  selectedPaths,
  expandedTool,
  failures,
  justCleared,
  primaryColor,
  onScan,
  onToggleExpand,
  onToggleEntry,
  onToggleGroup,
  onViewFiles,
  onOpenFolder,
  onSelectAll,
  onDeselectAll,
}: AiToolCleanupPanelProps) {
  const { t } = useTranslation();
  const cm = useColorValue();
  const headingColor = cm("gray.800", "#ffffff");
  const subTextColor = cm("gray.500", "#ffffff");
  const pathColor = cm("gray.400", "#888888");

  const allPaths = result
    ? result.groups.flatMap((group) => group.entries.map((entry) => entry.path))
    : [];
  const selectedSize = result
    ? result.groups
        .flatMap((group) => group.entries)
        .filter((entry) => selectedPaths.has(entry.path))
        .reduce((sum, entry) => sum + entry.size, 0)
    : 0;

  if (scanning) {
    return (
      <VStack py={10} spacing={3}>
        <Spinner size="lg" color={primaryColor} />
        <Text color={subTextColor}>{t("storageClean.aiTools.scanning")}</Text>
        <Text fontSize="xs" color={subTextColor}>
          {t("storageClean.aiTools.scanningDesc")}
        </Text>
      </VStack>
    );
  }

  if (!result) {
    return (
      <VStack py={10} spacing={4}>
        <Bot size={40} color={subTextColor} />
        <Text fontWeight="semibold" color={headingColor}>
          {t("storageClean.aiTools.idleTitle")}
        </Text>
        <Text fontSize="sm" color={subTextColor} textAlign="center" maxW="32rem">
          {t("storageClean.aiTools.idleDesc")}
        </Text>
        <Button
          size="sm"
          leftIcon={<RefreshCw size={15} />}
          onClick={onScan}
          bg={primaryColor}
          color="white"
          _hover={{ filter: "brightness(0.9)" }}
        >
          {t("storageClean.aiTools.scan")}
        </Button>
      </VStack>
    );
  }

  if (result.groups.length === 0) {
    return (
      <VStack py={10} spacing={4}>
        {justCleared ? (
          <Check size={40} color={primaryColor} />
        ) : (
          <Bot size={40} color={subTextColor} />
        )}
        <Text fontWeight="semibold" color={headingColor}>
          {justCleared
            ? t("storageClean.aiTools.clearedTitle")
            : t("storageClean.aiTools.emptyTitle")}
        </Text>
        {!justCleared && (
          <Text fontSize="sm" color={subTextColor} textAlign="center" maxW="32rem">
            {t("storageClean.aiTools.emptyDesc")}
          </Text>
        )}
        <Button size="sm" variant="ghost" color={primaryColor} onClick={onScan}>
          {t("storageClean.aiTools.rescan")}
        </Button>
      </VStack>
    );
  }

  return (
    <VStack align="stretch" spacing={6}>
      <LiquidGlassCard p={4}>
        <SimpleGrid columns={3} spacing={4}>
          <VStack align="center">
            <Icon as={HardDrive} color={primaryColor} boxSize={6} />
            <Text fontSize="sm" color={subTextColor}>
              {t("storageClean.totalScanned")}
            </Text>
            <Text fontSize="lg" fontWeight="bold" color={headingColor}>
              {formatSize(result.totalSize)}
            </Text>
          </VStack>
          <VStack align="center">
            <Icon as={Bot} color={primaryColor} boxSize={6} />
            <Text fontSize="sm" color={subTextColor}>
              {t("storageClean.aiTools.toolsFound")}
            </Text>
            <Text fontSize="lg" fontWeight="bold" color={headingColor}>
              {result.groups.length}
            </Text>
          </VStack>
          <VStack align="center">
            <Icon as={ShieldCheck} color={primaryColor} boxSize={6} />
            <Text fontSize="sm" color={subTextColor}>
              {t("storageClean.selectedSize")}
            </Text>
            <Text fontSize="lg" fontWeight="bold" color={headingColor}>
              {formatSize(selectedSize)}
            </Text>
          </VStack>
        </SimpleGrid>
      </LiquidGlassCard>

      <HStack spacing={2}>
        <Button size="sm" variant="outline" onClick={onSelectAll} borderColor={primaryColor} color={primaryColor}>
          {t("storageClean.selectAll")}
        </Button>
        <Button size="sm" variant="ghost" onClick={onDeselectAll} color={primaryColor}>
          {t("storageClean.deselectAll")}
        </Button>
        <Text fontSize="xs" color={subTextColor} ml="auto">
          {t("storageClean.aiTools.selectedCount", {
            count: selectedPaths.size,
            total: allPaths.length,
          })}
        </Text>
      </HStack>

      <VStack align="stretch" spacing={3}>
        {result.groups.map((group) => (
          <AiToolGroupCard
            key={group.toolId}
            group={group}
            isExpanded={expandedTool === group.toolId}
            selectedPaths={selectedPaths}
            onToggleExpand={onToggleExpand}
            onToggleEntry={onToggleEntry}
            onToggleGroup={onToggleGroup}
            onViewFiles={onViewFiles}
            onOpenFolder={onOpenFolder}
            primaryColor={primaryColor}
          />
        ))}
      </VStack>

      {/* 失败明细必须展示:工具开着时缓存被占用是常态,只报"已删除 N 个"会让人以为清干净了 */}
      {failures.length > 0 && (
        <LiquidGlassCard p={4}>
          <Text fontSize="sm" fontWeight="semibold" color="orange.400" mb={2}>
            {t("storageClean.aiTools.failedListTitle", { count: failures.length })}
          </Text>
          <VStack align="stretch" spacing={2} maxH="16em" overflowY="auto">
            {failures.map((failure) => (
              <Box key={failure.path}>
                <Text fontSize="xs" color={headingColor} wordBreak="break-all">
                  {failure.path}
                </Text>
                <Text fontSize="xs" color={pathColor}>
                  {failure.reason}
                </Text>
              </Box>
            ))}
          </VStack>
        </LiquidGlassCard>
      )}

      <Text fontSize="xs" color={subTextColor} lineHeight="tall">
        {t("storageClean.aiTools.scopeNote")}
      </Text>
    </VStack>
  );
}
