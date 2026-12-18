import type { Transition } from "framer-motion";
import type { HTMLMotionProps } from "framer-motion";

export const GLASS_MODAL_ENTER_TRANSITION: Transition = {
  duration: 0.26,
  ease: [0.22, 1, 0.36, 1],
};

export const GLASS_MODAL_EXIT_TRANSITION: Transition = {
  duration: 0.18,
  ease: [0.4, 0, 1, 1],
};

export const DEFAULT_MODAL_BACKDROP_BLUR = 10;
export const TRANSPARENT_MODAL_BACKDROP = "rgba(0, 0, 0, 0)";

export function getModalBackdropFilter(blur = DEFAULT_MODAL_BACKDROP_BLUR) {
  return `blur(${blur}px) saturate(1.15)`;
}

export function getOverlayFadeMotionProps(
  backgroundColor: string
): Pick<HTMLMotionProps<"div">, "initial" | "animate" | "exit"> {
  return {
    initial: { backgroundColor: TRANSPARENT_MODAL_BACKDROP },
    animate: {
      backgroundColor,
      transition: GLASS_MODAL_ENTER_TRANSITION,
    },
    exit: {
      backgroundColor: TRANSPARENT_MODAL_BACKDROP,
      transition: GLASS_MODAL_EXIT_TRANSITION,
    },
  };
}

export const GLASS_MODAL_HOLD_MOTION_PROPS = {
  initial: { opacity: 1 },
  animate: { opacity: 1, transition: GLASS_MODAL_ENTER_TRANSITION },
  exit: { opacity: 1, transition: GLASS_MODAL_EXIT_TRANSITION },
} satisfies Pick<HTMLMotionProps<"section">, "initial" | "animate" | "exit">;
