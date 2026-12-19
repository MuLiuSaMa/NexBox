"use client";

import { Switch, useColorModeValue, useToken, type SwitchProps } from "@chakra-ui/react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { useThemeColor } from "@/contexts/theme-color-context";
import { useBackground } from "@/contexts/background-context";
import { hexToRgb01 } from "@/lib/color-utils";
import { createNavigationLensRenderer } from "./liquid-glass-svg-filter";

type ThemeSwitchProps = SwitchProps;

export function ThemeSwitch({ size = "md", isChecked, onChange, isDisabled, ...props }: ThemeSwitchProps) {
  const { getActiveColor } = useThemeColor();
  const {
    liquidGlassEnabled, liquidGlassBlur, backgroundBlur, backgroundBrightness,
    backgroundContrast, backgroundSaturation, backgroundOpacity,
  } = useBackground();
  const inputRef = useRef<HTMLInputElement>(null);
  const [uncontrolledChecked, setUncontrolledChecked] = useState(props.defaultChecked ?? false);
  const checked = isChecked ?? uncontrolledChecked;
  const [lifted, setLifted] = useState(false);
  const [lensVisible, setLensVisible] = useState(false);
  const dragRef = useRef<{ pointerId: number; startX: number; startY: number; position: number; initialPosition: number; travel: number; rtl: boolean; dragging: boolean } | null>(null);
  const suppressClickRef = useRef(false);
  const dragResetFrameRef = useRef(0);
  const releaseTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const settleTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const trackSettleTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const previousCheckedRef = useRef(checked);
  const defaultTrackColor = useColorModeValue("gray.200", "gray.600");
  const [defaultTrackHex] = useToken("colors", [defaultTrackColor]);
  const dark = useColorModeValue(false, true);
  const primaryColor = getActiveColor();
  const offTrackRgb = hexToRgb01(defaultTrackHex);
  const onTrackRgb = hexToRgb01(primaryColor);
  const lensOn = liquidGlassEnabled && lifted;
  const lensMounted = liquidGlassEnabled && lensVisible;
  const thumbScale = lensOn ? 5 / 3 : 1;
  const sceneRef = useRef({
    dark, blur: Math.max(liquidGlassBlur, backgroundBlur), brightness: backgroundBrightness,
    contrast: backgroundContrast, saturation: backgroundSaturation, opacity: backgroundOpacity,
    contentColor: primaryColor, selectedContentColor: primaryColor,
  });
  sceneRef.current = {
    dark, blur: Math.max(liquidGlassBlur, backgroundBlur), brightness: backgroundBrightness,
    contrast: backgroundContrast, saturation: backgroundSaturation, opacity: backgroundOpacity,
    contentColor: primaryColor, selectedContentColor: primaryColor,
  };

  useLayoutEffect(() => {
    const thumb = inputRef.current?.parentElement?.querySelector<HTMLElement>(".chakra-switch__thumb");
    if (thumb) {
      thumb.style.scale = String(thumbScale);
      if (!dragRef.current?.dragging) {
        thumb.style.translate = inputRef.current?.checked ? "var(--switch-thumb-x)" : "0px";
      }
    }
  }, [thumbScale, checked]);

  useLayoutEffect(() => {
    if (!lensMounted) return;
    const label = inputRef.current?.parentElement;
    const track = label?.querySelector<HTMLElement>(".chakra-switch__track");
    const thumb = label?.querySelector<HTMLElement>(".chakra-switch__thumb");
    if (!track || !thumb || !label?.parentElement) return;
    const canvas = document.createElement("canvas");
    const renderer = createNavigationLensRenderer(canvas);
    if (!renderer) return;
    canvas.width = 128;
    canvas.height = 128;
    Object.assign(canvas.style, {
      position: "absolute", inset: "0", width: "100%", height: "100%",
      display: "block", pointerEvents: "none", borderRadius: "50%",
    });
    canvas.setAttribute("aria-hidden", "true");
    thumb.appendChild(canvas);
    const source = document.querySelector<HTMLImageElement | HTMLVideoElement | HTMLCanvasElement>("[data-nexbox-background-source]");
    const pane = label.closest<HTMLElement>("[data-backdrop-filter]") ?? label.parentElement;
    const bar = pane.getBoundingClientRect();
    const trackRect = track.getBoundingClientRect();
    const baseSize = thumb.offsetWidth;
    let frame = 0;
    const draw = () => {
      const rect = thumb.getBoundingClientRect();
      const colorChannels = getComputedStyle(track).backgroundColor.match(/[\d.]+/g)!;
      const liftAmount = Math.max(0, Math.min(1, (rect.width / baseSize - 1) / (2 / 3)));
      canvas.style.opacity = String(liftAmount);
      renderer.draw({
        ...sceneRef.current, source,
        x: rect.x, y: rect.y, width: rect.width, height: rect.height,
        radius: rect.width / 2,
        lift: liftAmount,
        vertical: false,
        bar: { x: bar.x, y: bar.y, width: bar.width, height: bar.height, radius: Math.min(24, bar.height / 2) },
        activeItem: { x: 0, y: 0, width: 0, height: 0 },
        switchTrack: {
          x: trackRect.x, y: trackRect.y, width: trackRect.width, height: trackRect.height, restSize: baseSize,
          color: [Number(colorChannels[0]) / 255, Number(colorChannels[1]) / 255, Number(colorChannels[2]) / 255],
        },
      });
      frame = requestAnimationFrame(draw);
    };
    draw();
    return () => {
      cancelAnimationFrame(frame);
      canvas.remove();
      renderer.dispose();
    };
  }, [lensMounted]);

  const lift = useCallback(() => {
    if (!liquidGlassEnabled || isDisabled) return;
    if (releaseTimerRef.current) clearTimeout(releaseTimerRef.current);
    if (settleTimerRef.current) clearTimeout(settleTimerRef.current);
    releaseTimerRef.current = null;
    settleTimerRef.current = null;
    setLensVisible(true);
    setLifted(true);
  }, [liquidGlassEnabled, isDisabled]);

  const release = useCallback(() => {
    if (!liquidGlassEnabled || isDisabled) return;
    if (releaseTimerRef.current) clearTimeout(releaseTimerRef.current);
    releaseTimerRef.current = setTimeout(() => {
      releaseTimerRef.current = null;
      setLifted(false);
      settleTimerRef.current = setTimeout(() => {
        settleTimerRef.current = null;
        setLensVisible(false);
      }, 320);
    }, 200);
  }, [liquidGlassEnabled, isDisabled]);

  const cancel = useCallback(() => {
    if (releaseTimerRef.current) clearTimeout(releaseTimerRef.current);
    if (settleTimerRef.current) clearTimeout(settleTimerRef.current);
    if (trackSettleTimerRef.current) clearTimeout(trackSettleTimerRef.current);
    releaseTimerRef.current = null;
    settleTimerRef.current = null;
    trackSettleTimerRef.current = null;
    setLifted(false);
    setLensVisible(false);
    dragRef.current = null;
    const label = inputRef.current?.parentElement;
    const track = label?.querySelector<HTMLElement>(".chakra-switch__track");
    const thumb = label?.querySelector<HTMLElement>(".chakra-switch__thumb");
    if (track) {
      track.style.transition = "";
      track.style.backgroundColor = "";
    }
    if (thumb) {
      thumb.style.translate = inputRef.current?.checked ? "var(--switch-thumb-x)" : "0px";
      thumb.style.transition = "";
    }
  }, []);

  const beginDrag = (event: React.PointerEvent<HTMLElement>) => {
    if (event.button !== 0 || isDisabled) return;
    const input = inputRef.current;
    const track = input?.parentElement?.querySelector<HTMLElement>(".chakra-switch__track");
    const thumb = input?.parentElement?.querySelector<HTMLElement>(".chakra-switch__thumb");
    if (!input || input.readOnly || !track || !thumb) return;
    if (dragResetFrameRef.current) cancelAnimationFrame(dragResetFrameRef.current);
    dragResetFrameRef.current = 0;
    if (trackSettleTimerRef.current) clearTimeout(trackSettleTimerRef.current);
    trackSettleTimerRef.current = null;
    const trackStyle = getComputedStyle(track);
    const travel = track.clientWidth - thumb.offsetWidth - parseFloat(trackStyle.paddingLeft) - parseFloat(trackStyle.paddingRight);
    const position = input.checked ? 1 : 0;
    dragRef.current = {
      pointerId: event.pointerId, startX: event.clientX, startY: event.clientY, position, initialPosition: position,
      travel, rtl: getComputedStyle(event.currentTarget).direction === "rtl", dragging: false,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
    suppressClickRef.current = false;
    lift();
  };

  const moveDrag = (event: React.PointerEvent<HTMLElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const dx = event.clientX - drag.startX;
    const dy = event.clientY - drag.startY;
    if (!drag.dragging) {
      if (Math.abs(dy) > 3 && Math.abs(dy) > Math.abs(dx)) {
        suppressClickRef.current = true;
        cancel();
        return;
      }
      if (Math.abs(dx) <= 3) return;
      drag.dragging = true;
      suppressClickRef.current = true;
    }
    event.preventDefault();
    drag.position = Math.min(1, Math.max(0, drag.initialPosition + (drag.rtl ? -dx : dx) / drag.travel));
    const label = inputRef.current?.parentElement;
    const track = label?.querySelector<HTMLElement>(".chakra-switch__track");
    const thumb = label?.querySelector<HTMLElement>(".chakra-switch__thumb");
    if (track) {
      const channels = offTrackRgb.map((channel, index) => Math.round((channel + (onTrackRgb[index] - channel) * drag.position) * 255));
      track.style.transition = "none";
      track.style.backgroundColor = `rgb(${channels.join(", ")})`;
    }
    if (thumb) {
      thumb.style.transition = "scale 0.15s ease, background-color 0.15s ease";
      thumb.style.translate = `${drag.position * drag.travel * (drag.rtl ? -1 : 1)}px`;
    }
  };

  const finishDrag = () => {
    const drag = dragRef.current;
    if (!drag) return;
    dragRef.current = null;
    if (drag.dragging) {
      const input = inputRef.current;
      const track = input?.parentElement?.querySelector<HTMLElement>(".chakra-switch__track");
      const thumb = input?.parentElement?.querySelector<HTMLElement>(".chakra-switch__thumb");
      const nextChecked = drag.position >= 0.5;
      if (input && nextChecked !== input.checked) input.click();
      if (track) {
        const target = (nextChecked ? onTrackRgb : offTrackRgb).map((channel) => Math.round(channel * 255));
        track.style.transition = "background-color 0.3s ease";
        track.style.backgroundColor = `rgb(${target.join(", ")})`;
        if (trackSettleTimerRef.current) clearTimeout(trackSettleTimerRef.current);
        trackSettleTimerRef.current = setTimeout(() => {
          trackSettleTimerRef.current = null;
          track.style.transition = "";
          track.style.backgroundColor = "";
        }, 320);
      }
      if (thumb) {
        thumb.style.transition = "";
        thumb.style.translate = `${(nextChecked ? drag.travel : 0) * (drag.rtl ? -1 : 1)}px`;
        dragResetFrameRef.current = requestAnimationFrame(() => {
          dragResetFrameRef.current = 0;
          thumb.style.translate = input?.checked ? "var(--switch-thumb-x)" : "0px";
        });
      }
    }
    release();
  };
  const finishDragRef = useRef(finishDrag);
  finishDragRef.current = finishDrag;

  useEffect(() => {
    const onPointerUp = (event: PointerEvent) => {
      if (dragRef.current?.pointerId === event.pointerId) finishDragRef.current();
    };
    const onPointerCancel = (event: PointerEvent) => {
      if (dragRef.current?.pointerId === event.pointerId) cancel();
    };
    const onVisibilityChange = () => {
      if (document.hidden) cancel();
    };
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
    window.addEventListener("blur", cancel);
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerCancel);
      window.removeEventListener("blur", cancel);
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [cancel]);

  useEffect(() => {
    if (previousCheckedRef.current !== checked) {
      previousCheckedRef.current = checked;
      lift();
      release();
    }
  }, [checked, lift, release]);

  useEffect(() => {
    if (!liquidGlassEnabled || (isDisabled && dragRef.current)) cancel();
  }, [liquidGlassEnabled, isDisabled, cancel]);

  useEffect(() => () => {
    if (releaseTimerRef.current) clearTimeout(releaseTimerRef.current);
    if (settleTimerRef.current) clearTimeout(settleTimerRef.current);
    if (trackSettleTimerRef.current) clearTimeout(trackSettleTimerRef.current);
    if (dragResetFrameRef.current) cancelAnimationFrame(dragResetFrameRef.current);
  }, []);

  return (
    <Switch
      {...props}
      ref={inputRef}
      size={size}
      isChecked={checked}
      onChange={(event) => {
        if (isChecked === undefined) setUncontrolledChecked(event.target.checked);
        lift();
        release();
        onChange?.(event);
      }}
      isDisabled={isDisabled}
      onPointerDownCapture={(event) => {
        props.onPointerDownCapture?.(event);
        if (!event.defaultPrevented) beginDrag(event);
      }}
      onPointerMove={(event) => {
        props.onPointerMove?.(event);
        if (!event.defaultPrevented) moveDrag(event);
      }}
      onPointerUpCapture={(event) => {
        finishDrag();
        props.onPointerUpCapture?.(event);
      }}
      onPointerCancel={(event) => {
        cancel();
        props.onPointerCancel?.(event);
      }}
      onLostPointerCapture={(event) => {
        if (dragRef.current) cancel();
        props.onLostPointerCapture?.(event);
      }}
      onClickCapture={(event) => {
        props.onClickCapture?.(event);
        if (suppressClickRef.current && event.target !== inputRef.current) {
          suppressClickRef.current = false;
          event.preventDefault();
          event.stopPropagation();
        }
      }}
      onBlur={(event) => {
        if (dragRef.current) cancel();
        props.onBlur?.(event);
      }}
      sx={{
        ...props.sx,
        touchAction: "pan-y",
        "& > .chakra-switch__track, & > .chakra-switch__track[data-checked]": {
          bg: checked ? primaryColor : defaultTrackColor,
          overflow: "visible",
          isolation: "auto",
          transition: "background-color 0.3s ease",
        },
        "& .chakra-switch__thumb": {
          bg: lensOn ? "transparent" : "white",
          transform: "none",
          _checked: { transform: "none" },
          transformOrigin: "center",
          borderRadius: "50%",
          cornerShape: "round",
          clipPath: "circle(50%)",
          position: "relative",
          zIndex: 1,
          backdropFilter: "none",
          WebkitBackdropFilter: "none",
          boxShadow: "none",
          transition: "translate 0.3s cubic-bezier(0.34, 1.4, 0.64, 1), scale 0.15s ease, background-color 0.15s ease",
          "&::after": {
            content: '""',
            position: "absolute",
            inset: 0,
            borderRadius: "50%",
            cornerShape: "round",
            border: "1px solid rgba(255,255,255,0.18)",
            boxShadow: "inset 0 1px 0 rgba(255,255,255,0.65), inset 0 -1px 0 rgba(255,255,255,0.3)",
            opacity: lensOn ? 1 : 0,
            transition: "opacity 0.15s ease",
            pointerEvents: "none",
          },
        },
        "&:hover > .chakra-switch__track": {
          bg: checked ? primaryColor : defaultTrackColor,
        },
        "@media (prefers-reduced-motion: reduce)": {
          "& .chakra-switch__thumb": { transition: "none" },
        },
      }}
    />
  );
}
