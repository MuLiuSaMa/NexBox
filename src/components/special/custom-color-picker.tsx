import { Box, HStack, Text, VStack, Input, Portal } from "@chakra-ui/react";
import { useState, useRef, useEffect, useCallback } from "react";
import { isValidHexColor, hexToHsv, hsvToHex, colorToHex } from "@/lib/color-utils";
import { rafThrottle } from "@/lib/raf-throttle";

import { useColorValue } from "@/hooks/use-color-value";
const SV_PANEL_W = 200;
const SV_PANEL_H = 150;

const PANEL_HEIGHT = 240;

export function CustomColorPicker({ color, onChange, compact }: { color: string; onChange: (c: string) => void; compact?: boolean }) {
  const cm = useColorValue();
  const [isOpen, setIsOpen] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLDivElement>(null);
  const panelContentRef = useRef<HTMLDivElement>(null);
  const [popoverPos, setPopoverPos] = useState({ top: 0, left: 0 });
  const svRef = useRef<HTMLDivElement>(null);
  const hueRef = useRef<HTMLDivElement>(null);
  const isDragging = useRef<"sv" | "hue" | null>(null);

  const hsv = hexToHsv(color);
  const hsvRef = useRef(hsv);
  hsvRef.current = hsv;
  const hueValueRef = useRef(hsv.h);
  hueValueRef.current = hsv.h;
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const cardBorder = cm("gray.200", "#333333");
  const hexTextColor = cm("gray.700", "#e0e0e0");
  const [hexInput, setHexInput] = useState(colorToHex(color));

  useEffect(() => { setHexInput(colorToHex(color)); }, [color]);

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

  // SV panel: 2D saturation-value picker
  // 依赖里的 hsv.h 用不到（更新内部走 hueValueRef），且会导致每次渲染重建回调
  const handleSvMouseDown = useCallback((e: React.MouseEvent) => {
    isDragging.current = "sv";
    updateSvFromMouse(e);
    const onMove = rafThrottle((ev: MouseEvent) => updateSvFromMouse(ev));
    const onUp = () => { isDragging.current = null; onMove.cancel(); document.removeEventListener("mousemove", onMove); document.removeEventListener("mouseup", onUp); };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }, []);

  const updateSvFromMouse = (e: { clientX: number; clientY: number }) => {
    const rect = svRef.current?.getBoundingClientRect();
    if (!rect) return;
    let x = (e.clientX - rect.left) / rect.width;
    let y = (e.clientY - rect.top) / rect.height;
    x = Math.max(0, Math.min(1, x));
    y = Math.max(0, Math.min(1, y));
    const s = x * 100;
    const v = (1 - y) * 100;
    const newHex = hsvToHex(hueValueRef.current, s, v);
    // 通过 ref 调用最新的 onChange：拖拽过程中组件会不断重渲染，直接使用闭包里的 onChange
    // 可能拿到旧 render 的版本（例如基于旧 settings 的 updateSetting），导致保存时把透明度等其它设置覆盖回旧值
    onChangeRef.current(newHex);
  };

  // Hue slider
  const updateHueFromMouse = (e: { clientX: number }) => {
    const rect = hueRef.current?.getBoundingClientRect();
    if (!rect) return;
    let x = (e.clientX - rect.left) / rect.width;
    x = Math.max(0, Math.min(1, x));
    const newHex = hsvToHex(x * 360, hsvRef.current.s, hsvRef.current.v);
    onChangeRef.current(newHex);
  };

  const handleHueMouseDown = useCallback((e: React.MouseEvent) => {
    isDragging.current = "hue";
    updateHueFromMouse(e);
    const onMove = rafThrottle((ev: MouseEvent) => updateHueFromMouse(ev));
    const onUp = () => { isDragging.current = null; onMove.cancel(); document.removeEventListener("mousemove", onMove); document.removeEventListener("mouseup", onUp); };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  }, []);

  const handleHexInputChange = (value: string) => {
    setHexInput(value);
    if (isValidHexColor(value)) {
      onChange(value);
    }
  };

  const cursorX = hsv.s / 100 * SV_PANEL_W;
  const cursorY = (1 - hsv.v / 100) * SV_PANEL_H;
  const huePos = hsv.h / 360 * SV_PANEL_W;

  return (
    <Box position="relative" ref={panelRef}>
      {/* Trigger swatch */}
      <HStack spacing={compact ? 0 : 3}>
        <Box
          ref={triggerRef}
          w={compact ? "32px" : "40px"} h={compact ? "32px" : "40px"}
          borderRadius="md"
          bg={color}
          border="1px solid"
          borderColor={cardBorder}
          cursor="pointer"
          onClick={openPicker}
          transition="box-shadow 0.2s"
          _hover={{ boxShadow: `0 0 0 2px ${color}40` }}
        />
        {!compact && (
          <Input
            value={hexInput}
            onChange={(e) => handleHexInputChange(e.target.value)}
            placeholder="#98DDD0"
            size="sm"
            width="120px"
            borderRadius="lg"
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
              {/* SV square */}
              <Box
                ref={svRef}
                w={`${SV_PANEL_W}px`}
                h={`${SV_PANEL_H}px`}
                borderRadius="md"
                position="relative"
                cursor="crosshair"
                onMouseDown={handleSvMouseDown}
                sx={{
                  background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, hsl(${hsv.h}, 100%, 50%))`,
                }}
              >
                {/* Cursor */}
                <Box
                  position="absolute"
                  left={`${cursorX - 6}px`}
                  top={`${cursorY - 6}px`}
                  w="12px" h="12px"
                  borderRadius="full"
                  data-corner="round"
                  border="2px solid white"
                  boxShadow="0 0 3px rgba(0,0,0,0.5)"
                  pointerEvents="none"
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
                sx={{
                  background: "linear-gradient(to right, #f00 0%, #ff0 17%, #0f0 33%, #0ff 50%, #00f 67%, #f0f 83%, #f00 100%)",
                }}
              >
                <Box
                  position="absolute"
                  left={`${huePos - 5}px`}
                  top="-3px"
                  w="10px" h="20px"
                  borderRadius="sm"
                  border="2px solid white"
                  boxShadow="0 0 3px rgba(0,0,0,0.5)"
                  pointerEvents="none"
                />
              </Box>

              {/* Preview + hex */}
              <HStack spacing={2}>
                <Box w="24px" h="24px" borderRadius="md" bg={color} flexShrink={0} />
                <Text fontSize="xs" fontWeight="semibold" letterSpacing="0.03em" color={hexTextColor}>
                  {colorToHex(color)}
                </Text>
              </HStack>
            </VStack>
          </Box>
        </Portal>
      )}
    </Box>
  );
}
