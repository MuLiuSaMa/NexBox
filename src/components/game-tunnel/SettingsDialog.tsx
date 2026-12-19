import { useEffect, useState } from "react";
import { ThemeSwitch } from "@/components/special/theme-switch";
import {
  Box,
  Button,
  Divider,
  HStack,
  IconButton,
  Input,
  Text,
  Textarea,
  VStack,
  useColorModeValue,
} from "@chakra-ui/react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import { Plus, Trash2 } from "lucide-react";
import { CustomSelect } from "@/components/special/custom-select";
import { useDynamicIsland } from "@/components/ui/dynamic-island";
import { useThemeColor } from "@/contexts/theme-color-context";
import type {
  ConfigView,
  CustomGame,
  GameTunnelSettings,
  TunnelProtocol,
} from "@/config/game-tunnel";
import { DialogShell, protocolLabel, themeFocusStyle } from "./shared";

interface SettingsDialogProps {
  isOpen: boolean;
  onClose: () => void;
  onSaved?: () => void;
}

const DEFAULT_SETTINGS: GameTunnelSettings = {
  lastPresetId: null,
  lastPort: 0,
  allowRelay: true,
  hideAddress: false,
  usePublicNodes: true,
  customNodes: null,
  shareWithLan: false,
  localPort: 0,
  searchTimeoutSeconds: 60,
  autoFirewall: true,
};

function SwitchRow({
  title,
  desc,
  checked,
  onChange,
}: {
  title: string;
  desc?: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  const subColor = useColorModeValue("gray.500", "gray.400");
  const activeColor = useThemeColor().getActiveColor();
  return (
    <HStack justify="space-between" align="center" spacing={4} py={2}>
      <Box flex={1} minW={0}>
        <Text fontSize="sm" fontWeight="medium">
          {title}
        </Text>
        {desc ? (
          <Text fontSize="xs" color={subColor} mt={0.5}>
            {desc}
          </Text>
        ) : null}
      </Box>
      <ThemeSwitch
        isChecked={checked}
        onChange={(e) => onChange(e.target.checked)}
        size="md"
        flexShrink={0}
        sx={{ "& .chakra-switch__track[data-checked]": { bg: activeColor } }}
      />
    </HStack>
  );
}

function NumberRow({
  title,
  desc,
  value,
  onChange,
  width = "140px",
}: {
  title: string;
  desc?: string;
  value: string;
  onChange: (value: string) => void;
  width?: string;
}) {
  const subColor = useColorModeValue("gray.500", "gray.400");
  const activeColor = useThemeColor().getActiveColor();
  return (
    <HStack justify="space-between" align="center" spacing={4} py={2}>
      <Box flex={1} minW={0}>
        <Text fontSize="sm" fontWeight="medium">
          {title}
        </Text>
        {desc ? (
          <Text fontSize="xs" color={subColor} mt={0.5}>
            {desc}
          </Text>
        ) : null}
      </Box>
      <Input
        size="sm"
        borderRadius="lg"
        w={width}
        flexShrink={0}
        value={value}
        inputMode="numeric"
        onChange={(e) => onChange(e.target.value.replace(/[^\d]/g, ""))}
        _focus={themeFocusStyle(activeColor)}
      />
    </HStack>
  );
}

export function SettingsDialog({ isOpen, onClose, onSaved }: SettingsDialogProps) {
  const { t } = useTranslation();
  const toast = useDynamicIsland("network");
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const hoverColor = getHoverColor();
  const contrastText = getContrastTextColor();
  const subColor = useColorModeValue("gray.500", "gray.400");
  const boxBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");

  const [settings, setSettings] = useState<GameTunnelSettings>(DEFAULT_SETTINGS);
  const [customGames, setCustomGames] = useState<CustomGame[]>([]);
  const [customNodes, setCustomNodes] = useState("");
  const [localPort, setLocalPort] = useState("0");
  const [searchTimeout, setSearchTimeout] = useState("60");
  const [newName, setNewName] = useState("");
  const [newPort, setNewPort] = useState("");
  const [newProtocol, setNewProtocol] = useState<TunnelProtocol>("tcp");
  const [newNote, setNewNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    try {
      const config = await invoke<ConfigView>("game_tunnel_get_config");
      setSettings(config.settings);
      setCustomNodes(config.settings.customNodes ?? "");
      setLocalPort(String(config.settings.localPort ?? 0));
      setSearchTimeout(String(config.settings.searchTimeoutSeconds ?? 60));
      setCustomGames(config.customGames ?? []);
      setError(null);
    } catch (err) {
      setError(String(err));
    }
  };

  useEffect(() => {
    if (isOpen) {
      void load();
    }
  }, [isOpen]);

  const protocolOptions = (["tcp", "udp", "both"] as TunnelProtocol[]).map((p) => ({
    value: p,
    label: protocolLabel(t, p),
  }));

  const handleAddGame = () => {
    const name = newName.trim();
    const port = Number(newPort);
    if (!name || !Number.isInteger(port) || port < 1 || port > 65535) {
      setError(t("gameTunnel.errors.invalidCustomGame"));
      return;
    }
    setCustomGames((prev) => [
      ...prev,
      {
        id: `custom-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
        name,
        port,
        protocol: newProtocol,
        note: newNote.trim(),
      },
    ]);
    setNewName("");
    setNewPort("");
    setNewNote("");
    setNewProtocol("tcp");
    setError(null);
  };

  const handleSave = async () => {
    const port = Number(localPort);
    const timeout = Number(searchTimeout);
    if (!Number.isInteger(port) || port < 0 || port > 65535) {
      setError(t("gameTunnel.errors.invalidPort"));
      return;
    }
    if (!Number.isInteger(timeout) || timeout < 1 || timeout > 600) {
      setError(t("gameTunnel.errors.invalidTimeout"));
      return;
    }
    setBusy(true);
    setError(null);
    const next: GameTunnelSettings = {
      ...settings,
      customNodes: customNodes.trim() ? customNodes.trim() : null,
      localPort: port,
      searchTimeoutSeconds: timeout,
    };
    try {
      await invoke("game_tunnel_save_settings", { settings: next });
      await invoke("game_tunnel_save_custom_games", { games: customGames });
      toast({
        title: t("gameTunnel.settings.saved"),
        status: "success",
        duration: 2500,
      });
      onSaved?.();
      onClose();
    } catch (err) {
      setError(`${t("gameTunnel.settings.saveFailed")}: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleRemoveFirewall = async () => {
    try {
      const message = await invoke<string>("game_tunnel_remove_firewall_rules");
      toast({ title: message, status: "success", duration: 3000 });
    } catch (err) {
      toast({ title: String(err), status: "error", duration: 4000 });
    }
  };

  const handleUninstall = async () => {
    try {
      await invoke("game_tunnel_uninstall_component");
      toast({ title: t("gameTunnel.settings.uninstallDone"), status: "success", duration: 3000 });
    } catch (err) {
      toast({ title: String(err), status: "error", duration: 4000 });
    }
  };

  const renderCustomGameRow = (game: CustomGame) => (
    <HStack key={game.id} justify="space-between" px={3} py={2} borderRadius="lg" bg={boxBg} spacing={2}>
      <Box minW={0} flex={1}>
        <Text fontSize="sm" fontWeight="medium" noOfLines={1}>
          {game.name}
        </Text>
        <Text fontSize="xs" color={subColor} noOfLines={1}>
          {game.port} · {protocolLabel(t, game.protocol)}
          {game.note ? ` · ${game.note}` : ""}
        </Text>
      </Box>
      <IconButton
        aria-label={t("gameTunnel.settings.deleteGame")}
        icon={<Trash2 size={14} />}
        size="sm"
        variant="ghost"
        onClick={() => setCustomGames((prev) => prev.filter((g) => g.id !== game.id))}
      />
    </HStack>
  );

  return (
    <DialogShell
      isOpen={isOpen}
      onClose={onClose}
      title={t("gameTunnel.settings.title")}
      size="xl"
      footer={
        <>
          <Button size="sm" variant="ghost" onClick={onClose}>
            {t("gameTunnel.cancel")}
          </Button>
          <Button
            size="sm"
            bg={activeColor}
            color={contrastText}
            _hover={{ bg: hoverColor }}
            isLoading={busy}
            onClick={() => void handleSave()}
          >
            {t("gameTunnel.settings.save")}
          </Button>
        </>
      }
    >
      <VStack align="stretch" spacing={4}>
        <VStack align="stretch" spacing={0}>
          <SwitchRow
            title={t("gameTunnel.settings.allowRelay")}
            desc={t("gameTunnel.settings.allowRelayDesc")}
            checked={settings.allowRelay}
            onChange={(v) => setSettings((s) => ({ ...s, allowRelay: v }))}
          />
          <Divider />
          <SwitchRow
            title={t("gameTunnel.settings.hideAddress")}
            desc={t("gameTunnel.settings.hideAddressDesc")}
            checked={settings.hideAddress}
            onChange={(v) => setSettings((s) => ({ ...s, hideAddress: v }))}
          />
          <Divider />
          <SwitchRow
            title={t("gameTunnel.settings.usePublicNodes")}
            desc={t("gameTunnel.settings.usePublicNodesDesc")}
            checked={settings.usePublicNodes}
            onChange={(v) => setSettings((s) => ({ ...s, usePublicNodes: v }))}
          />
          <Box py={2}>
            <Text fontSize="sm" fontWeight="medium" mb={1}>
              {t("gameTunnel.settings.customNodes")}
            </Text>
            <Textarea
              rows={2}
              borderRadius="xl"
              fontSize="sm"
              value={customNodes}
              onChange={(e) => setCustomNodes(e.target.value)}
              placeholder={t("gameTunnel.settings.customNodesPlaceholder")}
              _focus={themeFocusStyle(activeColor)}
            />
          </Box>
          <Divider />
          <SwitchRow
            title={t("gameTunnel.settings.autoFirewall")}
            desc={t("gameTunnel.settings.autoFirewallDesc")}
            checked={settings.autoFirewall}
            onChange={(v) => setSettings((s) => ({ ...s, autoFirewall: v }))}
          />
          <Divider />
          <SwitchRow
            title={t("gameTunnel.settings.shareWithLan")}
            desc={t("gameTunnel.settings.shareWithLanDesc")}
            checked={settings.shareWithLan}
            onChange={(v) => setSettings((s) => ({ ...s, shareWithLan: v }))}
          />
          <Divider />
          <NumberRow
            title={t("gameTunnel.settings.localPort")}
            desc={t("gameTunnel.settings.localPortDesc")}
            value={localPort}
            onChange={setLocalPort}
          />
          <Divider />
          <NumberRow
            title={t("gameTunnel.settings.searchTimeout")}
            desc={t("gameTunnel.settings.searchTimeoutDesc")}
            value={searchTimeout}
            onChange={setSearchTimeout}
          />
        </VStack>

        <Box>
          <Text fontSize="sm" fontWeight="semibold" mb={2}>
            {t("gameTunnel.settings.customGames")}
          </Text>
          <VStack align="stretch" spacing={2}>
            {customGames.length === 0 ? (
              <Text fontSize="xs" color={subColor}>
                {t("gameTunnel.settings.customGamesEmpty")}
              </Text>
            ) : (
              customGames.map(renderCustomGameRow)
            )}
          </VStack>
          <Box mt={3} p={3} borderRadius="xl" bg={boxBg}>
            <HStack spacing={2} align="flex-end">
              <Box flex={1} minW={0}>
                <Text fontSize="xs" color={subColor} mb={1}>
                  {t("gameTunnel.settings.customGameName")}
                </Text>
                <Input
                  size="sm"
                  borderRadius="lg"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  _focus={themeFocusStyle(activeColor)}
                />
              </Box>
              <Box w="90px">
                <Text fontSize="xs" color={subColor} mb={1}>
                  {t("gameTunnel.settings.customGamePort")}
                </Text>
                <Input
                  size="sm"
                  borderRadius="lg"
                  value={newPort}
                  inputMode="numeric"
                  onChange={(e) => setNewPort(e.target.value.replace(/[^\d]/g, ""))}
                  _focus={themeFocusStyle(activeColor)}
                />
              </Box>
              <Box w="110px">
                <Text fontSize="xs" color={subColor} mb={1}>
                  {t("gameTunnel.host.protocol")}
                </Text>
                <CustomSelect
                  value={newProtocol}
                  onChange={(v) => setNewProtocol(v as TunnelProtocol)}
                  width="100%"
                  options={protocolOptions}
                />
              </Box>
            </HStack>
            <HStack spacing={2} mt={2}>
              <Input
                size="sm"
                borderRadius="lg"
                flex={1}
                value={newNote}
                placeholder={t("gameTunnel.settings.customGameNote")}
                onChange={(e) => setNewNote(e.target.value)}
                _focus={themeFocusStyle(activeColor)}
              />
              <Button
                size="sm"
                variant="outline"
                leftIcon={<Plus size={14} />}
                onClick={handleAddGame}
              >
                {t("gameTunnel.settings.addGame")}
              </Button>
            </HStack>
          </Box>
        </Box>

        {error && (
          <Text fontSize="xs" color="red.400">
            {error}
          </Text>
        )}

        <Divider />
        <HStack spacing={2} flexWrap="wrap">
          <Button size="xs" variant="outline" onClick={() => void handleRemoveFirewall()}>
            {t("gameTunnel.settings.removeFirewall")}
          </Button>
          <Button
            size="xs"
            variant="outline"
            colorScheme="red"
            onClick={() => void handleUninstall()}
          >
            {t("gameTunnel.settings.uninstall")}
          </Button>
        </HStack>
        <Text fontSize="xs" color={subColor}>
          {t("gameTunnel.settings.uninstallDesc")}
        </Text>
      </VStack>
    </DialogShell>
  );
}
