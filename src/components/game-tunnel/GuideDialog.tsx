import { useEffect, useState } from "react";
import { Box, Button, Text, VStack, useColorModeValue } from "@chakra-ui/react";
import { useTranslation } from "react-i18next";
import { CustomSelect } from "@/components/special/custom-select";
import { useThemeColor } from "@/contexts/theme-color-context";
import { GAME_TUNNEL_PRESETS } from "@/config/game-tunnel";
import { DialogShell } from "./shared";

interface GuideDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

export function GuideDialog({ isOpen, onClose }: GuideDialogProps) {
  const { t } = useTranslation();
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const hoverColor = getHoverColor();
  const contrastText = getContrastTextColor();
  const subColor = useColorModeValue("gray.500", "gray.400");
  const boxBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");

  const [presetId, setPresetId] = useState(GAME_TUNNEL_PRESETS[0].id);

  useEffect(() => {
    if (isOpen) setPresetId(GAME_TUNNEL_PRESETS[0].id);
  }, [isOpen]);

  const options = GAME_TUNNEL_PRESETS.map((p) => ({
    value: p.id,
    label: t(`gameTunnel.presets.${p.id}.name`),
  }));

  return (
    <DialogShell
      isOpen={isOpen}
      onClose={onClose}
      title={t("gameTunnel.guide.title")}
      size="lg"
      footer={
        <Button size="sm" bg={activeColor} color={contrastText} _hover={{ bg: hoverColor }} onClick={onClose}>
          {t("gameTunnel.close")}
        </Button>
      }
    >
      <VStack align="stretch" spacing={4}>
        <Box bg={boxBg} borderRadius="xl" p={3}>
          <Text fontSize="sm" fontWeight="semibold" mb={1}>
            {t("gameTunnel.guide.hostTitle")}
          </Text>
          <VStack align="stretch" spacing={1}>
            {t("gameTunnel.guide.hostSteps")
              .split("\n")
              .filter(Boolean)
              .map((line, idx) => (
                <Text key={idx} fontSize="xs" lineHeight="1.7">
                  {idx + 1}. {line}
                </Text>
              ))}
          </VStack>
          <Text fontSize="sm" fontWeight="semibold" mt={3} mb={1}>
            {t("gameTunnel.guide.guestTitle")}
          </Text>
          <VStack align="stretch" spacing={1}>
            {t("gameTunnel.guide.guestSteps")
              .split("\n")
              .filter(Boolean)
              .map((line, idx) => (
                <Text key={idx} fontSize="xs" lineHeight="1.7">
                  {idx + 1}. {line}
                </Text>
              ))}
          </VStack>
          <Text fontSize="xs" color={subColor} mt={2} lineHeight="1.7">
            {t("gameTunnel.guide.note")}
          </Text>
        </Box>

        <Box>
          <Text fontSize="xs" color={subColor} mb={1}>
            {t("gameTunnel.guide.selectGame")}
          </Text>
          <CustomSelect value={presetId} onChange={setPresetId} width="100%" options={options} />
        </Box>

        <Box bg={boxBg} borderRadius="xl" p={3}>
          <Text fontSize="sm" fontWeight="semibold">{t(`gameTunnel.presets.${presetId}.name`)}</Text>
          <Text fontSize="xs" color={subColor} mt={0.5}>
            {t(`gameTunnel.presets.${presetId}.tagline`)}
          </Text>

          <Text fontSize="xs" fontWeight="medium" mt={3} mb={1}>
            {t("gameTunnel.guide.hostTitle")} · {t(`gameTunnel.presets.${presetId}.hostAction`)}
          </Text>
          <VStack align="stretch" spacing={1}>
            {t(`gameTunnel.presets.${presetId}.hostSteps`)
              .split("\n")
              .filter(Boolean)
              .map((line, idx) => (
                <Text key={idx} fontSize="xs" lineHeight="1.7">
                  {idx + 1}. {line}
                </Text>
              ))}
          </VStack>

          <Text fontSize="xs" fontWeight="medium" mt={3} mb={1}>
            {t("gameTunnel.guide.guestTitle")} · {t(`gameTunnel.presets.${presetId}.guestEntryPoint`)}
          </Text>
          <VStack align="stretch" spacing={1}>
            {t(`gameTunnel.presets.${presetId}.guestSteps`)
              .split("\n")
              .filter(Boolean)
              .map((line, idx) => (
                <Text key={idx} fontSize="xs" lineHeight="1.7">
                  {idx + 1}. {line}
                </Text>
              ))}
          </VStack>

          {t(`gameTunnel.presets.${presetId}.note`) && (
            <Text fontSize="xs" color={subColor} mt={2} lineHeight="1.7">
              {t(`gameTunnel.presets.${presetId}.note`)}
            </Text>
          )}
        </Box>
      </VStack>
    </DialogShell>
  );
}
