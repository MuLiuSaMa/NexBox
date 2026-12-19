import { Box, HStack, Text, VStack, Input, Portal } from "@chakra-ui/react";
import { useState, useRef, useEffect, useLayoutEffect, useCallback, startTransition } from "react";
import { isValidHexColor, hexToHsv, hsvToHex, colorToHex, hexToRgba } from "@/lib/color-utils";
import { rafThrottle } from "@/lib/raf-throttle";
import { useThemeColor } from "@/contexts/theme-color-context";

import { useColorValue } from "@/hooks/use-color-value";
const SV_PANEL_W = 200;
const SV_PANEL_H = 150;

const PANEL_HEIGHT = 240;
const PARENT_NOTIFY_INTERVAL = 60;

interface Hsv { h: number; s: number; v: number }

export function CustomColorPicker({ color, onChange, compact }: { color: string; onChange: (c: string) => void; compact?: boolean }) {
  const cm = useColorValue();
  const { config: themeConfig } = useThemeColor();
  const primaryColor = themeConfig.primaryColor;
  const inputBg = cm("white", "#1a1a1a");
  const inputColor = cm("gray.800", "#e0e0e0");
  const [isOpen, setIsOpen] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLDivElement>(null);
  const panelContentRef = useRef<HTMLDivElement>(null);
  const [popoverPos, setPopoverPos] = useState({ top: 0, left: 0 });
  const svRef = useRef<HTMLDivElement>(null);
  const svCanvasRef = useRef<HTMLCanvasElement>(null);
  const svBaseRef = useRef<HTMLCanvasElement | null>(null);
  const svBaseHueRef = useRef<number | null>(null);
  const hueRef = useRef<HTMLDivElement>(null);
  const hueThumbRef = useRef<HTMLDivElement>(null);
  const previewSwatchRef = useRef<HTMLDivElement>(null);
  const previewHexRef = useRef<HTMLParagraphElement>(null);
  const hexInputFieldRef = useRef<HTMLInputElement>(null);
  const isDragging = useRef<"sv" | "hue" | null>(null);
  const dragRectRef = useRef<{ left: number; top: number; width: number; height: number } | null>(null);

  const [displayColor, setDisplayColor] = useState(() => color);
  const [displayHsv, setDisplayHsv] = useState(() => hexToHsv(color));
  const hsvRef = useRef<Hsv>(displayHsv);
  hsvRef.current = displayHsv;
  const localColorRef = useRef(color);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const pendingColorRef = useRef<string | null>(null);
  const lastNotifyRef = useRef(0);
  const notifyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const cardBorder = cm("gray.200", "#333333");
  const hexTextColor = cm("gray.700", "#e0e0e0");

  useEffect(() => {
    if (isDragging.current) return;
    const nextHsv = hexToHsv(color);
    hsvRef.current = nextHsv;
    localColorRef.current = color;
    setDisplayHsv(nextHsv);
    setDisplayColor(color);
    if (hexInputFieldRef.current) hexInputFieldRef.current.value = colorToHex(color);
  }, [color]);

  const syncPreviewDom = useCallback((hex: string) => {
    if (triggerRef.current) triggerRef.current.style.backgroundColor = hex;
    if (previewSwatchRef.current) previewSwatchRef.current.style.backgroundColor = hex;
    if (previewHexRef.current) previewHexRef.current.textContent = hex;
    if (hexInputFieldRef.current) hexInputFieldRef.current.value = hex;
  }, []);

  const sendPendingColor = useCallback(() => {
    const pending = pendingColorRef.current;
    if (pending === null) return;
    pendingColorRef.current = null;
    lastNotifyRef.current = performance.now();
    syncPreviewDom(pending);
    startTransition(() => {
      onChangeRef.current(pending);
    });
  }, [syncPreviewDom]);

  const flushParentChange = useCallback(() => {
    if (notifyTimerRef.current) {
      clearTimeout(notifyTimerRef.current);
      notifyTimerRef.current = null;
    }
    sendPendingColor();
  }, [sendPendingColor]);

  const queueParentChange = useCallback((hex: string) => {
    pendingColorRef.current = hex;
    if (notifyTimerRef.current) return;
    const elapsed = performance.now() - lastNotifyRef.current;
    const delay = Math.max(0, PARENT_NOTIFY_INTERVAL - elapsed);
    notifyTimerRef.current = setTimeout(() => {
      notifyTimerRef.current = null;
      sendPendingColor();
    }, delay);
  }, [sendPendingColor]);

  useEffect(() => () => {
    if (notifyTimerRef.current) {
      clearTimeout(notifyTimerRef.current);
      notifyTimerRef.current = null;
    }
  }, []);

  // Use a custom mousedown handler instead of useOutsideClick because
  // the picker panel is rendered via Portal (outside panelRef in the DOM),
  // so useOutsideClick's capturing-phase listener incorrectly treats panel
  // interactions as "outside" clicks and closes the picker during drag.
  useEffect(() => {
    if (!isOpen) return;
    const handleMouseDown = (e: MouseEvent) => {
      const target = (e.composedPath?.()[0] ?? e.target) as Node | null;
      if (!target) return;
      if (panelRef.current?.contains(target)) return;
      if (triggerRef.current?.contains(target)) return;
      if (panelContentRef.current?.contains(target)) return;
      setIsOpen(false);
    };
    document.addEventListener("mousedown", handleMouseDown);
    return () => document.removeEventListener("mousedown", handleMouseDown);
  }, [isOpen]);

  const calcPos = () => {
    if (!triggerRef.current) return { top: 0, left: 0 };
    const rect = triggerRef.current.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom;
    const spaceAbove = rect.top;
    if (spaceBelow >= PANEL_HEIGHT + 8 || spaceBelow >= spaceAbove) {
      return { top: rect.bottom + 8, left: rect.left };
    }
    return { top: rect.top - PANEL_HEIGHT - 8, left: rect.left };
  };

  const openPicker = () => {
    setPopoverPos(calcPos());
    setIsOpen(true);
  };

  // Follow trigger position on scroll/resize when open
  useEffect(() => {
    if (!isOpen || !triggerRef.current) return;
    const updatePos = () => setPopoverPos(calcPos());
    window.addEventListener("scroll", updatePos, true);
    window.addEventListener("resize", updatePos);
    return () => {
      window.removeEventListener("scroll", updatePos, true);
      window.removeEventListener("resize", updatePos);
    };
  }, [isOpen]);

  const drawSvCanvas = useCallback((hsv: Hsv) => {
    const canvas = svCanvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const pixelW = Math.round(SV_PANEL_W * dpr);
    const pixelH = Math.round(SV_PANEL_H * dpr);
    if (canvas.width !== pixelW || canvas.height !== pixelH) {
      canvas.width = pixelW;
      canvas.height = pixelH;
      svBaseHueRef.current = null;
    }
    let base = svBaseRef.current;
    if (!base) {
      base = document.createElement("canvas");
      svBaseRef.current = base;
    }
    if (base.width !== pixelW || base.height !== pixelH) {
      base.width = pixelW;
      base.height = pixelH;
      svBaseHueRef.current = null;
    }
    if (svBaseHueRef.current !== hsv.h) {
      const bctx = base.getContext("2d");
      if (bctx) {
        bctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        bctx.clearRect(0, 0, SV_PANEL_W, SV_PANEL_H);
        const hueGradient = bctx.createLinearGradient(0, 0, SV_PANEL_W, 0);
        hueGradient.addColorStop(0, "#ffffff");
        hueGradient.addColorStop(1, `hsl(${hsv.h}, 100%, 50%)`);
        bctx.fillStyle = hueGradient;
        bctx.fillRect(0, 0, SV_PANEL_W, SV_PANEL_H);
        const valueGradient = bctx.createLinearGradient(0, SV_PANEL_H, 0, 0);
        valueGradient.addColorStop(0, "rgba(0,0,0,1)");
        valueGradient.addColorStop(1, "rgba(0,0,0,0)");
        bctx.fillStyle = valueGradient;
        bctx.fillRect(0, 0, SV_PANEL_W, SV_PANEL_H);
        svBaseHueRef.current = hsv.h;
      }
    }
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, pixelW, pixelH);
    ctx.drawImage(base, 0, 0);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const cx = hsv.s / 100 * SV_PANEL_W;
    const cy = (1 - hsv.v / 100) * SV_PANEL_H;
    ctx.save();
    ctx.shadowColor = "rgba(0,0,0,0.5)";
    ctx.shadowBlur = 3;
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(cx, cy, 5, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
  }, []);

  useLayoutEffect(() => {
    if (isOpen) drawSvCanvas(hsvRef.current);
  }, [isOpen, displayHsv, drawSvCanvas]);

  const paintLocalColor = (hex: string, hsv: Hsv) => {
    const prevHue = hsvRef.current.h;
    hsvRef.current = hsv;
    localColorRef.current = hex;
    drawSvCanvas(hsv);
    if (prevHue !== hsv.h && hueThumbRef.current) {
      hueThumbRef.current.style.transform = `translate3d(${(hsv.h / 360 * SV_PANEL_W - 5).toFixed(2)}px, 0, 0)`;
    }
  };

  const finishDrag = () => {
    isDragging.current = null;
    dragRectRef.current = null;
    syncPreviewDom(localColorRef.current);
    setDisplayHsv(hsvRef.current);
    setDisplayColor(localColorRef.current);
    flushParentChange();
  };

  const handleSvMouseDown = useCallback((e: React.MouseEvent) => {
    isDragging.current = "sv";
    const rect = svRef.current?.getBoundingClientRect();
    dragRectRef.current = rect
      ? { left: rect.left, top: rect.top, width: rect.width, height: rect.height }
      : null;
    updateSvFromMouse(e);
    const onMove = rafThrottle((ev: MouseEvent) => updateSvFromMouse(ev));
    const onUp = () => {
      onMove.cancel();
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
      finishDrag();
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }, []);

  const updateSvFromMouse = (e: { clientX: number; clientY: number }) => {
    const rect = dragRectRef.current ?? svRef.current?.getBoundingClientRect();
    if (!rect) return;
    let x = (e.clientX - rect.left) / rect.width;
    let y = (e.clientY - rect.top) / rect.height;
    x = Math.max(0, Math.min(1, x));
    y = Math.max(0, Math.min(1, y));
    const s = x * 100;
    const v = (1 - y) * 100;
    const nextHsv = { h: hsvRef.current.h, s, v };
    const newHex = hsvToHex(nextHsv.h, s, v);
    paintLocalColor(newHex, nextHsv);
    queueParentChange(newHex);
  };

  // Hue slider
  const updateHueFromMouse = (e: { clientX: number }) => {
    const rect = dragRectRef.current ?? hueRef.current?.getBoundingClientRect();
    if (!rect) return;
    let x = (e.clientX - rect.left) / rect.width;
    x = Math.max(0, Math.min(1, x));
    const prev = hsvRef.current;
    const nextHsv = { h: x * 360, s: prev.s, v: prev.v };
    const newHex = hsvToHex(nextHsv.h, nextHsv.s, nextHsv.v);
    paintLocalColor(newHex, nextHsv);
    queueParentChange(newHex);
  };

  const handleHueMouseDown = useCallback((e: React.MouseEvent) => {
    isDragging.current = "hue";
    const rect = hueRef.current?.getBoundingClientRect();
    dragRectRef.current = rect
      ? { left: rect.left, top: rect.top, width: rect.width, height: rect.height }
      : null;
    updateHueFromMouse(e);
    const onMove = rafThrottle((ev: MouseEvent) => updateHueFromMouse(ev));
    const onUp = () => {
      onMove.cancel();
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
      finishDrag();
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }, []);

  const handleHexInputChange = (value: string) => {
    if (isValidHexColor(value)) {
      const normalized = colorToHex(value);
      const nextHsv = hexToHsv(normalized);
      hsvRef.current = nextHsv;
      localColorRef.current = normalized;
      setDisplayHsv(nextHsv);
      setDisplayColor(normalized);
      onChangeRef.current(value);
    }
  };

  const huePos = displayHsv.h / 360 * SV_PANEL_W;

  return (
    <Box position="relative" ref={panelRef}>
      {/* Trigger swatch */}
      <HStack spacing={compact ? 0 : 3}>
        <Box
          ref={triggerRef}
          w={compact ? "32px" : "40px"} h={compact ? "32px" : "40px"}
          borderRadius="md"
          style={{ backgroundColor: displayColor }}
          border="1px solid"
          borderColor={cardBorder}
          cursor="pointer"
          onClick={openPicker}
          transition="box-shadow 0.2s"
          _hover={{ boxShadow: `0 0 0 2px ${color}40` }}
        />
        {!compact && (
          <Input
            ref={hexInputFieldRef}
            defaultValue={colorToHex(color)}
            onChange={(e) => handleHexInputChange(e.target.value)}
            placeholder="#98DDD0"
            size="sm"
            width="120px"
            borderRadius="lg"
            bg={inputBg}
            color={inputColor}
            border="1px solid"
            borderColor={hexToRgba(primaryColor, 0.4)}
            _hover={{ borderColor: hexToRgba(primaryColor, 0.7) }}
            _focus={{
              borderColor: primaryColor,
              boxShadow: `0 0 0 3px ${hexToRgba(primaryColor, 0.22)}`,
            }}
            transition="all 0.2s"
          />
        )}
      </HStack>

      {/* Picker panel via Portal (fixed positioning to avoid card clipping) */}
      {isOpen && (
        <Portal>
          <Box
            ref={panelContentRef}
            position="fixed"
            top={`${popoverPos.top}px`}
            left={`${popoverPos.left}px`}
            zIndex={9999}
            data-backdrop-filter
            bg="var(--nexbox-dropdown-bg, rgba(255,255,255,0.72))"
            borderRadius="3xl"
            boxShadow="var(--nexbox-dropdown-shadow, 0 18px 48px rgba(15,23,42,0.16))"
            border="1px solid"
            borderColor="var(--nexbox-dropdown-border, rgba(255,255,255,0.72))"
            backdropFilter="var(--nexbox-dropdown-blur, blur(14px) saturate(1.25))"
            sx={{
              WebkitBackdropFilter: "var(--nexbox-dropdown-blur, blur(14px) saturate(1.25))",
            }}
            p={3}
            w={`${SV_PANEL_W + 24}px`}
          >
            <VStack spacing={3} align="stretch">
              {/* SV square (drawn on canvas, cursor included) */}
              <Box
                ref={svRef}
                w={`${SV_PANEL_W}px`}
                h={`${SV_PANEL_H}px`}
                borderRadius="md"
                overflow="hidden"
                position="relative"
                cursor="crosshair"
                onMouseDown={handleSvMouseDown}
              >
                <canvas
                  ref={svCanvasRef}
                  style={{ width: "100%", height: "100%", display: "block" }}
                />
              </Box>

              {/* Hue slider */}
              <Box
                ref={hueRef}
                w={`${SV_PANEL_W}px`}
                h="14px"
                borderRadius="full"
                data-corner="round"
                position="relative"
                cursor="pointer"
                onMouseDown={handleHueMouseDown}
                style={{
                  background: "linear-gradient(to right, #f00 0%, #ff0 17%, #0f0 33%, #0ff 50%, #00f 67%, #f0f 83%, #f00 100%)",
                }}
              >
                <Box
                  ref={hueThumbRef}
                  position="absolute"
                  left={0}
                  top="-3px"
                  w="10px" h="20px"
                  borderRadius="sm"
                  border="2px solid white"
                  boxShadow="0 0 3px rgba(0,0,0,0.5)"
                  pointerEvents="none"
                  style={{ transform: `translate3d(${huePos - 5}px, 0, 0)`, willChange: "transform" }}
                />
              </Box>

              {/* Preview + hex */}
              <HStack spacing={2}>
                <Box ref={previewSwatchRef} w="24px" h="24px" borderRadius="md" style={{ backgroundColor: displayColor }} flexShrink={0} />
                <Text ref={previewHexRef} fontSize="xs" fontWeight="semibold" letterSpacing="0.03em" color={hexTextColor}>
                  {colorToHex(displayColor)}
                </Text>
              </HStack>
            </VStack>
          </Box>
        </Portal>
      )}
    </Box>
  );
}
