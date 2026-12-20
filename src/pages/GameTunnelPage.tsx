import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Badge,
  Box,
  Button,
  HStack,
  Progress,
  SimpleGrid,
  Text,
  VStack,
  Wrap,
  useColorModeValue,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import {
  BookOpen,
  Gamepad2,
  Plus,
  Settings,
  Square,
  Stethoscope,
  Waypoints,
} from "lucide-react";
import { PageHeader } from "@/components/special/page-header";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { useThemeColor } from "@/contexts/theme-color-context";
import { useDynamicIsland } from "@/components/ui/dynamic-island";
import {
  GAME_TUNNEL_PRESETS,
  getPreset,
  type ConfigView,
  type GameChoice,
} from "@/config/game-tunnel";
import {
  BlockCard,
  CopyButton,
  PeerRows,
  SectionTitle,
  buildInviteText,
  natLabel,
} from "@/components/game-tunnel/shared";
import { useGameTunnelState } from "@/components/game-tunnel/use-game-tunnel";
import { HostDialog } from "@/components/game-tunnel/HostDialog";
import { JoinDialog } from "@/components/game-tunnel/JoinDialog";
import { SettingsDialog } from "@/components/game-tunnel/SettingsDialog";
import { DiagnosticsDialog } from "@/components/game-tunnel/DiagnosticsDialog";
import { GuideDialog } from "@/components/game-tunnel/GuideDialog";

function GameChip({
  choice,
  onClick,
}: {
  choice: GameChoice;
  onClick: () => void;
}) {
  const { t } = useTranslation();
  const preset = choice.presetId ? getPreset(choice.presetId) : undefined;
  const accent = preset?.color ?? "#22C55E";
  const subColor = useColorModeValue("gray.500", "gray.400");
  const borderColor = useColorModeValue("gray.200", "#333333");
  const chipBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");
  const nameColor = useColorModeValue("gray.800", "#ffffff");
  const isLightTheme = useColorModeValue(true, false);
  // Logo 与当前主题同色系时垫一块对比底板（深色字标在暗色主题、浅色字标在浅色主题）
  const plateBg = useColorModeValue("rgba(17,17,17,0.82)", "rgba(255,255,255,0.92)");
  const label = choice.presetId
    ? t(`gameTunnel.presets.${choice.presetId}.name`)
    : choice.name;
  const showPlate =
    !!preset &&
    ((preset.logoInk === "dark" && !isLightTheme) ||
      (preset.logoInk === "light" && isLightTheme));
  return (
    <Button
      size="sm"
      variant="unstyled"
      h="auto"
      p={0}
      flexShrink={0}
      borderRadius="xl"
      border="1px solid"
      borderColor={borderColor}
      bg={chipBg}
      _hover={{ borderColor: accent }}
      onClick={onClick}
      title={`${label} · ${choice.port} · ${choice.protocol.toUpperCase()}`}
    >
      <VStack align="stretch" spacing={1.5} w="152px" p={3} textAlign="left">
        <HStack h="34px" align="center" justify="center">
          {preset ? (
            <Box
              w="120px"
              h="28px"
              px={showPlate ? 2 : 0}
              py={showPlate ? 1 : 0}
              borderRadius="lg"
              bg={showPlate ? plateBg : undefined}
              display="flex"
              alignItems="center"
              justifyContent="center"
              boxSizing="border-box"
            >
              <img
                src={preset.logo}
                alt=""
                draggable={false}
                style={{
                  width: "100%",
                  height: "100%",
                  objectFit: "contain",
                  display: "block",
                }}
              />
            </Box>
          ) : (
            <HStack
              w="34px"
              h="34px"
              borderRadius="lg"
              bg={`${accent}22`}
              align="center"
              justify="center"
            >
              <Gamepad2 size={18} color={accent} />
            </HStack>
          )}
        </HStack>
        <Text fontSize="xs" fontWeight="semibold" color={nameColor} noOfLines={1}>
          {label}
        </Text>
        <Text fontSize="10px" color={subColor} noOfLines={1}>
          {choice.port} · {choice.protocol.toUpperCase()}
        </Text>
      </VStack>
    </Button>
  );
}

function CustomAddChip({ onClick }: { onClick: () => void }) {
  const { t } = useTranslation();
  const subColor = useColorModeValue("gray.500", "gray.400");
  const borderColor = useColorModeValue("gray.200", "#333333");
  const chipBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");
  const nameColor = useColorModeValue("gray.800", "#ffffff");
  const accent = useThemeColor().getActiveColor();
  const label = t("gameTunnel.games.custom");
  return (
    <Button
      size="sm"
      variant="unstyled"
      h="auto"
      p={0}
      flexShrink={0}
      borderRadius="xl"
      border="1px solid"
      borderColor={borderColor}
      bg={chipBg}
      _hover={{ borderColor: accent }}
      onClick={onClick}
      title={`${label} · ${t("gameTunnel.games.customHint")}`}
    >
      <VStack align="stretch" spacing={1.5} w="152px" p={3} textAlign="left">
        <HStack h="34px" align="center" justify="center">
          <HStack
            w="34px"
            h="34px"
            borderRadius="lg"
            bg={`${accent}22`}
            align="center"
            justify="center"
          >
            <Plus size={18} color={accent} />
          </HStack>
        </HStack>
        <Text fontSize="xs" fontWeight="semibold" color={nameColor} noOfLines={1}>
          {label}
        </Text>
        <Text fontSize="10px" color={subColor} noOfLines={1}>
          {t("gameTunnel.games.customHint")}
        </Text>
      </VStack>
    </Button>
  );
}

export default function GameTunnelPage() {
  const { t } = useTranslation();
  const toast = useDynamicIsland("network");
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const hoverColor = getHoverColor();
  const contrastText = getContrastTextColor();

  const subColor = useColorModeValue("gray.500", "gray.400");
  const headingColor = useColorModeValue("gray.800", "#ffffff");
  const borderColor = useColorModeValue("gray.200", "#333333");
  const boxBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");

  const state = useGameTunnelState();

  const [customGames, setCustomGames] = useState<{
    id: string;
    name: string;
    port: number;
    protocol: "tcp" | "udp" | "both";
  }[]>([]);
  const [hostOpen, setHostOpen] = useState(false);
  const [hostChoice, setHostChoice] = useState<GameChoice | null>(null);
  const [joinOpen, setJoinOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [diagOpen, setDiagOpen] = useState(false);
  const [guideOpen, setGuideOpen] = useState(false);
  const [preparing, setPreparing] = useState(false);

  const reloadConfig = useCallback(() => {
    invoke<ConfigView>("game_tunnel_get_config")
      .then((config) => setCustomGames(config.customGames ?? []))
      .catch(() => {});
  }, []);

  useEffect(() => {
    reloadConfig();
  }, [reloadConfig]);

  const presetChoices: GameChoice[] = useMemo(
    () =>
      GAME_TUNNEL_PRESETS.map((preset) => ({
        id: preset.id,
        name: t(`gameTunnel.presets.${preset.id}.name`),
        port: preset.port,
        protocol: preset.protocol,
        usesLanDiscovery: preset.usesLanDiscovery,
        presetId: preset.id,
      })),
    [t]
  );

  const customChoices: GameChoice[] = useMemo(
    () =>
      customGames.map((game) => ({
        id: game.id,
        name: game.name,
        port: game.port,
        protocol: game.protocol,
        usesLanDiscovery: false,
        isCustom: true,
      })),
    [customGames]
  );

  const stage = state?.stage ?? "idle";
  const role = state?.role ?? "none";
  const ready = state?.componentReady ?? false;
  const active = stage === "working" || stage === "ready";
  const downloading =
    (stage === "idle" || stage === "working") &&
    state?.downloadPercent != null &&
    state.downloadPercent < 100;

  const handlePrepare = async () => {
    if (preparing) return;
    setPreparing(true);
    try {
      await invoke("game_tunnel_prepare");
    } catch (err) {
      toast({
        title: t("gameTunnel.prepareFailed"),
        description: String(err),
        status: "error",
        duration: 5000,
        isClosable: true,
      });
    } finally {
      setPreparing(false);
    }
  };

  const handleStop = async () => {
    try {
      await invoke("game_tunnel_stop");
    } catch {
      /* ignore */
    }
  };

  const notifyActive = () =>
    toast({
      title: t("gameTunnel.errors.alreadyActive"),
      status: "info",
      duration: 3000,
      isClosable: true,
    });

  const openHostDefault = () => {
    if (active) {
      if (role === "host") {
        setHostChoice(null);
        setHostOpen(true);
      } else {
        notifyActive();
      }
      return;
    }
    setHostChoice(presetChoices[0] ?? null);
    setHostOpen(true);
  };

  const openJoin = () => {
    if (active && role !== "guest") {
      notifyActive();
      return;
    }
    setJoinOpen(true);
  };

  const pickGame = (choice: GameChoice) => {
    if (active) {
      notifyActive();
      return;
    }
    setHostChoice(choice);
    setHostOpen(true);
  };

  const pickCustom = () => {
    if (active) {
      notifyActive();
      return;
    }
    setHostChoice({
      id: "custom-new",
      name: "",
      port: 0,
      protocol: "tcp",
      usesLanDiscovery: false,
      isCustom: true,
    });
    setHostOpen(true);
  };

  // ── 顶部状态卡文案 ──
  let title = t("gameTunnel.status.idleReady");
  let detail = t("gameTunnel.status.idleReadyDesc");
  if (stage === "idle") {
    if (!ready) {
      title = t("gameTunnel.status.idleNoComponent");
      detail = t("gameTunnel.status.idleNoComponentDesc");
    }
  } else if (stage === "working") {
    title = role === "host" ? t("gameTunnel.status.workingHost") : t("gameTunnel.status.workingGuest");
    detail =
      state?.downloadText ??
      (role === "guest" && state && state.searchSeconds > 0
        ? t("gameTunnel.join.searching", { seconds: Math.round(state.searchSeconds) })
        : t("gameTunnel.status.workingDesc"));
  } else if (stage === "ready") {
    title = role === "host" ? t("gameTunnel.status.readyHost") : t("gameTunnel.status.readyGuest");
    detail = role === "host" ? t("gameTunnel.status.detailHostReady") : t("gameTunnel.status.detailGuestReady");
  } else if (stage === "failed") {
    title = t("gameTunnel.status.failed");
    detail = state?.error ?? "";
  }

  const peerParts: string[] = [];
  if (state) {
    if (state.directPeers > 0 || state.relayedPeers > 0) {
      peerParts.push(
        t("gameTunnel.status.peers", {
          direct: state.directPeers,
          relay: state.relayedPeers,
        })
      );
    }
    if (state.connectedNodes != null) {
      peerParts.push(t("gameTunnel.status.nodes", { count: state.connectedNodes }));
    }
    if (state.localNat !== "unknown") {
      peerParts.push(t("gameTunnel.status.nat", { nat: natLabel(t, state.localNat) }));
    }
  }

  const guestAddress = state ? `127.0.0.1:${state.localPort}` : "";
  const hostAddress = state ? `${state.hostAddress || "10.144.144.1"}:${state.port}` : "";
  const joinedMembers = (state?.peers ?? []).filter(
    (peer) => !peer.isLocal && peer.ipv4.trim() !== ""
  );
  const tileBg = `${activeColor}1f`;

  return (
    <Box pt={8} pb={8}>
      <PageHeader title={t("gameTunnel.title")} mb={6}>
        <LiquidGlassCard display="inline-flex" p={1} boxShadow="sm">
          <HStack spacing={1}>
            <Button
              size="xs"
              variant="ghost"
              color={headingColor}
              leftIcon={<Settings size={14} />}
              onClick={() => setSettingsOpen(true)}
            >
              {t("gameTunnel.settingsButton")}
            </Button>
            <Button
              size="xs"
              variant="ghost"
              color={headingColor}
              leftIcon={<Stethoscope size={14} />}
              onClick={() => setDiagOpen(true)}
            >
              {t("gameTunnel.diagnosticsButton")}
            </Button>
            <Button
              size="xs"
              variant="ghost"
              color={headingColor}
              leftIcon={<BookOpen size={14} />}
              onClick={() => setGuideOpen(true)}
            >
              {t("gameTunnel.guideButton")}
            </Button>
          </HStack>
        </LiquidGlassCard>
      </PageHeader>

      <VStack align="stretch" spacing={6}>
        {/* 状态卡 / 当前房间 */}
        <BlockCard>
          <HStack align="flex-start" spacing={4}>
            <Box
              w="52px"
              h="52px"
              borderRadius="xl"
              bg={tileBg}
              display="flex"
              alignItems="center"
              justifyContent="center"
              flexShrink={0}
            >
              <Waypoints size={24} color={activeColor} />
            </Box>

            <Box flex={1} minW={0}>
              <HStack spacing={2} flexWrap="wrap">
                <Text fontWeight="semibold" fontSize="md" color={headingColor}>
                  {title}
                </Text>
                {active && (
                  <Badge
                    borderRadius="full"
                    data-corner="round"
                    px={2.5}
                    py={0.5}
                    fontSize="xs"
                    bg={stage === "ready" ? activeColor : undefined}
                    color={stage === "ready" ? contrastText : headingColor}
                    border={stage === "ready" ? undefined : "1px solid"}
                    borderColor={stage === "ready" ? undefined : borderColor}
                  >
                    {stage === "ready" ? t("gameTunnel.live") : t("gameTunnel.working")}
                  </Badge>
                )}
              </HStack>
              {detail && (
                <Text fontSize="xs" color={subColor} mt={1} lineHeight="1.6">
                  {detail}
                </Text>
              )}

              {stage === "ready" && role === "host" && state?.roomCode && (
                <HStack spacing={2} mt={2} flexWrap="wrap">
                  <Text fontSize="xs" color={subColor}>
                    {t("gameTunnel.roomCode")}
                  </Text>
                  <Text fontSize="sm" fontWeight="semibold" letterSpacing="wide" userSelect="text">
                    {state.roomCode}
                  </Text>
                  <CopyButton text={state.roomCode} />
                </HStack>
              )}

              {stage === "ready" && role === "host" && state?.inviteCode && (
                <Box bg={boxBg} borderRadius="xl" p={3} mt={2}>
                  <Text fontSize="xs" color={subColor} mb={1}>
                    {t("gameTunnel.inviteCode")}
                  </Text>
                  <Text fontSize="xs" wordBreak="break-all" userSelect="text" lineHeight="1.6">
                    {state.inviteCode}
                  </Text>
                  <HStack mt={2} spacing={2} flexWrap="wrap">
                    <CopyButton
                      text={state.inviteCode}
                      label={t("gameTunnel.copyInviteCode")}
                    />
                    <CopyButton
                      text={buildInviteText(t, state)}
                      label={t("gameTunnel.copyInviteText")}
                    />
                  </HStack>
                </Box>
              )}

              {stage === "ready" && role === "host" && state && (
                <HStack spacing={2} mt={2} flexWrap="wrap">
                  <Text fontSize="xs" color={subColor}>
                    {t("gameTunnel.myAddress")}
                  </Text>
                  <Text fontSize="sm" fontWeight="semibold" userSelect="text">
                    {hostAddress}
                  </Text>
                  <CopyButton text={hostAddress} />
                </HStack>
              )}

              {stage === "ready" && role === "guest" && state && state.localPort > 0 && (
                <HStack spacing={2} mt={2} flexWrap="wrap">
                  <Text fontSize="xs" color={subColor}>
                    {t("gameTunnel.localAddress")}
                  </Text>
                  <Text fontSize="sm" fontWeight="semibold" userSelect="text">
                    {guestAddress}
                  </Text>
                  <CopyButton text={guestAddress} />
                </HStack>
              )}

              {stage === "ready" && state && (
                <Box mt={3}>
                  <Text fontSize="xs" color={subColor} mb={1.5}>
                    {role === "host"
                      ? t("gameTunnel.players", { count: joinedMembers.length })
                      : t("gameTunnel.members", { count: joinedMembers.length })}
                  </Text>
                  {joinedMembers.length > 0 ? (
                    <PeerRows peers={joinedMembers} />
                  ) : (
                    <Text fontSize="xs" color={subColor}>
                      {t("gameTunnel.playersEmpty")}
                    </Text>
                  )}
                </Box>
              )}

              {downloading && (
                <Box mt={2}>
                  <Progress
                    value={Math.max(0, state?.downloadPercent ?? 0)}
                    size="xs"
                    borderRadius="full"
                    colorScheme="green"
                    isIndeterminate={(state?.downloadPercent ?? 0) <= 0}
                  />
                  {state?.downloadText && (
                    <Text fontSize="xs" color={subColor} mt={1}>
                      {state.downloadText}
                    </Text>
                  )}
                </Box>
              )}

              {state?.warning && (
                <Text fontSize="xs" color="orange.400" mt={2}>
                  {state.warning}
                </Text>
              )}

              {peerParts.length > 0 && (
                <Text fontSize="xs" color={subColor} mt={2}>
                  {peerParts.join(" · ")}
                </Text>
              )}

              {active && (
                <Text fontSize="xs" color={subColor} mt={1.5}>
                  {t("gameTunnel.stopHint")}
                </Text>
              )}
            </Box>

            <VStack spacing={2} flexShrink={0}>
              {!active && !ready && (
                <Button
                  size="sm"
                  bg={activeColor}
                  color={contrastText}
                  _hover={{ bg: hoverColor }}
                  isLoading={preparing || downloading}
                  loadingText={t("gameTunnel.preparing")}
                  onClick={() => void handlePrepare()}
                >
                  {t("gameTunnel.prepare")}
                </Button>
              )}
              {active && (
                <Button
                  size="sm"
                  variant="outline"
                  borderColor={borderColor}
                  leftIcon={<Square size={12} />}
                  onClick={() => void handleStop()}
                >
                  {t("gameTunnel.stop")}
                </Button>
              )}
            </VStack>
          </HStack>
        </BlockCard>

        {/* 建房 / 加入 + 游戏列表：联机进行中隐藏，只保留顶部状态卡 */}
        {!active && (
          <>
            <SimpleGrid columns={{ base: 1, md: 2 }} spacing={4}>
              <BlockCard>
                <SectionTitle
                  title={t("gameTunnel.hostCard.title")}
                  desc={t("gameTunnel.hostCard.desc")}
                />
                <Text fontSize="xs" color={subColor} lineHeight="1.7">
                  {t("gameTunnel.hostCard.body")}
                </Text>
                <Button
                  size="sm"
                  w="full"
                  bg={activeColor}
                  color={contrastText}
                  _hover={{ bg: hoverColor }}
                  onClick={openHostDefault}
                >
                  {t("gameTunnel.hostCard.action")}
                </Button>
              </BlockCard>

              <BlockCard>
                <SectionTitle
                  title={t("gameTunnel.joinCard.title")}
                  desc={t("gameTunnel.joinCard.desc")}
                />
                <Text fontSize="xs" color={subColor} lineHeight="1.7">
                  {t("gameTunnel.joinCard.body")}
                </Text>
                <Button
                  size="sm"
                  w="full"
                  variant="outline"
                  borderColor={borderColor}
                  color={headingColor}
                  _hover={{ bg: boxBg }}
                  onClick={openJoin}
                >
                  {t("gameTunnel.joinCard.action")}
                </Button>
              </BlockCard>
            </SimpleGrid>

            <BlockCard>
              <HStack justify="space-between" align="center" spacing={3}>
                <SectionTitle title={t("gameTunnel.games.title")} />
                <Text fontSize="xs" color={subColor}>
                  {t("gameTunnel.games.hint")}
                </Text>
              </HStack>
              <Wrap spacing={2.5}>
                <CustomAddChip onClick={pickCustom} />
                {presetChoices.map((choice) => (
                  <GameChip key={choice.id} choice={choice} onClick={() => pickGame(choice)} />
                ))}
                {customChoices.map((choice) => (
                  <GameChip key={choice.id} choice={choice} onClick={() => pickGame(choice)} />
                ))}
              </Wrap>
            </BlockCard>
          </>
        )}
      </VStack>

      <HostDialog
        isOpen={hostOpen}
        onClose={() => setHostOpen(false)}
        choice={hostChoice}
        customChoices={customChoices}
        state={state}
      />
      <JoinDialog isOpen={joinOpen} onClose={() => setJoinOpen(false)} state={state} />
      <SettingsDialog
        isOpen={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        onSaved={reloadConfig}
      />
      <DiagnosticsDialog isOpen={diagOpen} onClose={() => setDiagOpen(false)} />
      <GuideDialog isOpen={guideOpen} onClose={() => setGuideOpen(false)} />
    </Box>
  );
}
