import { ModalOverlay, type ModalOverlayProps } from "@chakra-ui/react";
import {
  DEFAULT_MODAL_BACKDROP_BLUR,
  getModalBackdropFilter,
  getOverlayFadeMotionProps,
} from "./modal-motion";
import { useBackground } from "@/contexts/background-context";

interface BlurredModalOverlayProps
  extends Omit<ModalOverlayProps, "backdropFilter" | "bg" | "motionProps" | "sx"> {
  blur?: number;
  overlayColor?: string;
}

export function BlurredModalOverlay({
  blur,
  overlayColor,
  ...props
}: BlurredModalOverlayProps) {
  const { liquidGlassEnabled, liquidGlassBlur } = useBackground();
  const backgroundColor = overlayColor ?? "rgba(0, 0, 0, 0.48)";
  const effectiveBlur =
    blur ?? (liquidGlassEnabled ? liquidGlassBlur : DEFAULT_MODAL_BACKDROP_BLUR);
  const backdropFilter = getModalBackdropFilter(effectiveBlur);

  return (
    <ModalOverlay
      {...props}
      bg={backgroundColor}
      backdropFilter={backdropFilter}
      sx={{ WebkitBackdropFilter: backdropFilter }}
      motionProps={getOverlayFadeMotionProps(backgroundColor)}
    />
  );
}
