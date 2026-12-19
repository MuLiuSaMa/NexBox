"use client";

import { useState, useCallback } from "react";

interface GlowEffectResult {
  mouseX: number;
  mouseY: number;
  isHovering: boolean;
  handleMouseMove: (e: React.MouseEvent<HTMLElement>) => void;
  handleMouseLeave: () => void;
  handleMouseEnter: () => void;
}

export function useGlowEffect(): GlowEffectResult {
  const [mouseX, setMouseX] = useState(50);
  const [mouseY, setMouseY] = useState(50);
  const [isHovering, setIsHovering] = useState(false);

  const handleMouseMove = useCallback((e: React.MouseEvent<HTMLElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = ((e.clientX - rect.left) / rect.width) * 100;
    const y = ((e.clientY - rect.top) / rect.height) * 100;
    setMouseX(x);
    setMouseY(y);
  }, []);

  const handleMouseLeave = useCallback(() => {
    setIsHovering(false);
  }, []);

  const handleMouseEnter = useCallback(() => {
    setIsHovering(true);
  }, []);

  return {
    mouseX,
    mouseY,
    isHovering,
    handleMouseMove,
    handleMouseLeave,
    handleMouseEnter,
  };
}

function colorWithAlpha(color: string, alphaScale: number): string {
  const match = color.match(
    /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i
  );
  if (!match) return color;
  const baseAlpha = match[4] === undefined ? 1 : Math.max(0, Math.min(1, Number(match[4])));
  const alpha = Math.max(0, Math.min(1, baseAlpha * alphaScale));
  return `rgba(${match[1]}, ${match[2]}, ${match[3]}, ${alpha.toFixed(3)})`;
}

export function getBorderGlowStyle(
  glowColor?: string,
  borderWidth: number = 1.5
): React.CSSProperties {
  const color = glowColor || "rgba(255, 255, 255, 0.6)";
  const soft = colorWithAlpha(color, 0.55);
  const clear = colorWithAlpha(color, 0);

  return {
    position: "absolute" as const,
    inset: "0px",
    borderRadius: "inherit",
    padding: `${borderWidth}px`,
    background: `linear-gradient(135deg, ${color} 0%, ${color} 9%, ${soft} 30%, ${clear} 48%, ${clear} 52%, ${soft} 70%, ${color} 91%, ${color} 100%)`,
    WebkitMask: "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
    WebkitMaskComposite: "xor",
    maskComposite: "exclude",
    pointerEvents: "none" as const,
  };
}
