import { useEffect, useState } from "react";
import {
  Box,
  Button,
  HStack,
  Input,
  Spinner,
  Text,
  VStack,
  useColorModeValue,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { useDynamicIsland } from "@/components/ui/dynamic-island";
import { useThemeColor } from "@/contexts/theme-color-context";
import type { DiagnosticsView, PortProbe } from "@/config/game-tunnel";
import { DialogShell, PeerRows, natLabel, protocolLabel, themeFocusStyle } from "./shared";

interface DiagnosticsDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

export function DiagnosticsDialog({ isOpen, onClose }: DiagnosticsDialogProps) {
  const { t } = useTranslation();
  const toast = useDynamicIsland("network");
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const hoverColor = getHoverColor();
  const contrastText = getContrastTextColor();
  const subColor = useColorModeValue("gray.500", "gray.400");
  const boxBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");

  const [data, setData] = useState<DiagnosticsView | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [probePort, setProbePort] = useState("");
  const [probe, setProbe] = useState<PortProbe | null>(null);
  const [probeBusy, setProbeBusy] = useState(false);
  const [probeError, setProbeError] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    setError(null);
    try {
      const view = await invoke<DiagnosticsView>("game_tunnel_diagnostics");
      setData(view);
      setProbePort((current) => {
        if (current) return current;
        if (view.session.localPort > 0) return String(view.session.localPort);
        if (view.session.port > 0) return String(view.session.port);
        return "";
      });
    } catch (err) {
      setError(t("gameTunnel.diag.loadFailed", { error: String(err) }));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!isOpen) return;
    setProbe(null);
    setProbeError(null);
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen]);

  const handleProbe = async () => {
    const port = Number(probePort);
    if (!Number.isInteger(port) || port < 1 || port > 65535) {
      setProbeError(t("gameTunnel.errors.invalidPort"));
      return;
    }
    setProbeBusy(true);
    setProbeError(null);
    try {
      setProbe(await invoke<PortProbe>("game_tunnel_probe_port", { port }));
    } catch (err) {
      setProbeError(t("gameTunnel.diag.probeFailed", { error: String(err) }));
    } finally {
      setProbeBusy(false);
    }
  };

  const buildReport = (): string => {
    if (!data) return "";
    const lines: string[] = [];
    lines.push(`[组件] EasyTier ${data.component.version} ${data.component.arch} ${data.component.ready ? "ok" : "missing"}`);
    lines.push(`[组件路径] ${data.component.installDir}`);
    const session = data.session;
    lines.push(`[会话] role=${session.role} stage=${session.stage} game=${session.game} port=${session.port} localPort=${session.localPort} protocol=${session.protocol}`);
    if (session.roomCode) lines.push(`[房间码] ${session.roomCode}`);
    if (session.warning) lines.push(`[警告] ${session.warning}`);
    if (session.error) lines.push(`[错误] ${session.error}`);
    lines.push(`[对端] direct=${session.directPeers} relay=${session.relayedPeers} nodes=${session.connectedNodes ?? "?"} nat=${session.localNat}`);
    for (const peer of session.peers) {
      const kind = peer.isLocal ? "local" : !peer.ipv4 ? "node" : peer.isDirect ? "direct" : "relay";
      lines.push(`  ${peer.hostname} ${peer.ipv4} ${kind} ${peer.latencyMs != null ? `${peer.latencyMs.toFixed(0)}ms` : ""} ${peer.tunnel}`);
    }
    lines.push(`[防火墙] ${data.firewallRulePresent ? "rule present" : "rule missing"}`);
    if (probe) {
      lines.push(`[端口探测] ${probe.port} tcpListen=${probe.tcpListening} udpListen=${probe.udpListening} tcpConnect=${probe.tcpConnectable}`);
    }
    if (data.recentLog.length > 0) {
      lines.push("[组件输出]");
      lines.push(...data.recentLog.slice(-40));
    }
    return lines.join("\n");
  };

  const handleCopyReport = () => {
    const report = buildReport();
    if (!report) return;
    navigator.clipboard
      ?.writeText(report)
      .then(() => toast({ title: t("gameTunnel.diag.copyDone"), status: "success", duration: 2000 }))
      .catch(() => {});
  };

  const session = data?.session;

  return (
    <DialogShell
      isOpen={isOpen}
      onClose={onClose}
      title={t("gameTunnel.diag.title")}
      size="lg"
      footer={
        <>
          <Button size="sm" variant="ghost" onClick={onClose}>
            {t("gameTunnel.close")}
          </Button>
          <Button size="sm" variant="outline" onClick={handleCopyReport} isDisabled={!data}>
            {t("gameTunnel.diag.copyReport")}
          </Button>
          <Button
            size="sm"
            bg={activeColor}
            color={contrastText}
            _hover={{ bg: hoverColor }}
            isLoading={loading}
            onClick={() => void load()}
          >
            {t("gameTunnel.diag.refresh")}
          </Button>
        </>
      }
    >
      {loading && !data ? (
        <HStack justify="center" py={10}>
          <Spinner color={activeColor} />
        </HStack>
      ) : error ? (
        <Text fontSize="sm" color="red.400">
          {error}
        </Text>
      ) : data ? (
        <VStack align="stretch" spacing={4}>
          <Box bg={boxBg} borderRadius="xl" p={3}>
            <Text fontSize="xs" color={subColor} mb={1}>
              {t("gameTunnel.diag.component")}
            </Text>
            {data.component.ready ? (
              <>
                <Text fontSize="sm" fontWeight="medium">
                  {t("gameTunnel.diag.componentReady", {
                    version: data.component.version,
                    arch: data.component.arch,
                  })}
                </Text>
                <Text fontSize="xs" color={subColor} wordBreak="break-all" mt={1}>
                  {data.component.installDir}
                </Text>
              </>
            ) : (
              <Text fontSize="sm">{t("gameTunnel.diag.componentMissing")}</Text>
            )}
          </Box>

          <Box bg={boxBg} borderRadius="xl" p={3}>
            <Text fontSize="xs" color={subColor} mb={1}>
              {t("gameTunnel.diag.session")}
            </Text>
            {!session || session.role === "none" || session.stage === "idle" ? (
              <Text fontSize="sm">{t("gameTunnel.diag.noSession")}</Text>
            ) : (
              <VStack align="stretch" spacing={1}>
                <Text fontSize="sm" fontWeight="medium">
                  {session.role === "host"
                    ? t("gameTunnel.diag.roleHost")
                    : t("gameTunnel.diag.roleGuest")}
                  {session.game ? ` · ${session.game}` : ""}
                </Text>
                <Text fontSize="xs" color={subColor}>
                  {t("gameTunnel.diag.sessionLine", {
                    port: session.port,
                    localPort: session.localPort || "-",
                    protocol: protocolLabel(t, session.protocol),
                  })}
                </Text>
                <Text fontSize="xs" color={subColor}>
                  {t("gameTunnel.diag.peerSummary", {
                    direct: session.directPeers,
                    relay: session.relayedPeers,
                    nodes: session.connectedNodes ?? "-",
                    nat: natLabel(t, session.localNat),
                  })}
                </Text>
                {session.error && (
                  <Text fontSize="xs" color="red.400">
                    {session.error}
                  </Text>
                )}
                {session.warning && (
                  <Text fontSize="xs" color="orange.400">
                    {session.warning}
                  </Text>
                )}
              </VStack>
            )}
          </Box>

          {session && session.peers.length > 0 && (
            <Box bg={boxBg} borderRadius="xl" p={3}>
              <Text fontSize="xs" color={subColor} mb={1.5}>
                {t("gameTunnel.diag.peers")}
              </Text>
              <PeerRows peers={session.peers} />
            </Box>
          )}

          <Box bg={boxBg} borderRadius="xl" p={3}>
            <Text fontSize="xs" color={subColor} mb={1.5}>
              {t("gameTunnel.diag.probe")}
            </Text>
            <HStack spacing={2}>
              <Input
                size="sm"
                borderRadius="lg"
                value={probePort}
                placeholder={t("gameTunnel.diag.probePlaceholder")}
                inputMode="numeric"
                onChange={(e) => setProbePort(e.target.value.replace(/[^\d]/g, ""))}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void handleProbe();
                }}
                _focus={themeFocusStyle(activeColor)}
              />
              <Button
                size="sm"
                variant="outline"
                flexShrink={0}
                isLoading={probeBusy}
                onClick={() => void handleProbe()}
              >
                {t("gameTunnel.diag.probeButton")}
              </Button>
            </HStack>
            {probeError && (
              <Text fontSize="xs" color="red.400" mt={2}>
                {probeError}
              </Text>
            )}
            {probe && (
              <VStack align="stretch" spacing={1} mt={2}>
                <Text fontSize="xs">
                  {t("gameTunnel.diag.tcpListen")}：{probe.tcpListening ? t("gameTunnel.diag.yes") : t("gameTunnel.diag.no")}
                </Text>
                <Text fontSize="xs">
                  {t("gameTunnel.diag.udpListen")}：{probe.udpListening ? t("gameTunnel.diag.yes") : t("gameTunnel.diag.no")}
                </Text>
                <Text fontSize="xs">
                  {t("gameTunnel.diag.tcpConnect")}：{probe.tcpConnectable ? t("gameTunnel.diag.yes") : t("gameTunnel.diag.no")}
                </Text>
              </VStack>
            )}
          </Box>

          <Box bg={boxBg} borderRadius="xl" p={3}>
            <Text fontSize="xs" color={subColor} mb={1}>
              {t("gameTunnel.diag.firewall")}
            </Text>
            <Text fontSize="sm">
              {data.firewallRulePresent
                ? t("gameTunnel.diag.firewallPresent")
                : t("gameTunnel.diag.firewallMissing")}
            </Text>
          </Box>

          <Box bg={boxBg} borderRadius="xl" p={3}>
            <Text fontSize="xs" color={subColor} mb={1}>
              {t("gameTunnel.diag.log")}
            </Text>
            {data.recentLog.length > 0 ? (
              <Box maxH="140px" overflowY="auto">
                {data.recentLog.slice(-60).map((line, idx) => (
                  <Text key={idx} fontSize="xs" color={subColor} lineHeight="1.6" wordBreak="break-all">
                    {line}
                  </Text>
                ))}
              </Box>
            ) : (
              <Text fontSize="sm">{t("gameTunnel.diag.logEmpty")}</Text>
            )}
          </Box>
        </VStack>
      ) : null}
    </DialogShell>
  );
}
