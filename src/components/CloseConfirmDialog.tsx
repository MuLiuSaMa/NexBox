import {
  Box,
  Button,
  Checkbox,
  HStack,
  Text,
  useColorModeValue,
} from "@chakra-ui/react";
import { AnimatePresence, motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import { useEffect, useState } from "react";
import {
  GLASS_MODAL_ENTER_TRANSITION,
  GLASS_MODAL_EXIT_TRANSITION,
} from "./special/glass-modal";
import {
  getModalBackdropFilter,
  getOverlayFadeMotionProps,
} from "./special/modal-motion";
import { useBackground } from "@/contexts/background-context";
import { useThemeColor } from "@/contexts/theme-color-context";
import { hexToRgba } from "@/lib/color-utils";

interface CloseConfirmDialogProps {
  isOpen: boolean;
  onClose: () => void;
  onCloseApp: (savePreference: boolean) => void;
  onMinimizeToTray: (savePreference: boolean) => void;
}

export function CloseConfirmDialog({
  isOpen,
  onClose,
  onCloseApp,
  onMinimizeToTray,
}: CloseConfirmDialogProps) {
  const { t } = useTranslation();
  const { liquidGlassEnabled, liquidGlassBlur } = useBackground();
  const { getActiveColor, getContrastTextColor, getHoverColor } = useThemeColor();
  const [dontAskAgain, setDontAskAgain] = useState(false);

  useEffect(() => {
    if (!isOpen) setDontAskAgain(false);
  }, [isOpen]);

  const activeColor = getActiveColor();
  const contrastText = getContrastTextColor();
  const overlayBg = useColorModeValue("rgba(0, 0, 0, 0.5)", "rgba(0, 0, 0, 0.7)");
  const panelBg = useColorModeValue("#ffffff", "#1f1f1f");
  const panelBorder = useColorModeValue("#e2e8f0", "#343434");
  const titleColor = useColorModeValue("gray.900", "#ffffff");
  const textColor = useColorModeValue("gray.600", "#a0a0a0");
  const checkboxBorder = useColorModeValue("gray.400", "gray.500");
  const hoverBg = useColorModeValue("gray.100", "rgba(255, 255, 255, 0.08)");
  const overlayBackdropFilter = getModalBackdropFilter(
    liquidGlassEnabled ? liquidGlassBlur : 10
  );

  const handleMinimizeToTray = () => {
    onMinimizeToTray(dontAskAgain);
  };

  const handleCloseApp = () => {
    onCloseApp(dontAskAgain);
  };

  return (
    <AnimatePresence>
      {isOpen && (
        <div
          key="close-confirm-dialog"
          style={{
            position: "fixed",
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            zIndex: 9999,
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
          }}
        >
          <motion.div
            style={{
              position: "absolute",
              top: 0,
              left: 0,
              right: 0,
              bottom: 0,
              backdropFilter: overlayBackdropFilter,
              WebkitBackdropFilter: overlayBackdropFilter,
            }}
            {...getOverlayFadeMotionProps(overlayBg)}
            onClick={onClose}
          />

          <motion.div
            role="dialog"
            aria-modal="true"
            aria-labelledby="close-confirm-title"
            initial={{ opacity: 0, y: 8 }}
            animate={{
              opacity: 1,
              y: 0,
              transition: GLASS_MODAL_ENTER_TRANSITION,
            }}
            exit={{
              opacity: 0,
              y: 6,
              transition: GLASS_MODAL_EXIT_TRANSITION,
            }}
            style={{
              position: "relative",
              zIndex: 1,
              width: "min(92vw, 440px)",
            }}
          >
            <Box
              bg={panelBg}
              border="1px solid"
              borderColor={panelBorder}
              borderRadius="2xl"
              boxShadow="0 20px 48px rgba(0, 0, 0, 0.28)"
              p={5}
            >
              <Text
                id="close-confirm-title"
                fontSize="lg"
                fontWeight="bold"
                color={titleColor}
                textAlign="left"
              >
                {t("closeDialog.title")}
              </Text>

              <Text mt={1.5} fontSize="sm" color={textColor} textAlign="left">
                {t("closeDialog.message")}
              </Text>

              <Checkbox
                mt={4}
                isChecked={dontAskAgain}
                onChange={(e) => setDontAskAgain(e.target.checked)}
                sx={{
                  ".chakra-checkbox__control": {
                    borderColor: checkboxBorder,
                    "&[data-checked]": {
                      bg: activeColor,
                      borderColor: activeColor,
                      color: contrastText,
                    },
                  },
                  _hover: {
                    ".chakra-checkbox__control:not([data-checked])": {
                      borderColor: activeColor,
                    },
                  },
                  _focusWithin: {
                    ".chakra-checkbox__control": {
                      boxShadow: `0 0 0 3px ${hexToRgba(activeColor, 0.28)}`,
                    },
                  },
                }}
              >
                <Text fontSize="sm" color={textColor}>
                  {t("closeDialog.dontAskAgain")}
                </Text>
              </Checkbox>

              <HStack mt={4} spacing={2} justify="flex-end" flexWrap="wrap">
                <Button
                  size="sm"
                  variant="ghost"
                  color={textColor}
                  _hover={{ bg: hoverBg, color: titleColor }}
                  onClick={onClose}
                >
                  {t("closeDialog.cancel")}
                </Button>

                <Button
                  size="sm"
                  variant="outline"
                  borderColor={panelBorder}
                  color={titleColor}
                  _hover={{
                    bg: getHoverColor(),
                    borderColor: activeColor,
                  }}
                  onClick={handleMinimizeToTray}
                >
                  {t("closeDialog.minimizeToTray")}
                </Button>

                <Button
                  size="sm"
                  bg={activeColor}
                  color={contrastText}
                  _hover={{ opacity: 0.9 }}
                  _active={{ opacity: 0.8 }}
                  onClick={handleCloseApp}
                >
                  {t("closeDialog.closeApp")}
                </Button>
              </HStack>
            </Box>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
