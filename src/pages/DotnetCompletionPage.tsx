import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Alert,
  AlertDescription,
  AlertIcon,
  Box,
  Button,
  Collapse,
  Flex,
  HStack,
  IconButton,
  Input,
  InputGroup,
  InputLeftElement,
  Menu,
  MenuButton,
  MenuItem,
  MenuList,
  Modal,
  ModalBody,
  ModalCloseButton,
  ModalContent,
  ModalHeader,
  Progress,
  SimpleGrid,
  Spinner,
  Text,
  Tooltip,
  VStack,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Binary,
  CheckCircle2,
  ChevronRight,
  CircleHelp,
  Download,
  Globe,
  MoreVertical,
  RefreshCw,
  Search,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { useDynamicIsland } from "@/components/ui/dynamic-island";
import { IslandTabBar, IslandTabItem } from "@/components/ui/island-tabs";
import { PageHeader } from "@/components/special/page-header";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { GlassModalOverlay } from "@/components/special/glass-modal";
import { useThemeColor } from "@/contexts/theme-color-context";
import { useColorValue } from "@/hooks/use-color-value";
import { hexToRgba } from "@/lib/color-utils";

type DotnetComponentType = "runtime" | "aspnetcore" | "desktop" | "sdk" | "framework";

interface DotnetChannelInfo {
  channel_version: string;
  latest_release: string;
  latest_runtime: string;
  latest_sdk: string;
  support_phase: string;
  release_type: string;
  eol_date: string | null;
  security: boolean;
}

interface DotnetInstallableItem {
  id: string;
  component_type: DotnetComponentType;
  display_name: string;
  version: string;
  channel_version: string;
  installed: boolean;
  installed_version: string | null;
  download_url: string;
  file_name: string;
}

interface DotnetCatalog {
  arch: string;
  items: DotnetInstallableItem[];
  channels: DotnetChannelInfo[];
  fetch_error: string | null;
}

interface DotnetProgress {
  item_id: string;
  phase: "downloading" | "verifying" | "installing" | "complete" | "downloaded" | "error";
  progress: number;
  detail: string;
}

const TYPE_LABEL_KEYS: Record<DotnetComponentType, string> = {
  runtime: "dotnetCompletion.typeRuntime",
  sdk: "dotnetCompletion.typeSdk",
  aspnetcore: "dotnetCompletion.typeAspNetCore",
  desktop: "dotnetCompletion.typeDesktop",
  framework: "dotnetCompletion.typeFramework",
};

const PHASE_LABEL_KEYS: Record<string, string> = {
  active: "dotnetCompletion.phaseActive",
  maintenance: "dotnetCompletion.phaseMaintenance",
  lts: "dotnetCompletion.phaseLts",
  preview: "dotnetCompletion.phasePreview",
  "go-live": "dotnetCompletion.phaseGoLive",
  eol: "dotnetCompletion.phaseEol",
};

const FILTERS = [
  { value: "all", labelKey: "dotnetCompletion.filterAll" },
  { value: "runtime", labelKey: "dotnetCompletion.typeRuntime" },
  { value: "sdk", labelKey: "dotnetCompletion.typeSdk" },
  { value: "aspnetcore", labelKey: "dotnetCompletion.typeAspNetCore" },
  { value: "desktop", labelKey: "dotnetCompletion.typeDesktop" },
  { value: "framework", labelKey: "dotnetCompletion.typeFramework" },
  { value: "missing", labelKey: "dotnetCompletion.filterMissing" },
] as const;

const HELP_SECTIONS = [
  { titleKey: "dotnetCompletion.helpRuntimeTitle", descKey: "dotnetCompletion.helpRuntimeDesc" },
  { titleKey: "dotnetCompletion.helpSdkTitle", descKey: "dotnetCompletion.helpSdkDesc" },
  { titleKey: "dotnetCompletion.helpAspNetTitle", descKey: "dotnetCompletion.helpAspNetDesc" },
  { titleKey: "dotnetCompletion.helpDesktopTitle", descKey: "dotnetCompletion.helpDesktopDesc" },
  { titleKey: "dotnetCompletion.helpFrameworkTitle", descKey: "dotnetCompletion.helpFrameworkDesc" },
] as const;

function StatCard({
  label,
  value,
  color,
  icon,
}: {
  label: string;
  value: string;
  color?: string;
  icon: React.ReactNode;
}) {
  const cm = useColorValue();
  const subLabelColor = cm("gray.600", "#ffffff");
  return (
    <LiquidGlassCard p={4} boxShadow="sm" w="full">
      <HStack spacing={3}>
        <Box
          w="36px"
          h="36px"
          borderRadius="10px"
          display="flex"
          alignItems="center"
          justifyContent="center"
          flexShrink={0}
          color={color ?? subLabelColor}
          bg="rgba(128,128,128,0.12)"
        >
          {icon}
        </Box>
        <VStack align="start" spacing={0} minW={0}>
          <Text color={subLabelColor} fontSize="xs" fontWeight={500} noOfLines={1}>
            {label}
          </Text>
          <Text color={color ?? subLabelColor} fontSize="xl" fontWeight="700" lineHeight="1.2" noOfLines={1}>
            {value}
          </Text>
        </VStack>
      </HStack>
    </LiquidGlassCard>
  );
}

export default function DotnetCompletionPage() {
  const { t } = useTranslation();
  const { getActiveColor, getContrastTextColor } = useThemeColor();
  const primaryColor = getActiveColor();
  const contrastText = getContrastTextColor();
  const toast = useDynamicIsland("wrench");
  const cm = useColorValue();
  const labelColor = cm("gray.800", "#ffffff");
  const subLabelColor = cm("gray.600", "#ffffff");
  const borderColor = cm("gray.200", "rgba(255,255,255,0.16)");
  const modalBg = cm("white", "#141414");
  // 暗色下用更亮的 400 档色，避免在液态玻璃上发灰看不清
  const okColor = cm("#2F855A", "#68D391");
  const infoColor = cm("#2B6CB0", "#63B3ED");
  const warnColor = cm("#C05621", "#F6AD55");
  const errColor = cm("#C53030", "#FC8181");
  const purpleColor = cm("#6B46C1", "#B794F4");
  const neutralColor = cm("#718096", "#CBD5E0");

  const typeColorOf = (type: DotnetComponentType) => {
    switch (type) {
      case "sdk":
        return infoColor;
      case "aspnetcore":
      case "framework":
        return purpleColor;
      case "desktop":
        return warnColor;
      default:
        return okColor;
    }
  };

  const phaseColorOf = (phase?: string) => {
    switch (phase) {
      case "active":
        return okColor;
      case "maintenance":
        return warnColor;
      case "lts":
      case "go-live":
        return infoColor;
      case "preview":
        return purpleColor;
      default:
        return neutralColor;
    }
  };

  const [catalog, setCatalog] = useState<DotnetCatalog | null>(null);
  const [isScanning, setIsScanning] = useState(true);
  const [scanError, setScanError] = useState<string | null>(null);
  const [progressMap, setProgressMap] = useState<Record<string, DotnetProgress>>({});
  const [activeItemId, setActiveItemId] = useState<string | null>(null);
  const [filterType, setFilterType] = useState<string>("all");
  const [search, setSearch] = useState("");
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [helpOpen, setHelpOpen] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<DotnetProgress>("dotnet-completion-progress", (event) => {
      setProgressMap((prev) => ({ ...prev, [event.payload.item_id]: event.payload }));
    }).then((handler) => {
      unlisten = handler;
    });
    return () => unlisten?.();
  }, []);

  const scan = useCallback(async () => {
    setIsScanning(true);
    setScanError(null);
    setProgressMap({});
    try {
      const next = await invoke<DotnetCatalog>("dotnet_completion_scan");
      setCatalog(next);
    } catch (error) {
      const text = String(error);
      setScanError(text);
      toast({
        title: t("dotnetCompletion.loadFailed"),
        description: text,
        status: "error",
        duration: 6000,
        isClosable: true,
      });
    } finally {
      setIsScanning(false);
    }
  }, [t, toast]);

  // 首次进入检测一次；语言切换导致 scan 引用变化时不重复联网扫描
  const scanRef = useRef(scan);
  useEffect(() => {
    scanRef.current = scan;
  }, [scan]);
  useEffect(() => {
    void scanRef.current();
  }, []);

  const install = async (item: DotnetInstallableItem) => {
    if (activeItemId) return;
    setActiveItemId(item.id);
    setProgressMap((prev) => ({
      ...prev,
      [item.id]: { item_id: item.id, phase: "downloading", progress: 0, detail: item.file_name },
    }));
    try {
      const message = await invoke<string>("dotnet_completion_install", { itemId: item.id });
      toast({
        title: t("dotnetCompletion.installDone"),
        description: message,
        status: "success",
        duration: 6000,
        isClosable: true,
      });
      await scan();
    } catch (error) {
      const text = String(error);
      setProgressMap((prev) => ({
        ...prev,
        [item.id]: { item_id: item.id, phase: "error", progress: 0, detail: text },
      }));
      toast({
        title: t("dotnetCompletion.installFailed"),
        description: text,
        status: "error",
        duration: 8000,
        isClosable: true,
      });
    } finally {
      setActiveItemId(null);
    }
  };

  const downloadOnly = async (item: DotnetInstallableItem) => {
    if (activeItemId) return;
    setActiveItemId(item.id);
    try {
      const path = await invoke<string>("dotnet_completion_download_only", { itemId: item.id });
      toast({
        title: t("dotnetCompletion.downloadOnlyDoneTitle"),
        description: t("dotnetCompletion.downloadOnlyDone", { path }),
        status: "success",
        duration: 7000,
        isClosable: true,
      });
    } catch (error) {
      toast({
        title: t("dotnetCompletion.downloadOnlyFailed"),
        description: String(error),
        status: "error",
        duration: 8000,
        isClosable: true,
      });
    } finally {
      setProgressMap((prev) => {
        if (!prev[item.id]) return prev;
        const next = { ...prev };
        delete next[item.id];
        return next;
      });
      setActiveItemId(null);
    }
  };

  const openInBrowser = async (item: DotnetInstallableItem) => {
    try {
      await openUrl(item.download_url);
    } catch (error) {
      toast({
        title: t("dotnetCompletion.openFailed"),
        description: String(error),
        status: "error",
        duration: 5000,
        isClosable: true,
      });
    }
  };

  const stats = useMemo(() => {
    const list = catalog?.items ?? [];
    const runtimeChannels = new Set(
      list
        .filter((item) => item.component_type !== "sdk" && item.component_type !== "framework" && item.installed)
        .map((item) => item.channel_version)
    );
    const sdkChannels = new Set(
      list.filter((item) => item.component_type === "sdk" && item.installed).map((item) => item.channel_version)
    );
    const missing = new Set(
      list.filter((item) => !item.installed).map((item) => `${item.channel_version}:${item.component_type}`)
    );
    return { runtime: runtimeChannels.size, sdk: sdkChannels.size, missing: missing.size };
  }, [catalog]);

  const groups = useMemo(() => {
    const keyword = search.trim().toLowerCase();
    const filtered = (catalog?.items ?? []).filter((item) => {
      if (filterType === "missing") {
        if (item.installed) return false;
      } else if (filterType !== "all" && item.component_type !== filterType) {
        return false;
      }
      if (!keyword) return true;
      return (
        item.version.toLowerCase().includes(keyword) ||
        item.channel_version.toLowerCase().includes(keyword) ||
        item.display_name.toLowerCase().includes(keyword)
      );
    });

    const map = new Map<string, DotnetInstallableItem[]>();
    for (const item of filtered) {
      const bucket = map.get(item.channel_version);
      if (bucket) bucket.push(item);
      else map.set(item.channel_version, [item]);
    }

    return Array.from(map.entries()).map(([channel, groupItems]) => ({
      channel,
      items: groupItems,
      info: catalog?.channels.find((entry) => entry.channel_version === channel),
      isFramework: channel.startsWith("Framework"),
    }));
  }, [catalog, filterType, search]);

  const hasActiveFilter = filterType !== "all" || search.trim().length > 0;

  return (
    <Box pt={8} w="full">
      <VStack align="stretch" spacing={5} w="full">
        <PageHeader title={t("dotnetCompletion.title")} mb={0}>
          <Button
            size="sm"
            variant="outline"
            leftIcon={<CircleHelp size={14} />}
            onClick={() => setHelpOpen(true)}
            flexShrink={0}
          >
            {t("dotnetCompletion.helpButton")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            leftIcon={<RefreshCw size={14} />}
            onClick={() => void scan()}
            isLoading={isScanning}
            isDisabled={activeItemId !== null}
            flexShrink={0}
          >
            {t("dotnetCompletion.refresh")}
          </Button>
        </PageHeader>

        {!catalog && isScanning && (
          <LiquidGlassCard p={6} boxShadow="sm" w="full">
            <Flex align="center" justify="center" gap={3} py={6}>
              <Spinner size="sm" color={primaryColor} />
              <Text color={subLabelColor} fontSize="sm">
                {t("dotnetCompletion.checking")}
              </Text>
            </Flex>
          </LiquidGlassCard>
        )}

        {scanError && !catalog && (
          <Alert status="error" variant="subtle" borderRadius="md" fontSize="sm">
            <AlertIcon />
            <AlertDescription>{scanError}</AlertDescription>
          </Alert>
        )}

        {catalog && (
          <>
            <SimpleGrid columns={{ base: 2, md: 4 }} spacing={3} w="full">
              <StatCard
                label={t("dotnetCompletion.statArch")}
                value={catalog.arch.toUpperCase()}
                icon={<Binary size={18} />}
              />
              <StatCard
                label={t("dotnetCompletion.statRuntime")}
                value={String(stats.runtime)}
                color={okColor}
                icon={<CheckCircle2 size={18} />}
              />
              <StatCard
                label={t("dotnetCompletion.statSdk")}
                value={String(stats.sdk)}
                color={infoColor}
                icon={<Download size={18} />}
              />
              <StatCard
                label={t("dotnetCompletion.statMissing")}
                value={String(stats.missing)}
                color={warnColor}
                icon={<RefreshCw size={18} />}
              />
            </SimpleGrid>

            {catalog.fetch_error && (
              <Alert status="warning" variant="subtle" borderRadius="md" fontSize="sm">
                <AlertIcon />
                <AlertDescription>
                  {t("dotnetCompletion.fetchError", { error: catalog.fetch_error })}
                </AlertDescription>
              </Alert>
            )}

            <Flex gap={3} wrap="wrap" align="center" w="full">
              <IslandTabBar>
                {FILTERS.map((filter) => (
                  <IslandTabItem
                    key={filter.value}
                    active={filterType === filter.value}
                    onClick={() => setFilterType(filter.value)}
                  >
                    {t(filter.labelKey)}
                  </IslandTabItem>
                ))}
              </IslandTabBar>
              <InputGroup size="sm" maxW="220px" minW="180px" ml="auto" flex={{ base: "1 1 180px", md: "0 1 220px" }}>
                <InputLeftElement pointerEvents="none">
                  <Search size={14} color={subLabelColor} />
                </InputLeftElement>
                <Input
                  value={search}
                  onChange={(event) => setSearch(event.target.value)}
                  placeholder={t("dotnetCompletion.searchPlaceholder")}
                  borderRadius="lg"
                  fontSize="sm"
                  color={labelColor}
                  bg={cm("white", "rgba(10,12,20,0.42)")}
                  borderColor={cm("gray.300", "rgba(255,255,255,0.35)")}
                  _placeholder={{ color: cm("gray.500", "rgba(255,255,255,0.72)") }}
                  _hover={{ borderColor: cm("gray.400", "rgba(255,255,255,0.55)") }}
                  _focus={{ borderColor: primaryColor, boxShadow: `0 0 0 1px ${primaryColor}` }}
                />
              </InputGroup>
            </Flex>

            {groups.length === 0 ? (
              <LiquidGlassCard p={6} boxShadow="sm" w="full">
                <VStack spacing={2} py={6}>
                  <CheckCircle2 size={28} color={okColor} />
                  <Text color={subLabelColor} fontSize="sm">
                    {hasActiveFilter ? t("dotnetCompletion.emptyFiltered") : t("dotnetCompletion.emptyAllInstalled")}
                  </Text>
                </VStack>
              </LiquidGlassCard>
            ) : (
              <VStack align="stretch" spacing={3} w="full">
                {groups.map((group) => {
                  const isCollapsed = collapsed[group.channel] === true;
                  const phaseColor = group.isFramework
                    ? typeColorOf("framework")
                    : phaseColorOf(group.info?.support_phase);
                  const phaseLabel = group.isFramework
                    ? t("dotnetCompletion.typeFramework")
                    : group.info
                      ? `${PHASE_LABEL_KEYS[group.info.support_phase] ? t(PHASE_LABEL_KEYS[group.info.support_phase]) : group.info.support_phase}${group.info.release_type === "lts" ? " · LTS" : ""}`
                      : "";

                  return (
                    <LiquidGlassCard key={group.channel} p={4} boxShadow="sm" w="full">
                      <Flex
                        align="center"
                        gap={2}
                        cursor="pointer"
                        userSelect="none"
                        onClick={() =>
                          setCollapsed((prev) => ({ ...prev, [group.channel]: !prev[group.channel] }))
                        }
                      >
                        <Box
                          color={subLabelColor}
                          flexShrink={0}
                          display="flex"
                          style={{
                            transform: isCollapsed ? "rotate(0deg)" : "rotate(90deg)",
                            transition: "transform 0.2s cubic-bezier(0.4, 0, 0.2, 1)",
                          }}
                        >
                          <ChevronRight size={16} />
                        </Box>
                        <Text color={labelColor} fontSize="md" fontWeight="700" noOfLines={1}>
                          {`.NET ${group.channel}`}
                        </Text>
                        {phaseLabel && (
                          <Box
                            px={2}
                            py="1px"
                            borderRadius="4px"
                            bg={hexToRgba(phaseColor, 0.16)}
                            color={phaseColor}
                            fontSize="xs"
                            fontWeight={600}
                            flexShrink={0}
                          >
                            {phaseLabel}
                          </Box>
                        )}
                        <Box flex={1} />
                        {group.info?.eol_date && (
                          <Text color={subLabelColor} fontSize="xs" flexShrink={0}>
                            {t("dotnetCompletion.eolDate", { date: group.info.eol_date.slice(0, 10) })}
                          </Text>
                        )}
                      </Flex>

                      <Collapse in={!isCollapsed} animateOpacity>
                        <VStack align="stretch" spacing={0} mt={2}>
                          {group.items.map((item) => {
                            const progress = progressMap[item.id];
                            const typeColor = typeColorOf(item.component_type);
                            let statusLabel: string;
                            let statusColor: string;
                            let busy = false;
                            let failed = false;

                            if (progress) {
                              if (progress.phase === "downloading") {
                                busy = true;
                                statusColor = infoColor;
                                statusLabel =
                                  progress.progress > 0
                                    ? t("dotnetCompletion.downloading", { progress: progress.progress })
                                    : t("dotnetCompletion.queued");
                              } else if (progress.phase === "verifying") {
                                busy = true;
                                statusColor = infoColor;
                                statusLabel = t("dotnetCompletion.verifying");
                              } else if (progress.phase === "installing") {
                                busy = true;
                                statusColor = infoColor;
                                statusLabel = t("dotnetCompletion.installing");
                              } else if (progress.phase === "error") {
                                failed = true;
                                statusColor = errColor;
                                statusLabel = t("dotnetCompletion.failed");
                              } else if (progress.phase === "complete") {
                                statusColor = okColor;
                                statusLabel = t("dotnetCompletion.installed");
                              } else {
                                statusColor = item.installed ? okColor : warnColor;
                                statusLabel = item.installed
                                  ? t("dotnetCompletion.installed")
                                  : t("dotnetCompletion.notInstalled");
                              }
                            } else if (item.installed) {
                              statusColor = okColor;
                              statusLabel = t("dotnetCompletion.installed");
                            } else {
                              statusColor = warnColor;
                              statusLabel = t("dotnetCompletion.notInstalled");
                            }

                            const canInstall = !item.installed && !busy && activeItemId === null && !isScanning;
                            const showInstalled = item.installed && !busy && !failed;

                            return (
                              <Box
                                key={item.id}
                                borderTop="1px solid"
                                borderColor={borderColor}
                                pt={2.5}
                                pb={2.5}
                                _first={{ borderTop: "none" }}
                              >
                                <Flex align="center" gap={3} wrap={{ base: "wrap", md: "nowrap" }}>
                                  <Box
                                    px={2}
                                    py="1px"
                                    borderRadius="4px"
                                    bg={hexToRgba(typeColor, 0.14)}
                                    color={typeColor}
                                    fontSize="xs"
                                    fontWeight={600}
                                    flexShrink={0}
                                    minW="72px"
                                    textAlign="center"
                                  >
                                    {t(TYPE_LABEL_KEYS[item.component_type])}
                                  </Box>

                                  <Box flex={1} minW={0}>
                                    <Text color={labelColor} fontSize="sm" fontWeight="600" noOfLines={1}>
                                      {item.display_name}
                                    </Text>
                                    <Text color={subLabelColor} fontSize="xs" noOfLines={1}>
                                      {item.version}
                                      {item.installed && item.installed_version
                                        ? ` · ${t("dotnetCompletion.installedVersion", { version: item.installed_version })}`
                                        : ""}
                                    </Text>
                                  </Box>

                                  <Tooltip label={progress?.detail || statusLabel} openDelay={400}>
                                    <Box
                                      px={2}
                                      py="1px"
                                      borderRadius="4px"
                                      bg={hexToRgba(statusColor, 0.14)}
                                      color={statusColor}
                                      fontSize="xs"
                                      fontWeight={600}
                                      flexShrink={0}
                                    >
                                      {statusLabel}
                                    </Box>
                                  </Tooltip>

                                  {showInstalled ? (
                                    <HStack spacing={1.5} color={okColor} flexShrink={0} minW="76px" justify="flex-end">
                                      <CheckCircle2 size={14} />
                                      <Text fontSize="xs" fontWeight={600} whiteSpace="nowrap">
                                        {item.installed_version
                                          ? t("dotnetCompletion.installedVersion", { version: item.installed_version })
                                          : t("dotnetCompletion.installed")}
                                      </Text>
                                    </HStack>
                                  ) : busy ? (
                                    <Button size="xs" variant="outline" isLoading isDisabled flexShrink={0} minW="76px" />
                                  ) : (
                                    <Button
                                      size="xs"
                                      minW="76px"
                                      flexShrink={0}
                                      bg={primaryColor}
                                      color={contrastText}
                                      onClick={() => void install(item)}
                                      isDisabled={!canInstall}
                                      _hover={{ bg: hexToRgba(primaryColor, 0.82) }}
                                    >
                                      {failed ? t("dotnetCompletion.retry") : t("dotnetCompletion.install")}
                                    </Button>
                                  )}

                                  <Menu placement="bottom-end">
                                    <MenuButton
                                      as={IconButton}
                                      icon={<MoreVertical size={14} />}
                                      size="xs"
                                      variant="ghost"
                                      aria-label={t("dotnetCompletion.more")}
                                      isDisabled={busy || activeItemId !== null}
                                      flexShrink={0}
                                    />
                                    <MenuList fontSize="sm" minW="180px" zIndex={20}>
                                      {!item.installed && (
                                        <MenuItem
                                          icon={<Download size={14} />}
                                          onClick={() => void downloadOnly(item)}
                                        >
                                          {t("dotnetCompletion.downloadOnly")}
                                        </MenuItem>
                                      )}
                                      <MenuItem icon={<Globe size={14} />} onClick={() => void openInBrowser(item)}>
                                        {t("dotnetCompletion.openInBrowser")}
                                      </MenuItem>
                                    </MenuList>
                                  </Menu>
                                </Flex>

                                {busy && (
                                  <Box pt={2}>
                                    <HStack justify="space-between" mb={1}>
                                      <Text color={subLabelColor} fontSize="xs" noOfLines={1}>
                                        {progress?.detail}
                                      </Text>
                                      <Text color={infoColor} fontSize="xs" fontWeight="600" flexShrink={0}>
                                        {progress?.progress ?? 0}%
                                      </Text>
                                    </HStack>
                                    <Progress
                                      value={progress?.progress ?? 0}
                                      h="4px"
                                      borderRadius="full"
                                      bg={hexToRgba(infoColor, 0.18)}
                                      sx={{ "& > div": { background: infoColor } }}
                                    />
                                  </Box>
                                )}

                                {failed && progress?.detail && (
                                  <Text color={errColor} fontSize="xs" mt={1.5} noOfLines={2} wordBreak="break-all">
                                    {progress.detail}
                                  </Text>
                                )}
                              </Box>
                            );
                          })}
                        </VStack>
                      </Collapse>
                    </LiquidGlassCard>
                  );
                })}
              </VStack>
            )}

            <Box borderTop="1px solid" borderColor={borderColor} pt={4}>
              <Text color={subLabelColor} fontSize="xs">
                {t("dotnetCompletion.footerHint")}
              </Text>
            </Box>
          </>
        )}
      </VStack>

      <Modal isOpen={helpOpen} onClose={() => setHelpOpen(false)} size="lg" isCentered>
        <GlassModalOverlay />
        <ModalContent bg={modalBg} borderRadius="3xl">
          <ModalHeader fontSize="md" color={labelColor}>
            {t("dotnetCompletion.helpTitle")}
          </ModalHeader>
          <ModalCloseButton />
          <ModalBody pb={6}>
            <VStack align="stretch" spacing={4}>
              {HELP_SECTIONS.map((section) => (
                <Box key={section.titleKey}>
                  <Text color={labelColor} fontSize="sm" fontWeight="700">
                    {t(section.titleKey)}
                  </Text>
                  <Text color={subLabelColor} fontSize="xs" mt={1} lineHeight="1.7">
                    {t(section.descKey)}
                  </Text>
                </Box>
              ))}
            </VStack>
          </ModalBody>
        </ModalContent>
      </Modal>
    </Box>
  );
}
