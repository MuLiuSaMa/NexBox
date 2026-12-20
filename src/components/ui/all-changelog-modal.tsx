import { useCallback, useEffect, useRef, useState } from "react";
import {
  Badge,
  Box,
  Flex,
  HStack,
  Modal,
  ModalBody,
  ModalCloseButton,
  ModalContent,
  ModalHeader,
  Spinner,
  Text,
  VStack,
} from "@chakra-ui/react";
import { useTranslation } from "react-i18next";
import {
  LuClock,
  LuHistory,
  LuInfo,
  LuPencil,
  LuPlus,
  LuRefreshCw,
  LuTrendingUp,
  LuWrench,
} from "react-icons/lu";
import type { IconType } from "react-icons";
import { GlassModalOverlay } from "@/components/special/glass-modal";
import { LiquidGlassButton } from "@/components/special/liquid-glass-button";
import { useColorValue } from "@/hooks/use-color-value";
import { useThemeColor } from "@/contexts/theme-color-context";
import {
  buildChangelogReleases,
  formatReleaseDate,
  type ChangelogCategory,
  type ChangelogSection,
  type ParsedRelease,
} from "@/lib/changelog";
import { fetchAllReleases } from "@/lib/update-checker";

interface AllChangelogModalProps {
  isOpen: boolean;
  onClose: () => void;
}

const CATEGORY_META: Record<
  ChangelogCategory,
  { icon: IconType; color: string; labelKey: string }
> = {
  added: {
    icon: LuPlus,
    color: "#22c55e",
    labelKey: "settings.aboutSettings.changelogModal.categories.added",
  },
  fixed: {
    icon: LuWrench,
    color: "#ef4444",
    labelKey: "settings.aboutSettings.changelogModal.categories.fixed",
  },
  improved: {
    icon: LuTrendingUp,
    color: "#3b82f6",
    labelKey: "settings.aboutSettings.changelogModal.categories.improved",
  },
  changed: {
    icon: LuPencil,
    color: "#f59e0b",
    labelKey: "settings.aboutSettings.changelogModal.categories.changed",
  },
  other: {
    icon: LuInfo,
    color: "#8b5cf6",
    labelKey: "settings.aboutSettings.changelogModal.categories.other",
  },
};

const scrollbarSx = (color: string) => ({
  scrollbarGutter: "stable" as const,
  "&::-webkit-scrollbar": { width: "5px" },
  "&::-webkit-scrollbar-track": { background: "transparent" },
  "&::-webkit-scrollbar-thumb": {
    background: `${color}66`,
    borderRadius: "999px",
  },
  "&::-webkit-scrollbar-thumb:hover": { background: color },
});

function ChangelogSectionCard({ section }: { section: ChangelogSection }) {
  const cm = useColorValue();
  const { t } = useTranslation();
  const meta = CATEGORY_META[section.category];
  const Icon = meta.icon;
  const borderColor = cm("gray.200", "#2b2b2b");
  const labelColor = cm("gray.700", "#f3f4f6");
  const cardBg = cm("gray.50", "#1b1b1b");

  return (
    <Box
      borderRadius="2xl"
      border="1px solid"
      borderColor={borderColor}
      bg={cardBg}
      overflow="hidden"
    >
      <HStack
        px={4}
        py={2.5}
        spacing={2}
        borderBottom="1px solid"
        borderColor={borderColor}
        bg={`${meta.color}0d`}
      >
        <Box
          w="24px"
          h="24px"
          borderRadius="md"
          display="flex"
          alignItems="center"
          justifyContent="center"
          bg={`${meta.color}1f`}
          color={meta.color}
          flexShrink={0}
        >
          <Icon size={14} />
        </Box>
        <Text fontSize="sm" fontWeight="bold" color={labelColor}>
          {t(meta.labelKey)}
        </Text>
        <Badge
          fontSize="10px"
          px={1.5}
          borderRadius="sm"
          bg={`${meta.color}1f`}
          color={meta.color}
          fontWeight="semibold"
        >
          {section.items.length}
        </Badge>
      </HStack>
      <VStack align="stretch" spacing={2} px={4} py={3}>
        {section.items.map((item, index) => (
          <HStack key={index} align="flex-start" spacing={2.5}>
            <Box
              w="5px"
              h="5px"
              borderRadius="full"
              bg={meta.color}
              mt="7px"
              flexShrink={0}
            />
            <Text
              fontSize="sm"
              color={labelColor}
              lineHeight="1.6"
              wordBreak="break-word"
              whiteSpace="pre-wrap"
              flex={1}
            >
              {item}
            </Text>
          </HStack>
        ))}
      </VStack>
    </Box>
  );
}

/** 所有版本更新日志弹窗：左侧版本号+发布时间，右侧按分类卡片展示更新内容 */
export function AllChangelogModal({ isOpen, onClose }: AllChangelogModalProps) {
  const cm = useColorValue();
  const { t, i18n } = useTranslation();
  const { getActiveColor } = useThemeColor();
  const activeColor = getActiveColor();

  const modalBg = cm("white", "#171717");
  const labelColor = cm("gray.800", "#ffffff");
  const subLabelColor = cm("gray.500", "#9ca3af");
  const borderColor = cm("gray.200", "#2d2d2d");
  const hoverBg = cm("gray.100", "rgba(255, 255, 255, 0.05)");

  const [releases, setReleases] = useState<ParsedRelease[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState(false);
  const [selectedTag, setSelectedTag] = useState("");
  const requestIdRef = useRef(0);

  const loadReleases = useCallback(async () => {
    const requestId = ++requestIdRef.current;
    setLoading(true);
    setError(false);
    try {
      const raw = await fetchAllReleases();
      if (requestId !== requestIdRef.current) return;
      const parsed = buildChangelogReleases(raw);
      if (parsed.length === 0) {
        setReleases([]);
        setError(true);
        return;
      }
      setReleases(parsed);
      setSelectedTag((prev) =>
        parsed.some((r) => r.tag === prev) ? prev : parsed[0].tag
      );
    } catch (err) {
      if (requestId !== requestIdRef.current) return;
      console.error("Failed to fetch changelog releases:", err);
      setError(true);
    } finally {
      if (requestId === requestIdRef.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    if (releases.length === 0 && !loading) {
      void loadReleases();
    }
    // 仅在打开弹窗时检查是否需要拉取，避免重复请求
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen]);

  const selectedRelease =
    releases.find((r) => r.tag === selectedTag) ?? releases[0] ?? null;

  return (
    <Modal isOpen={isOpen} onClose={onClose} size="4xl" isCentered>
      <GlassModalOverlay />
      <ModalContent
        bg={modalBg}
        borderRadius="3xl"
        boxShadow="xl"
        overflow="hidden"
        mx={4}
      >
        <ModalHeader color={labelColor} fontSize="lg" py={4}>
          <HStack spacing={2.5}>
            <Box
              w="32px"
              h="32px"
              borderRadius="lg"
              display="flex"
              alignItems="center"
              justifyContent="center"
              bg={`${activeColor}1a`}
              color={activeColor}
              flexShrink={0}
            >
              <LuHistory size={18} />
            </Box>
            <VStack align="start" spacing={0}>
              <Text as="span" fontSize="lg" fontWeight="bold" color={labelColor}>
                {t("settings.aboutSettings.changelogModal.title")}
              </Text>
              {!loading && releases.length > 0 && (
                <Text
                  as="span"
                  fontSize="xs"
                  fontWeight="normal"
                  color={subLabelColor}
                >
                  {t("settings.aboutSettings.changelogModal.subtitle", {
                    count: releases.length,
                  })}
                </Text>
              )}
            </VStack>
          </HStack>
        </ModalHeader>
        <ModalCloseButton color={labelColor} top={3.5} right={3} />
        <ModalBody
          p={0}
          borderTop="1px solid"
          borderColor={borderColor}
          overflow="hidden"
        >
          {loading && releases.length === 0 ? (
            <VStack py={16} spacing={3}>
              <Spinner size="lg" color={activeColor} />
              <Text fontSize="sm" color={subLabelColor}>
                {t("settings.aboutSettings.changelogModal.loading")}
              </Text>
            </VStack>
          ) : error && releases.length === 0 ? (
            <VStack py={16} spacing={4}>
              <Text fontSize="sm" color={subLabelColor}>
                {t("settings.aboutSettings.changelogModal.error")}
              </Text>
              <LiquidGlassButton
                size="sm"
                variant="outline"
                borderRadius="lg"
                onClick={() => void loadReleases()}
                leftIcon={<LuRefreshCw size={14} />}
              >
                {t("settings.aboutSettings.changelogModal.retry")}
              </LiquidGlassButton>
            </VStack>
          ) : selectedRelease ? (
            <Flex h="min(64vh, 560px)" align="stretch">
              {/* 左侧：版本号 + 发布时间 */}
              <Box
                w="210px"
                flexShrink={0}
                borderRight="1px solid"
                borderColor={borderColor}
                overflowY="auto"
                py={2}
                sx={scrollbarSx(activeColor)}
              >
                {releases.map((release, index) => {
                  const selected = release.tag === selectedRelease.tag;
                  return (
                    <Box
                      key={release.tag}
                      as="button"
                      type="button"
                      w="full"
                      textAlign="left"
                      px={4}
                      py={2.5}
                      position="relative"
                      cursor="pointer"
                      bg={selected ? `${activeColor}14` : "transparent"}
                      _hover={{ bg: selected ? `${activeColor}1f` : hoverBg }}
                      transition="background 0.15s"
                      onClick={() => setSelectedTag(release.tag)}
                    >
                      {selected && (
                        <Box
                          position="absolute"
                          left={0}
                          top="22%"
                          bottom="22%"
                          w="3px"
                          borderRadius="full"
                          bg={activeColor}
                        />
                      )}
                      <HStack spacing={2} align="center">
                        <Text
                          fontSize="sm"
                          fontWeight={selected ? "bold" : "medium"}
                          color={selected ? activeColor : labelColor}
                          noOfLines={1}
                        >
                          v{release.version}
                        </Text>
                        {index === 0 && (
                          <Badge
                            fontSize="10px"
                            px={1.5}
                            borderRadius="sm"
                            bg={`${activeColor}1f`}
                            color={activeColor}
                            textTransform="none"
                          >
                            {t("settings.aboutSettings.changelogModal.latest")}
                          </Badge>
                        )}
                      </HStack>
                      <Text fontSize="xs" color={subLabelColor} mt={0.5}>
                        {formatReleaseDate(release.publishedAt, i18n.language)}
                      </Text>
                    </Box>
                  );
                })}
              </Box>

              {/* 右侧：分类卡片 */}
              <Box
                flex={1}
                minW={0}
                overflowY="auto"
                p={5}
                sx={scrollbarSx(activeColor)}
              >
                <VStack align="stretch" spacing={4}>
                  <Box>
                    <Text fontSize="xl" fontWeight="bold" color={labelColor}>
                      v{selectedRelease.version}
                    </Text>
                    <HStack spacing={1.5} mt={1} color={subLabelColor}>
                      <LuClock size={13} />
                      <Text fontSize="xs">
                        {t("settings.aboutSettings.changelogModal.publishedAt", {
                          date: formatReleaseDate(
                            selectedRelease.publishedAt,
                            i18n.language
                          ),
                        })}
                      </Text>
                    </HStack>
                  </Box>

                  {selectedRelease.sections.length === 0 ? (
                    <Box py={10} textAlign="center">
                      <Text fontSize="sm" color={subLabelColor}>
                        {t("settings.aboutSettings.changelogModal.noBody")}
                      </Text>
                    </Box>
                  ) : (
                    selectedRelease.sections.map((section) => (
                      <ChangelogSectionCard
                        key={section.category}
                        section={section}
                      />
                    ))
                  )}
                </VStack>
              </Box>
            </Flex>
          ) : (
            <VStack py={16}>
              <Text fontSize="sm" color={subLabelColor}>
                {t("settings.aboutSettings.changelogModal.noBody")}
              </Text>
            </VStack>
          )}
        </ModalBody>
      </ModalContent>
    </Modal>
  );
}
