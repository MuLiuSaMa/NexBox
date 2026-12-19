import React, { useEffect, useState } from "react";
import { Text, HStack, VStack, useColorModeValue, Spinner } from "@chakra-ui/react";
import { useTranslation } from "react-i18next";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { ThemeSwitch } from "@/components/special/theme-switch";
import { invoke } from "@tauri-apps/api/core";

function Windows11Icon({ color }: { color: string }) {
  return (
    <svg
      width="22"
      height="22"
      viewBox="0 0 24 24"
      fill={color}
      style={{ flexShrink: 0 }}
      aria-hidden="true"
    >
      <rect x="1.5" y="1.5" width="10" height="10" rx="0.6" />
      <rect x="12.5" y="1.5" width="10" height="10" rx="0.6" />
      <rect x="1.5" y="12.5" width="10" height="10" rx="0.6" />
      <rect x="12.5" y="12.5" width="10" height="10" rx="0.6" />
    </svg>
  );
}

export default function GameWinKeyCard() {
  const { t } = useTranslation();
  const [enabled, setEnabled] = useState(false);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);

  // react-icons 的 color 不经 Chakra 解析，必须用真实色值（token 在浅色下会退化成白色）
  const textColor = useColorModeValue("#1a202c", "#ffffff");
  const subTextColor = useColorModeValue("gray.600", "#ffffff");

  useEffect(() => {
    let mounted = true;
    (async () => {
      try {
        const v = await invoke<boolean>("get_game_win_key_status");
        if (mounted) setEnabled(v);
      } catch {
        // ignore
      } finally {
        if (mounted) setLoading(false);
      }
    })();

    // 监听设置页开关变化，保持状态同步
    const handler = (e: CustomEvent) => {
      if (mounted) setEnabled(e.detail);
    };
    window.addEventListener("game-win-key-setting-changed", handler as EventListener);
    return () => {
      mounted = false;
      window.removeEventListener("game-win-key-setting-changed", handler as EventListener);
    };
  }, []);

  const handleToggle = async (val: boolean) => {
    setBusy(true);
    try {
      await invoke("set_game_win_key_enabled", { enabled: val });
      setEnabled(val);
      // 广播事件同步设置页开关
      window.dispatchEvent(new CustomEvent("game-win-key-setting-changed", { detail: val }));
    } catch {
      // ignore
    } finally {
      setBusy(false);
    }
  };

  return (
    <LiquidGlassCard px={3} py={2} boxShadow="sm" flex="1" minW="0" maxW="full" w="full">
      {loading ? (
        <HStack spacing={2} align="center" justify="center" minH="42px">
          <Spinner size="sm" />
        </HStack>
      ) : (
        <HStack spacing={3} align="center" w="full">
          <Windows11Icon color={textColor} />
          <VStack flex="1" spacing={0.5} align="start" minW="0">
            <Text fontSize="sm" color={textColor} fontWeight="bold" noOfLines={1}>
              {t("home.gameWinKey.line1") || "游戏时"} {t("home.gameWinKey.line2") || "禁用 Win 键"}
            </Text>
            <Text fontSize="xs" color={subTextColor} noOfLines={1}>
              {t("home.gameWinKey.desc") || "运行游戏时自动屏蔽 Win 键，防止误触弹回桌面"}
            </Text>
          </VStack>
          <ThemeSwitch
            size="sm"
            isChecked={enabled}
            onChange={(e) => handleToggle(e.target.checked)}
            isDisabled={busy}
          />
        </HStack>
      )}
    </LiquidGlassCard>
  );
}
