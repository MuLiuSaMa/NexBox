"use client";

import {
  ModalOverlay as ChakraModalOverlay,
  type ModalOverlayProps,
} from "@chakra-ui/react";
import { forwardRef, type ElementRef } from "react";
import { useBackground } from "@/contexts/background-context";
import {
  DEFAULT_MODAL_BACKDROP_BLUR,
  GLASS_MODAL_ENTER_TRANSITION,
  GLASS_MODAL_EXIT_TRANSITION,
  getModalBackdropFilter,
  getOverlayFadeMotionProps,
} from "./modal-motion";

export { GLASS_MODAL_ENTER_TRANSITION, GLASS_MODAL_EXIT_TRANSITION };

type ModalOverlayRef = ElementRef<typeof ChakraModalOverlay>;

function getOverlayColor(bg: ModalOverlayProps["bg"]) {
  return typeof bg === "string" && /^(#|rgb|hsl)/i.test(bg)
    ? bg
    : "rgba(0, 0, 0, 0.48)";
}

/** 背景模糊保持固定，只淡入淡出遮罩底色；弹窗内容本身保持实色。 */
export const GlassModalOverlay = forwardRef<ModalOverlayRef, ModalOverlayProps>(
  function GlassModalOverlay({ motionProps: _motionProps, bg, sx, ...props }, ref) {
    const { liquidGlassEnabled, liquidGlassBlur } = useBackground();
    const backdropFilter = getModalBackdropFilter(
      liquidGlassEnabled ? liquidGlassBlur : DEFAULT_MODAL_BACKDROP_BLUR
    );
    const backgroundColor = getOverlayColor(bg);

    return (
      <ChakraModalOverlay
        ref={ref}
        {...props}
        bg={backgroundColor}
        backdropFilter={backdropFilter}
        sx={{ ...sx, WebkitBackdropFilter: backdropFilter }}
        motionProps={getOverlayFadeMotionProps(backgroundColor)}
      />
    );
  }
);
