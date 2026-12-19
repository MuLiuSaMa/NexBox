import { useEffect, useState } from "react";
import {
  Box,
  Button,
  HStack,
  Input,
  Progress,
  Text,
  VStack,
  useColorModeValue,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { CustomSelect } from "@/components/special/custom-select";
import { useThemeColor } from "@/contexts/theme-color-context";
import {
  GAME_TUNNEL_PRESETS,
  getPreset,
  type GameChoice,
  type GameTunnelState,
  type TunnelProtocol,
} from "@/config/game-tunnel";
import {
  CopyButton,
  DialogShell,
  PeerRows,
  StepList,
  buildInviteText,
  protocolLabel,
  themeFocusStyle,
} from "./shared";

interface HostDialogProps {
  isOpen: boolean;
  onClose: () => void;
  choice: GameChoice | null;
  customChoices: GameChoice[];
  state: GameTunnelState | null;
}

export function HostDialog({ isOpen, onClose, choice, customChoices, state }: HostDialogProps) {
  const { t } = useTranslation();
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const hoverColor = getHoverColor();
  const contrastText = getContrastTextColor();

  const subColor = useColorModeValue("gray.500", "gray.400");
  const textColor = useColorModeValue("gray.700", "gray.200");
  const boxBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");

  const [selectedId, setSelectedId] = useState("custom");
  const [gameName, setGameName] = useState("");
  const [port, setPort] = useState("");
  const [protocol, setProtocol] = useState<TunnelProtocol>("tcp");
  const [usesLan, setUsesLan] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const applySelection = (id: string) => {
    setSelectedId(id);
    if (id === "custom") {
      setGameName("");
      setPort("");
      setProtocol("tcp");
      setUsesLan(false);
      return;
    }
    const preset = getPreset(id);
    if (preset) {
      setGameName(t(`gameTunnel.presets.${preset.id}.name`));
      setPort(String(preset.port));
      setProtocol(preset.protocol);
      setUsesLan(preset.usesLanDiscovery);
      return;
    }
    const saved = customChoices.find((c) => c.id === id);
    if (saved) {
      setGameName(saved.name);
      setPort(saved.port > 0 ? String(saved.port) : "");
      setProtocol(saved.protocol);
      setUsesLan(saved.usesLanDiscovery);
    }
  };

  useEffect(() => {
    if (!isOpen) return;
    if (choice) {
      if (choice.presetId) applySelection(choice.presetId);
      else if (choice.id === "custom-new") applySelection("custom");
      else applySelection(choice.id);
    }
    setError(null);
    setBusy(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, choice]);

  const isRoom =
    state?.role === "host" && (state.stage === "working" || state.stage === "ready");
  const failedError =
    state?.role === "host" && state.stage === "failed" ? state.error : null;

  const handleStart = async () => {
    const portNum = Number(port);
    if (!Number.isInteger(portNum) || portNum < 1 || portNum > 65535) {
      setError(t("gameTunnel.errors.invalidPort"));
      return;
    }
    if (!gameName.trim()) {
      setError(t("gameTunnel.errors.invalidGameName"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await invoke("game_tunnel_start_host", {
        gameName: gameName.trim(),
        port: portNum,
        protocol,
        usesLanDiscovery: usesLan,
      });
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleStop = async () => {
    try {
      await invoke("game_tunnel_stop");
    } catch {
      /* 停止失败不阻塞关闭 */
    }
    onClose();
  };

  const footer = isRoom ? (
    <>
      <Button size="sm" variant="outline" onClick={() => void handleStop()}>
        {t("gameTunnel.stop")}
      </Button>
      <Button
        size="sm"
        bg={activeColor}
        color={contrastText}
        _hover={{ bg: hoverColor }}
        onClick={onClose}
      >
        {t("gameTunnel.close")}
      </Button>
    </>
  ) : (
    <>
      <Button size="sm" variant="ghost" onClick={onClose}>
        {t("gameTunnel.cancel")}
      </Button>
      <Button
        size="sm"
        bg={activeColor}
        color={contrastText}
        _hover={{ bg: hoverColor }}
        isLoading={busy || state?.stage === "working"}
        loadingText={t("gameTunnel.host.starting")}
        onClick={() => void handleStart()}
      >
        {t("gameTunnel.host.start")}
      </Button>
    </>
  );

  const presetId = getPreset(selectedId)?.id ?? null;
  const gameOptions = [
    { value: "custom", label: t("gameTunnel.games.custom") },
    ...GAME_TUNNEL_PRESETS.map((p) => ({
      value: p.id,
      label: t(`gameTunnel.presets.${p.id}.name`),
    })),
    ...customChoices.map((c) => ({ value: c.id, label: c.name })),
  ];

  return (
    <DialogShell
      isOpen={isOpen}
      onClose={onClose}
      title={t("gameTunnel.host.title")}
      size="lg"
      footer={footer}
    >
      {isRoom && state ? (
        <VStack align="stretch" spacing={4}>
          <Box>
            <Text fontWeight="semibold">{state.game || t("gameTunnel.host.roomTitle")}</Text>
            <Text fontSize="xs" color={subColor} mt={1}>
              {state.stage === "ready"
                ? t("gameTunnel.host.roomDesc")
                : t("gameTunnel.statusWorkingHost")}
            </Text>
          </Box>

          <StepList steps={state.steps} />

          {state.downloadPercent != null && state.downloadPercent < 100 && (
            <Box>
              <Progress
                value={Math.max(0, state.downloadPercent)}
                size="sm"
                borderRadius="full"
                colorScheme="green"
                isIndeterminate={state.downloadPercent <= 0}
              />
              {state.downloadText && (
                <Text fontSize="xs" color={subColor} mt={1}>
                  {state.downloadText}
                </Text>
              )}
            </Box>
          )}

          {state.stage === "ready" && state.roomCode && (
            <>
              <Box bg={boxBg} borderRadius="xl" p={3}>
                <Text fontSize="xs" color={subColor} mb={1}>
                  {t("gameTunnel.roomCode")}
                </Text>
                <HStack justify="space-between" spacing={2}>
                  <Text fontSize="md" fontWeight="semibold" letterSpacing="wide" userSelect="text">
                    {state.roomCode}
                  </Text>
                  <CopyButton text={state.roomCode} />
                </HStack>
              </Box>

              {state.inviteCode && (
                <Box bg={boxBg} borderRadius="xl" p={3}>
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

              <Text fontSize="xs" color={subColor} lineHeight="1.7">
                {t("gameTunnel.host.inviteHint")}
              </Text>
            </>
          )}

          {state.warning && (
            <Text fontSize="xs" color="orange.400">
              {state.warning}
            </Text>
          )}

          {state.peers.length > 0 && (
            <Box>
              <Text fontSize="xs" color={subColor} mb={1.5}>
                {t("gameTunnel.peer.title")}
              </Text>
              <PeerRows peers={state.peers} />
            </Box>
          )}
        </VStack>
      ) : (
        <VStack align="stretch" spacing={4}>
          <Box>
            <Text fontSize="xs" color={subColor} mb={1}>
              {t("gameTunnel.host.selectGame")}
            </Text>
            <CustomSelect
              value={selectedId}
              onChange={applySelection}
              width="100%"
              options={gameOptions}
            />
          </Box>

          {presetId ? (
            <Box>
              <Text fontWeight="semibold">{t(`gameTunnel.presets.${presetId}.name`)}</Text>
              <Text fontSize="xs" color={subColor} mt={0.5}>
                {t(`gameTunnel.presets.${presetId}.tagline`)}
              </Text>
            </Box>
          ) : (
            <Box>
              <Text fontSize="xs" color={subColor} mb={1}>
                {t("gameTunnel.host.gameName")}
              </Text>
              <Input
                size="sm"
                borderRadius="lg"
                value={gameName}
                onChange={(e) => setGameName(e.target.value)}
                placeholder={t("gameTunnel.host.gameNamePlaceholder")}
                _focus={themeFocusStyle(activeColor)}
              />
            </Box>
          )}

          <HStack spacing={3} align="flex-end">
            <Box flex={1}>
              <Text fontSize="xs" color={subColor} mb={1}>
                {t("gameTunnel.host.port")}
              </Text>
              <Input
                size="sm"
                borderRadius="lg"
                value={port}
                onChange={(e) => setPort(e.target.value.replace(/[^\d]/g, ""))}
                inputMode="numeric"
                placeholder="25565"
                _focus={themeFocusStyle(activeColor)}
              />
            </Box>
            <Box w="140px">
              <Text fontSize="xs" color={subColor} mb={1}>
                {t("gameTunnel.host.protocol")}
              </Text>
              <CustomSelect
                value={protocol}
                onChange={(v) => setProtocol(v as TunnelProtocol)}
                width="100%"
                options={(
                  ["tcp", "udp", "both"] as TunnelProtocol[]
                ).map((p) => ({ value: p, label: protocolLabel(t, p) }))}
              />
            </Box>
          </HStack>

          <Text fontSize="xs" color={subColor}>
            {t("gameTunnel.host.portHint")}
          </Text>

          {presetId && (
            <Box bg={boxBg} borderRadius="xl" p={3}>
              <Text fontSize="xs" color={subColor} mb={1}>
                {t("gameTunnel.host.stepsTitle")}
              </Text>
              <Text fontSize="xs" fontWeight="medium" color={textColor}>
                {t(`gameTunnel.presets.${presetId}.hostAction`)}
              </Text>
              <VStack align="stretch" spacing={1} mt={2}>
                {t(`gameTunnel.presets.${presetId}.hostSteps`)
                  .split("\n")
                  .filter(Boolean)
                  .map((line, idx) => (
                    <Text key={idx} fontSize="xs" color={textColor} lineHeight="1.6">
                      {idx + 1}. {line}
                    </Text>
                  ))}
              </VStack>
              {t(`gameTunnel.presets.${presetId}.note`) && (
                <Text fontSize="xs" color={subColor} mt={2}>
                  {t(`gameTunnel.presets.${presetId}.note`)}
                </Text>
              )}
            </Box>
          )}

          {(error || failedError) && (
            <Text fontSize="xs" color="red.400">
              {error || failedError}
            </Text>
          )}
        </VStack>
      )}
    </DialogShell>
  );
}
