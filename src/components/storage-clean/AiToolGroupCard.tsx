/**
 * AI 工具分组卡片(手风琴:同时只展开一个工具)。
 *
 * 展开后是缓存目录列表,逐项勾选。缓存目录旁边就是登录凭据、会话历史和运行时,
 * 用户必须看到"删的是哪个工具的哪个目录"再确认,所以不做一键全清。
 */
import {
  Box,
  Checkbox,
  Flex,
  HStack,
  Text,
} from "@chakra-ui/react";
import { memo } from "react";
import { useTranslation } from "react-i18next";
import { AnimatePresence, motion } from "framer-motion";
import { ChevronRight, FolderOpen, HardDrive } from "lucide-react";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { formatSize } from "@/lib/format-size";
import { useColorValue } from "@/hooks/use-color-value";
import type { AiCacheEntry, AiToolGroup } from "@/types/aiToolCleanup";

/**
 * 主题色复选框样式。分组级与条目级共用,避免两处规则各写一遍后漂移。
 *
 * 三个坑:
 * - Chakra 默认的 `_checked._hover` 展开成 `.chakra-checkbox__control[data-checked]:hover`,
 *   比只写 `[data-checked]` 多一个伪类,特异性更高。不显式覆盖的话鼠标放上去会被
 *   默认蓝色盖掉,所以 hover 变体要带上 `&.chakra-checkbox` 再加一级特异性。
 * - 半选态走 `[data-indeterminate]`,默认主题同样没覆盖,必须单独写。
 * - 根 label 默认 `vertical-align: top`,放在行盒里会贴顶,这里显式改居中。
 */
function themedCheckboxSx(primaryColor: string, isActive: boolean) {
  return {
    display: "inline-flex",
    alignItems: "center",
    verticalAlign: "middle",
    "& .chakra-checkbox__control": {
      display: "inline-flex",
      alignItems: "center",
      justifyContent: "center",
      lineHeight: 0,
      borderColor: isActive ? primaryColor : undefined,
      "&:hover": { borderColor: primaryColor },
    },
    "& .chakra-checkbox__icon": {
      display: "flex",
      alignItems: "center",
      justifyContent: "center",
      lineHeight: 0,
    },
    "&.chakra-checkbox .chakra-checkbox__control[data-checked], &.chakra-checkbox .chakra-checkbox__control[data-indeterminate]":
      {
        bg: primaryColor,
        borderColor: primaryColor,
        color: "white",
      },
    "&.chakra-checkbox .chakra-checkbox__control[data-checked]:hover, &.chakra-checkbox .chakra-checkbox__control[data-indeterminate]:hover":
      {
        bg: primaryColor,
        borderColor: primaryColor,
      },
  };
}

interface AiToolGroupCardProps {
  group: AiToolGroup;
  isExpanded: boolean;
  selectedPaths: Set<string>;
  onToggleExpand: (toolId: string) => void;
  onToggleEntry: (path: string) => void;
  onToggleGroup: (paths: string[]) => void;
  onViewFiles: (entry: AiCacheEntry) => void;
  onOpenFolder: (path: string) => void;
  primaryColor: string;
}

const AiToolGroupCard = memo(function AiToolGroupCard({
  group,
  isExpanded,
  selectedPaths,
  onToggleExpand,
  onToggleEntry,
  onToggleGroup,
  onViewFiles,
  onOpenFolder,
  primaryColor,
}: AiToolGroupCardProps) {
  const { t } = useTranslation();
  const cm = useColorValue();
  const headingColor = cm("gray.800", "#ffffff");
  const subTextColor = cm("gray.500", "#ffffff");
  const pathColor = cm("gray.400", "#888888");
  const rowHoverBg = cm("gray.50", "whiteAlpha.100");

  const paths = group.entries.map((entry) => entry.path);
  const selectedInGroup = paths.filter((path) => selectedPaths.has(path)).length;
  const allSelected = paths.length > 0 && selectedInGroup === paths.length;
  const partiallySelected = selectedInGroup > 0 && !allSelected;

  return (
    <LiquidGlassCard
      p={0}
      overflow="hidden"
      transition="all 0.2s ease"
      {...(selectedInGroup > 0 ? { borderColor: primaryColor } : {})}
    >
      <Flex
        align="center"
        gap={3}
        px={4}
        py={3}
        cursor="pointer"
        onClick={() => onToggleExpand(group.toolId)}
        _hover={{ bg: rowHoverBg }}
        transition="background 0.15s ease"
      >
        <Box
          color={subTextColor}
          display="flex"
          alignItems="center"
          justifyContent="center"
          transform={isExpanded ? "rotate(90deg)" : "rotate(0deg)"}
          transition="transform 0.25s cubic-bezier(0.4, 0, 0.2, 1)"
        >
          <ChevronRight size={16} />
        </Box>
        {/* 冒泡拦截必须留在外层:Checkbox 的 getRootProps 会用内部 onClick 覆盖透传的
            onClick,挂在 Checkbox 上等于没挂。外层用 flex 容器而不是普通块级 Box ——
            普通块级容器里 label 的 vertical-align: top 会生效,复选框贴顶看起来没居中 */}
        <Flex align="center" onClick={(event) => event.stopPropagation()}>
          <Checkbox
            isChecked={allSelected}
            isIndeterminate={partiallySelected}
            onChange={() => onToggleGroup(paths)}
            sx={themedCheckboxSx(primaryColor, selectedInGroup > 0)}
          />
        </Flex>
        <Box
          w={9}
          h={9}
          borderRadius="lg"
          bg={`${primaryColor}20`}
          display="flex"
          alignItems="center"
          justifyContent="center"
          color={primaryColor}
          flexShrink={0}
        >
          <HardDrive size={18} />
        </Box>
        <Box minW={0} flex={1}>
          <Text fontSize="md" fontWeight="semibold" color={headingColor} isTruncated>
            {group.toolName}
          </Text>
          <Text fontSize="xs" color={subTextColor}>
            {t("storageClean.aiTools.summary", {
              dirs: group.entries.length,
              files: group.fileCount,
            })}
          </Text>
        </Box>
        <Text fontSize="md" fontWeight="bold" color={headingColor} flexShrink={0}>
          {formatSize(group.totalSize)}
        </Text>
      </Flex>

      <AnimatePresence initial={false}>
        {isExpanded && (
          <motion.div
            key="ai-tool-entries"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ duration: 0.25, ease: [0.4, 0, 0.2, 1] }}
            style={{ overflow: "hidden" }}
          >
            <Box
              px={4}
              py={2}
              borderTop="1px solid"
              borderColor={cm("gray.100", "whiteAlpha.200")}
              maxH="18em"
              overflowY="auto"
            >
              {group.entries.map((entry) => {
                const checked = selectedPaths.has(entry.path);
                return (
                  <Flex
                    key={entry.path}
                    align="center"
                    gap={3}
                    py={1.5}
                    cursor="pointer"
                    onClick={() => onToggleEntry(entry.path)}
                    _hover={{ bg: rowHoverBg }}
                    borderRadius="md"
                    transition="background 0.15s ease"
                  >
                    <Flex align="center" onClick={(event) => event.stopPropagation()}>
                      <Checkbox
                        isChecked={checked}
                        onChange={() => onToggleEntry(entry.path)}
                        sx={themedCheckboxSx(primaryColor, checked)}
                      />
                    </Flex>
                    <Text
                      fontSize="xs"
                      fontWeight="medium"
                      color={headingColor}
                      w="9rem"
                      flexShrink={0}
                      isTruncated
                    >
                      {entry.name}
                    </Text>
                    <Text
                      fontSize="xs"
                      color={pathColor}
                      flex={1}
                      minW={0}
                      isTruncated
                      title={entry.path}
                    >
                      {entry.path}
                    </Text>
                    <Text fontSize="xs" color={subTextColor} w="5rem" textAlign="right" flexShrink={0}>
                      {formatSize(entry.size)}
                    </Text>
                    <HStack spacing={1} flexShrink={0} onClick={(event) => event.stopPropagation()}>
                      <Box
                        as="button"
                        p={1}
                        borderRadius="md"
                        color={subTextColor}
                        _hover={{ bg: rowHoverBg, color: primaryColor }}
                        title={t("storageClean.aiTools.openFolder")}
                        onClick={() => onOpenFolder(entry.path)}
                      >
                        <FolderOpen size={14} />
                      </Box>
                      <Box
                        as="button"
                        px={1}
                        fontSize="xs"
                        color={primaryColor}
                        _hover={{ textDecoration: "underline" }}
                        onClick={() => onViewFiles(entry)}
                      >
                        {t("storageClean.aiTools.viewAll")}
                      </Box>
                    </HStack>
                  </Flex>
                );
              })}
            </Box>
          </motion.div>
        )}
      </AnimatePresence>
    </LiquidGlassCard>
  );
});

export default AiToolGroupCard;
