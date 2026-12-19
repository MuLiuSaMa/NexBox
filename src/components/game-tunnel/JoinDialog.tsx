import { useEffect, useState } from "react";
import {
  Box,
  Button,
  HStack,
  Progress,
  Text,
  Textarea,
  VStack,
  useColorModeValue,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { useThemeColor } from "@/contexts/theme-color-context";
import type { GameTunnelState } from "@/config/game-tunnel";
import { CopyButton, DialogShell, PeerRows, StepList, themeFocusStyle } from "./shared";

interface JoinDialogProps {
  isOpen: boolean;
  onClose: () => void;
  state: GameTunnelState | null;
}

export function JoinDialog({ isOpen, onClose, state }: JoinDialogProps) {
  const { t } = useTranslation();
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const hoverColor = getHoverColor();
  const contrastText = getContrastTextColor();

  const subColor = useColorModeValue("gray.500", "gray.400");
  const boxBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");

  const [inviteText, setInviteText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    setError(null);
    setBusy(false);
  }, [isOpen]);

  const isSession =
    state?.role === "guest" && (state.stage === "working" || state.stage === "ready");
  const failedError =
    state?.role === "guest" && state.stage === "failed" ? state.error : null;

  const handleJoin = async () => {
    if (!inviteText.trim()) {
      setError(t("gameTunnel.errors.emptyInvite"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await invoke("game_tunnel_start_join", { inviteText: inviteText.trim() });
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
      /* ignore */
    }
    onClose();
  };

  const footer = isSession ? (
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
        loadingText={t("gameTunnel.join.joining")}
        onClick={() => void handleJoin()}
      >
        {t("gameTunnel.join.action")}
      </Button>
    </>
  );

  const address = `127.0.0.1:${state?.localPort ?? 0}`;

  return (
    <DialogShell
      isOpen={isOpen}
      onClose={onClose}
      title={t("gameTunnel.join.title")}
      size="lg"
      footer={footer}
    >
      {isSession && state ? (
        <VStack align="stretch" spacing={4}>
          <Box>
            <Text fontWeight="semibold">{state.game || t("gameTunnel.join.sessionTitle")}</Text>
            <Text fontSize="xs" color={subColor} mt={1}>
              {state.stage === "ready"
                ? t("gameTunnel.join.resultDesc")
                : t("gameTunnel.statusWorkingGuest")}
            </Text>
          </Box>

          <StepList steps={state.steps} />

          {state.stage === "working" && (
            <Text fontSize="xs" color={subColor}>
              {t("gameTunnel.join.searching", {
                seconds: Math.round(state.searchSeconds),
              })}
            </Text>
          )}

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

          {state.stage === "ready" && state.localPort > 0 && (
            <>
              <Box bg={boxBg} borderRadius="xl" p={3}>
                <Text fontSize="xs" color={subColor} mb={1}>
                  {t("gameTunnel.localAddress")}
                </Text>
                <HStack justify="space-between" spacing={2}>
                  <Text fontSize="md" fontWeight="semibold" userSelect="text">
                    {address}
                  </Text>
                  <CopyButton text={address} />
                </HStack>
                <Text fontSize="xs" color={subColor} mt={1.5}>
                  {t("gameTunnel.join.localPortHint", {
                    port: state.localPort,
                    hostPort: state.port,
                  })}
                </Text>
              </Box>

              <Text fontSize="xs" color={subColor} lineHeight="1.7">
                {state.usesLanDiscovery
                  ? t("gameTunnel.join.enterLanHint", { address })
                  : t("gameTunnel.join.enterDirectHint", { address })}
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
          <Textarea
            value={inviteText}
            onChange={(e) => {
              setInviteText(e.target.value);
              if (error) setError(null);
            }}
            placeholder={t("gameTunnel.join.placeholder")}
            rows={4}
            borderRadius="xl"
            fontSize="sm"
            _focus={themeFocusStyle(activeColor)}
          />
          <Text fontSize="xs" color={subColor} lineHeight="1.7">
            {t("gameTunnel.join.hint")}
          </Text>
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
