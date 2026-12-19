import { Box as ChakraBox, Flex, IconButton, Text, useColorModeValue, Badge, Image, useColorMode } from "@chakra-ui/react";
import { Home, Wrench, Settings, Settings2, Cpu, TrendingUp, Package, Music, LayoutGrid } from "lucide-react";
import { Link, useLocation, useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { useBackground } from "@/contexts/background-context";
import { useThemeColor } from "@/contexts/theme-color-context";
import { captureNavigationContent, createNavigationLensRenderer, navigationBarOutline, navigationLensOutline } from "@/components/special/liquid-glass-svg-filter";
import { store } from "@/lib/store";
import { IS_STORE_BUILD } from "@/lib/build-flags";
import deltaForceIconLight from "@/assets/deltaforce-light.webp";
import deltaForceIconDark from "@/assets/deltaforce-dark.webp";
import epicGamesIcon from "@/assets/epic-games.webp";
import epicGamesIconDark from "@/assets/epic-games-dark.webp";
import steamIconLight from "@/assets/tools/Steam-light.webp";
import steamIconDark from "@/assets/tools/Steam-dark.webp";
import { useState, useEffect, useLayoutEffect, useRef, useCallback, useMemo, useId } from "react";

const HIDEABLE_NAV_PATHS = ["/hardware", "/tools", "/builtin-tools", "/optimization", "/system-optimizer", "/music", "/delta-force", "/steam", "/epic-free", "/custom"];
const getNavStorageKey = (path: string) => `nexbox_nav_visible_${path.replace(/\//g, "").replace(/-/g, "_")}`;

function readInitialNavVisibility(): Record<string, boolean> {
  const initial: Record<string, boolean> = {};
  for (const path of HIDEABLE_NAV_PATHS) {
    const raw = localStorage.getItem(getNavStorageKey(path));
    initial[path] = path === "/custom" ? raw === "true" : raw !== "false";
  }
  return initial;
}

interface NavItem {
  path: string;
  icon: React.ComponentType<{ size?: number; strokeWidth?: number }> | null;
  customIcon?: string;
  customIconDark?: string;
  customIconSize?: string;
  ariaLabel: string;
  beta?: boolean;
  alwaysShowLabel?: boolean;
}

const NAV_ORDER_KEY = "nexbox_nav_order";
const NAV_DRAG_MOVE_ACTIVATE_PX = 6;
const NAV_LENS_SIZE = 48;
const NAV_LENS_PRESS_GROWTH = 0.4;

interface NavPressState {
  path: string;
  index: number;
  startX: number;
  startY: number;
  vertical: boolean;
  perp: number;
  lastT: number;
}

function NavButton({ item, isActive, activeFillVisible, liquidGlassEnabled, activeBg, activeFillBg, plainStateBg, iconColor, showLabel, registerRef, onPointerDown, onNavClick }: {
  item: NavItem;
  isActive: boolean;
  activeFillVisible: boolean;
  liquidGlassEnabled: boolean;
  activeBg: string;
  activeFillBg: string;
  plainStateBg: string;
  iconColor: string;
  showLabel: boolean;
  registerRef?: (el: HTMLAnchorElement | null) => void;
  onPointerDown?: (e: React.PointerEvent) => void;
  onNavClick?: (e: React.MouseEvent) => void;
}) {
  const isCustom = !!item.customIcon || !!item.customIconDark;
  const showText = showLabel;
  const { colorMode } = useColorMode();
  const hoveredRef = useRef(false);
  const [hovered, setHovered] = useState(false);

  const resolvedCustomIcon = colorMode === "dark"
    ? (item.customIconDark || item.customIcon)
    : (item.customIcon || item.customIconDark);

  const resolvedIconSize = (showText && item.alwaysShowLabel && item.customIconSize && item.customIconSize !== "22px")
    ? "30px"
    : (item.customIconSize || "22px");

  const handlePointerEnterLocal = () => {
    hoveredRef.current = true;
    setHovered(true);
  };

  const handlePointerLeaveLocal = () => {
    hoveredRef.current = false;
    setHovered(false);
  };

  const handlePointerDownLocal = (e: React.PointerEvent<HTMLAnchorElement>) => {
    hoveredRef.current = false;
    setHovered(false);
    onPointerDown?.(e);
  };

  const iconElement = isCustom ? (
    liquidGlassEnabled ? (
      <Image
        src={resolvedCustomIcon}
        alt={item.ariaLabel}
        w={resolvedIconSize}
        h={resolvedIconSize}
        objectFit="contain"
        filter={isActive ? "none" : "grayscale(30%) opacity(0.7)"}
        transition="filter 0.2s"
      />
    ) : (
      <span
        aria-hidden
        style={{
          display: "block",
          width: resolvedIconSize,
          height: resolvedIconSize,
          backgroundColor: "currentColor",
          WebkitMaskImage: `url("${resolvedCustomIcon}")`,
          maskImage: `url("${resolvedCustomIcon}")`,
          WebkitMaskRepeat: "no-repeat",
          maskRepeat: "no-repeat",
          WebkitMaskPosition: "center",
          maskPosition: "center",
          WebkitMaskSize: "contain",
          maskSize: "contain",
        }}
      />
    )
  ) : (
    <item.icon size={20} strokeWidth={2.2} />
  );

  return (
    <Link
      ref={registerRef}
      to={item.path}
      draggable={false}
      onDragStart={(e) => e.preventDefault()}
      onPointerDown={handlePointerDownLocal}
      onPointerEnter={handlePointerEnterLocal}
      onPointerLeave={handlePointerLeaveLocal}
      onClick={onNavClick}
      style={{ position: "relative", zIndex: 1, flexShrink: 0, display: "flex", cursor: "default" }}
    >
      <ChakraBox position="relative">
        {showText ? (
          <Flex
            direction="column"
            align="center"
            justify="center"
            aria-label={item.ariaLabel}
            data-nav-hit=""
            w="48px"
            h="48px"
            borderRadius="xl"
            cursor="default"
            bg="transparent"
            color={isActive && activeFillVisible ? activeBg : iconColor}
            _hover={{ bg: "transparent" }}
            _active={liquidGlassEnabled ? undefined : { bg: "transparent" }}
            _focus={liquidGlassEnabled ? undefined : { outline: "none", boxShadow: "none" }}
            _focusVisible={liquidGlassEnabled ? undefined : { bg: isActive ? "transparent" : plainStateBg, outline: "none", boxShadow: "none" }}
            transition="color 0.2s ease"
            outline="none"
            as="span"
            role="button"
            tabIndex={0}
            position="relative"
            overflow="visible"
          >
            <ChakraBox
              position="absolute"
              inset={0}
              borderRadius="none"
              style={{ clipPath: `path("${navigationLensOutline(0, 0, NAV_LENS_SIZE, NAV_LENS_SIZE)}")` }}
              pointerEvents="none"
              bg={liquidGlassEnabled ? "rgba(255,255,255,0.09)" : plainStateBg}
              opacity={!isActive && hovered ? 1 : 0}
              transition="opacity 0.16s ease"
            />
            {liquidGlassEnabled && (
              <ChakraBox
                position="absolute"
                inset={0}
                borderRadius="none"
                style={{ clipPath: `path("${navigationLensOutline(0, 0, NAV_LENS_SIZE, NAV_LENS_SIZE)}")` }}
                pointerEvents="none"
                bg={activeFillBg}
                opacity={isActive && activeFillVisible ? 1 : 0}
                transition="opacity 0.22s ease"
              />
            )}
            <ChakraBox
              data-nav-visual
              w="full"
              h="full"
              display="flex"
              flexDirection="column"
              alignItems="center"
              justifyContent="center"
              gap={0.5}
              position="relative"
              zIndex={1}
              sx={{ transition: isActive ? "none" : "color 160ms ease" }}
            >
              <ChakraBox display="flex" alignItems="center" justifyContent="center" lineHeight={0} overflow="visible" sx={item.alwaysShowLabel && showText ? { transform: "scale(1.4)", transformOrigin: "center" } : undefined}>
                {iconElement}
              </ChakraBox>
              <Text fontSize="2xs" fontWeight="medium" noOfLines={1} textAlign="center" lineHeight="1.1">
                {item.ariaLabel}
              </Text>
            </ChakraBox>
          </Flex>
        ) : (
          <ChakraBox data-nav-hit="" position="relative" w="48px" h="48px" borderRadius="xl">
            <ChakraBox
              position="absolute"
              inset={0}
              borderRadius="none"
              style={{ clipPath: `path("${navigationLensOutline(0, 0, NAV_LENS_SIZE, NAV_LENS_SIZE)}")` }}
              pointerEvents="none"
              bg={liquidGlassEnabled ? "rgba(255,255,255,0.09)" : plainStateBg}
              opacity={!isActive && hovered ? 1 : 0}
              transition="opacity 0.16s ease"
            />
            {liquidGlassEnabled && (
              <ChakraBox
                position="absolute"
                inset={0}
                borderRadius="none"
                style={{ clipPath: `path("${navigationLensOutline(0, 0, NAV_LENS_SIZE, NAV_LENS_SIZE)}")` }}
                pointerEvents="none"
                bg={activeFillBg}
                opacity={isActive && activeFillVisible ? 1 : 0}
                transition="opacity 0.22s ease"
              />
            )}
            <ChakraBox data-nav-visual position="relative" zIndex={1} display="flex" alignItems="center" justifyContent="center" w="full" h="full" sx={{ transition: isActive ? "none" : "color 160ms ease" }}>
              <IconButton
                aria-label={item.ariaLabel}
                icon={iconElement}
                variant="ghost"
                borderRadius="xl"
                bg="transparent"
                color={isActive && activeFillVisible ? activeBg : iconColor}
                _hover={{ bg: "transparent" }}
                _active={{ bg: "transparent" }}
                _focus={liquidGlassEnabled ? undefined : { outline: "none", boxShadow: "none" }}
                _focusVisible={liquidGlassEnabled ? undefined : { bg: isActive ? "transparent" : plainStateBg, boxShadow: "none", outline: "none" }}
                transition="color 0.2s ease"
                outline="none"
                cursor="default"
                size="lg"
                w="48px"
                h="48px"
              />
            </ChakraBox>
          </ChakraBox>
        )}
        {!showText && item.beta && (
          <Badge
            position="absolute"
            top="-2px"
            right="-2px"
            colorScheme="purple"
            fontSize="8px"
            px={1}
            py={0}
            borderRadius="full"
            data-corner="round"
            textTransform="uppercase"
            fontWeight="bold"
          >
            BETA
          </Badge>
        )}
      </ChakraBox>
    </Link>
  );
}

export function Sidebar() {
  const location = useLocation();
  const navigate = useNavigate();
  const { t } = useTranslation();
  const {
    liquidGlassEnabled, liquidGlassBlur, backgroundMode, backgroundBlur, backgroundBrightness,
    backgroundContrast, backgroundSaturation, backgroundOpacity, activeBgIndex, activePresetIndex,
  } = useBackground();
  const { colorMode } = useColorMode();
  const { getActiveColor } = useThemeColor();
  const [showLabel, setShowLabel] = useState(() => localStorage.getItem("nexbox_sidebar_show_label") !== "false");
  const [navPosition, setNavPosition] = useState<"left" | "top">("left");

  useEffect(() => {
    (async () => {
      const v = await store.get<boolean>("nexbox_sidebar_show_label");
      if (v !== null && v !== undefined) {
        setShowLabel(v);
      } else {
        setShowLabel(localStorage.getItem("nexbox_sidebar_show_label") !== "false");
      }
      const nv = await store.get<string>("nexbox_nav_position");
      if (nv === "top" || nv === "left") {
        setNavPosition(nv);
      } else {
        setNavPosition(localStorage.getItem("nexbox_nav_position") === "top" ? "top" : "left");
      }
    })();
  }, []);

  const sidebarContentRef = useRef<HTMLDivElement>(null);
  const sidebarContainerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const handler = (e: CustomEvent) => {
      setShowLabel(e.detail === true);
    };
    window.addEventListener("sidebar-show-label-changed", handler as EventListener);
    return () => {
      window.removeEventListener("sidebar-show-label-changed", handler as EventListener);
    };
  }, []);

  useEffect(() => {
    const handler = (e: CustomEvent) => {
      const val = e.detail;
      setNavPosition(val === "top" ? "top" : "left");
    };
    window.addEventListener("nav-position-changed", handler as EventListener);
    return () => {
      window.removeEventListener("nav-position-changed", handler as EventListener);
    };
  }, []);

  const isTop = navPosition === "top";

  const [navVisibility, setNavVisibility] = useState<Record<string, boolean>>(readInitialNavVisibility);
  const [navOrder, setNavOrder] = useState<string[] | null>(null);

  useEffect(() => {
    (async () => {
      const initial: Record<string, boolean> = {};
      for (const path of HIDEABLE_NAV_PATHS) {
        const key = getNavStorageKey(path);
        let vis = await store.get<boolean>(key);
        if (vis === null || vis === undefined) {
          if (path === "/custom") {
            vis = localStorage.getItem(key) === "true";
          } else {
            vis = localStorage.getItem(key) !== "false";
          }
        }
        initial[path] = vis;
      }
      setNavVisibility(initial);

      const orderStr = await store.get<string>("nexbox_nav_order");
      if (orderStr) {
        try {
          const parsed = JSON.parse(orderStr) as string[];
          const allPaths = ["/hardware", "/tools", "/builtin-tools", "/optimization", "/system-optimizer", "/music", "/delta-force", "/steam", "/epic-free", "/custom"];
          let changed = false;
          for (const p of allPaths) {
            if (!parsed.includes(p)) { parsed.push(p); changed = true; }
          }
          if (changed) {
            parsed.sort((a: string, b: string) => allPaths.indexOf(a) - allPaths.indexOf(b));
            await store.set("nexbox_nav_order", JSON.stringify(parsed));
            await store.save();
          }
          setNavOrder(parsed);
        } catch { setNavOrder(null); }
      } else {
        try {
          const saved = localStorage.getItem(NAV_ORDER_KEY);
          if (saved) {
            const parsed = JSON.parse(saved) as string[];
            const allPaths = ["/hardware", "/tools", "/builtin-tools", "/optimization", "/system-optimizer", "/music", "/delta-force", "/steam", "/epic-free", "/custom"];
            let changed = false;
            for (const p of allPaths) {
              if (!parsed.includes(p)) { parsed.push(p); changed = true; }
            }
            if (changed) {
              parsed.sort((a: string, b: string) => allPaths.indexOf(a) - allPaths.indexOf(b));
              localStorage.setItem(NAV_ORDER_KEY, JSON.stringify(parsed));
            }
            setNavOrder(parsed);
          }
        } catch {}
      }
    })();
  }, []);

  useEffect(() => {
    const handler = async () => {
      try {
        const saved = await store.get<string>("nexbox_nav_order");
        if (saved) {
          setNavOrder(JSON.parse(saved));
        } else {
          const ls = localStorage.getItem(NAV_ORDER_KEY);
          setNavOrder(ls ? JSON.parse(ls) : null);
        }
      } catch { setNavOrder(null); }
    };
    window.addEventListener("nav-order-changed", handler as EventListener);
    return () => { window.removeEventListener("nav-order-changed", handler as EventListener); };
  }, []);

  useEffect(() => {
    const handler = (e: CustomEvent) => {
      const { path, visible } = e.detail || {};
      if (path) {
        setNavVisibility(prev => ({ ...prev, [path]: visible }));
      }
    };
    window.addEventListener("nav-visibility-changed", handler as EventListener);
    return () => { window.removeEventListener("nav-visibility-changed", handler as EventListener); };
  }, []);

  const effectiveBlur = liquidGlassEnabled ? liquidGlassBlur : 0;
  const backdropFilter = `blur(var(--nexbox-liquid-glass-blur, ${effectiveBlur}px))`;

  const defaultBgColor = useColorModeValue("rgba(255,255,255,1)", "rgba(17,17,17,1)");
  const glassBgColor = useColorModeValue("rgba(255,255,255,0.25)", "rgba(0,0,0,0.25)");
  const defaultBorderColor = useColorModeValue("rgba(200,200,200,0.3)", "rgba(51,51,51,0.5)");
  const glowColor = useColorModeValue("rgba(255,255,255,0.8)", "rgba(255,255,255,0.5)");
  const iconColor = useColorModeValue("rgba(0,0,0,0.75)", "rgba(255,255,255,0.8)");

  const activeBg = getActiveColor();
  const activeFillBg = useColorModeValue("rgba(255,255,255,0.7)", "rgba(0,0,0,0.45)");
  const plainStateBg = useColorModeValue("#e8e8e8", "#333333");

  const navItems = useMemo<NavItem[]>(() => [
    { path: "/", icon: Home, ariaLabel: t("sidebar.home") },
    { path: "/hardware", icon: Cpu, ariaLabel: t("sidebar.hardware") },
    ...(IS_STORE_BUILD ? [] : [{ path: "/tools", icon: Wrench, ariaLabel: t("sidebar.tools") }]),
    { path: "/builtin-tools", icon: Package, ariaLabel: t("sidebar.builtinTools") },
    { path: "/optimization", icon: TrendingUp, ariaLabel: t("sidebar.optimization") },
    { path: "/system-optimizer", icon: Settings2, ariaLabel: t("sidebar.systemOptimizer") },
    { path: "/music", icon: Music, ariaLabel: t("sidebar.music") },
    { path: "/delta-force", icon: null, customIcon: deltaForceIconLight, customIconDark: deltaForceIconDark, customIconSize: "20px", ariaLabel: t("sidebar.deltaForce") },
    { path: "/steam", icon: null, customIcon: steamIconLight, customIconDark: steamIconDark, customIconSize: "44px", ariaLabel: t("sidebar.steam"), alwaysShowLabel: true },
    { path: "/epic-free", icon: null, customIcon: epicGamesIcon, customIconDark: epicGamesIconDark, ariaLabel: t("sidebar.epicFree") },
    { path: "/custom", icon: LayoutGrid, ariaLabel: t("sidebar.custom") },
    { path: "/settings", icon: Settings, ariaLabel: t("sidebar.settings") },
  ], [t]);

  const sortedNavItems = useMemo(() => {
    if (!navOrder) return navItems;
    const map = new Map(navItems.map(i => [i.path, i]));
    const ordered: NavItem[] = [];
    const home = map.get("/");
    if (home) ordered.push(home);
    for (const p of navOrder) {
      if (p === "/" || p === "/settings") continue;
      const item = map.get(p);
      if (item) ordered.push(item);
    }
    navItems.forEach(item => {
      if (item.path === "/" || item.path === "/settings") return;
      if (!ordered.find(i => i.path === item.path)) ordered.push(item);
    });
    const settings = map.get("/settings");
    if (settings) ordered.push(settings);
    return ordered;
  }, [navItems, navOrder]);

  const visibleNavItems = sortedNavItems.filter(item => {
    if (item.path === "/" || item.path === "/settings") return true;
    return navVisibility[item.path] !== false;
  });

  const navVisibilityKey = JSON.stringify(navVisibility);
  const navOrderKey = JSON.stringify(navOrder);
  const visiblePathsRef = useRef<string[]>([]);
  visiblePathsRef.current = visibleNavItems.map(i => i.path);

  const itemEls = useRef<Map<string, HTMLAnchorElement>>(new Map());
  const locationRef = useRef(location.pathname);
  locationRef.current = location.pathname;

  const [activeFillVisible, setActiveFillVisible] = useState(true);
  const activeFillVisibleRef = useRef(true);
  const lensElRef = useRef<HTMLDivElement | null>(null);
  const lensGeometryRef = useRef({ width: NAV_LENS_SIZE, height: NAV_LENS_SIZE, radius: 24 });
  const lensCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const lensRendererRef = useRef<ReturnType<typeof createNavigationLensRenderer>>(null);
  const lensContentElRef = useRef<HTMLDivElement | null>(null);
  const lensContentCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const lensContentRendererRef = useRef<ReturnType<typeof createNavigationLensRenderer>>(null);
  const navigationContentRef = useRef<HTMLCanvasElement | null>(null);
  const lensClipStateRef = useRef(new WeakMap<HTMLElement, boolean>());
  const navigationBackgroundRef = useRef<HTMLDivElement | null>(null);
  const navigationOutlineRef = useRef<SVGPathElement | null>(null);
  const navigationOutlineSvgRef = useRef<SVGSVGElement | null>(null);
  const navigationGradientId = useId().replace(/:/g, "");
  const lensSceneRef = useRef({
    dark: colorMode === "dark", blur: Math.max(backgroundBlur, liquidGlassBlur),
    brightness: backgroundBrightness, contrast: backgroundContrast,
    saturation: backgroundSaturation, opacity: backgroundOpacity, contentColor: activeBg,
    selectedContentColor: activeBg,
  });
  lensSceneRef.current = {
    dark: colorMode === "dark", blur: Math.max(backgroundBlur, liquidGlassBlur),
    brightness: backgroundBrightness, contrast: backgroundContrast,
    saturation: backgroundSaturation, opacity: backgroundOpacity, contentColor: activeBg,
    selectedContentColor: activeBg,
  };
  const liquidGlassRef = useRef(liquidGlassEnabled);
  liquidGlassRef.current = liquidGlassEnabled;
  const lensTargetRef = useRef({
    x: 0,
    y: 0,
    lift: 0,
    vertical: true,
    initialized: false,
    releasing: false,
  });
  const lensPosRef = useRef({ x: 0, y: 0, lift: 0 });
  const lensVelRef = useRef({ x: 0, y: 0, lift: 0 });
  const lensLastFrameRef = useRef(0);
  const lensRafRef = useRef<number | null>(null);
  const pressRef = useRef<NavPressState | null>(null);
  const dragRef = useRef<{
    target: string;
    vertical: boolean;
    originLensX: number;
    originLensY: number;
    startX: number;
    startY: number;
  } | null>(null);
  const lastDropRef = useRef(0);
  const dragVelRef = useRef({ x: 0, y: 0 });
  const navLayoutRef = useRef<{
    bar: { x: number; y: number; width: number; height: number };
    content: { x: number; y: number; width: number; height: number };
    items: Map<string, { x: number; y: number; w: number; h: number; radius: number; cx: number; cy: number; vx: number; vy: number }>;
    visuals: Array<{ path: string; el: HTMLElement; x: number; y: number; width: number; height: number; right: number; bottom: number }>;
  } | null>(null);
  const sweepTintRef = useRef<HTMLElement | null>(null);
  const sweepTintColorRef = useRef("");

  const measureNavLayout = useCallback(() => {
    const barEl = sidebarContainerRef.current;
    const contentEl = sidebarContentRef.current;
    if (!barEl || !contentEl) return null;
    const barRect = barEl.getBoundingClientRect();
    const contentRect = contentEl.getBoundingClientRect();
    const items = new Map<string, { x: number; y: number; w: number; h: number; radius: number; cx: number; cy: number; vx: number; vy: number }>();
    const visuals: Array<{ path: string; el: HTMLElement; x: number; y: number; width: number; height: number; right: number; bottom: number }> = [];
    for (const [path, el] of itemEls.current) {
      const hit = el.querySelector<HTMLElement>("[data-nav-hit]") || el;
      const r = hit.getBoundingClientRect();
      const width = r.width;
      const height = r.height;
      const radius = Math.min(parseFloat(getComputedStyle(hit).borderTopLeftRadius) || 24, width / 2, height / 2);
      const x = r.x - contentRect.x;
      const y = r.y - contentRect.y;
      items.set(path, { x, y, w: width, h: height, radius, cx: x + width / 2, cy: y + height / 2, vx: r.x, vy: r.y });
      const visual = el.querySelector<HTMLElement>("[data-nav-visual]");
      if (visual) {
        const vr = visual.getBoundingClientRect();
        visuals.push({ path, el: visual, x: vr.x, y: vr.y, width: vr.width, height: vr.height, right: vr.right, bottom: vr.bottom });
      }
    }
    const layout = {
      bar: { x: barRect.x, y: barRect.y, width: barRect.width, height: barRect.height },
      content: { x: contentRect.x, y: contentRect.y, width: contentRect.width, height: contentRect.height },
      items,
      visuals,
    };
    navLayoutRef.current = layout;
    return layout;
  }, []);

  const getItemRect = useCallback((path: string) => {
    if (!itemEls.current.has(path)) return null;
    let layout = navLayoutRef.current;
    let item = layout?.items.get(path);
    if (!item) {
      layout = measureNavLayout();
      item = layout?.items.get(path);
    }
    return item ?? null;
  }, [measureNavLayout]);

  const drawLensSurface = useCallback(() => {
    const el = lensElRef.current;
    const renderer = lensRendererRef.current;
    if (!el || !renderer) return;
    let layout = navLayoutRef.current;
    if (!layout) layout = measureNavLayout();
    if (!layout) return;
    const pos = lensPosRef.current;
    const geometry = lensGeometryRef.current;
    const lift = Math.max(0, Math.min(1.15, pos.lift));
    const scale = 1 + NAV_LENS_PRESS_GROWTH * lift;
    const width = geometry.width * scale;
    const height = geometry.height * scale;
    if (width <= 0 || height <= 0) return;
    const rect = {
      x: layout.content.x + pos.x - (width - geometry.width) / 2,
      y: layout.content.y + pos.y - (height - geometry.height) / 2,
      width,
      height,
    };
    const source = document.querySelector<HTMLImageElement | HTMLVideoElement | HTMLCanvasElement>("[data-nexbox-background-source]");
    const bar = layout.bar;
    const content = navigationContentRef.current;
    const activeItem = layout.items.get(locationRef.current);
    const frame = {
      ...lensSceneRef.current, source,
      x: rect.x, y: rect.y, width: rect.width, height: rect.height,
      radius: geometry.radius * width / geometry.width,
      lift: pos.lift, vertical: lensTargetRef.current.vertical,
      activeItem: activeItem && activeFillVisibleRef.current
        ? { x: activeItem.vx, y: activeItem.vy, width: activeItem.w, height: activeItem.h }
        : { x: 0, y: 0, width: 0, height: 0 },
      bar: { x: bar.x, y: bar.y, width: bar.width, height: bar.height, radius: Math.min(24, bar.width / 2, bar.height / 2) },
      content: content ? { canvas: content, x: layout.content.x, y: layout.content.y,
        width: layout.content.width, height: layout.content.height } : undefined,
    };
    renderer.draw(frame);
    lensContentRendererRef.current?.draw({ ...frame, contentOnly: true });
    const outline = navigationBarOutline(bar.width, bar.height,
      frame.vertical ? rect.y + rect.height / 2 - bar.y : rect.x + rect.width / 2 - bar.x,
      (frame.vertical ? rect.height : rect.width) * 0.9, frame.lift, frame.vertical);
    if (navigationBackgroundRef.current) navigationBackgroundRef.current.style.clipPath = `path("${outline}")`;
    navigationOutlineRef.current?.setAttribute("d", outline);
    navigationOutlineSvgRef.current?.setAttribute("viewBox", `0 0 ${bar.width} ${bar.height}`);
    if (content && lensContentRendererRef.current) {
      const clipState = lensClipStateRef.current;
      const lensRight = rect.x + rect.width;
      const lensBottom = rect.y + rect.height;
      for (const visual of layout.visuals) {
        const intersects = rect.x < visual.right + 2 && lensRight > visual.x - 2
          && rect.y < visual.bottom + 2 && lensBottom > visual.y - 2;
        if (!intersects) {
          if (clipState.get(visual.el)) {
            visual.el.style.clipPath = "";
            clipState.set(visual.el, false);
          }
          continue;
        }
        const x = rect.x - visual.x;
        const y = rect.y - visual.y;
        const hole = navigationLensOutline(x, y, rect.width, rect.height, frame.radius);
        visual.el.style.clipPath = `path(evenodd, "M -64 -64 H ${visual.width + 64} V ${visual.height + 64} H -64 Z ${hole}")`;
        clipState.set(visual.el, true);
      }
    }
  }, [measureNavLayout]);

  const applyLensTransform = useCallback(() => {
    const el = lensElRef.current;
    if (!el) return;
    const pos = lensPosRef.current;
    const lift = Math.max(0, Math.min(1.15, pos.lift));
    const geometry = lensGeometryRef.current;
    const scale = 1 + NAV_LENS_PRESS_GROWTH * lift;
    const width = geometry.width * scale;
    const height = geometry.height * scale;
    el.style.width = `${width.toFixed(2)}px`;
    el.style.height = `${height.toFixed(2)}px`;
    el.style.clipPath = `path("${navigationLensOutline(0, 0, width, height, geometry.radius * scale)}")`;
    el.style.transform = `translate3d(${(pos.x - (width - geometry.width) / 2).toFixed(2)}px, ${(pos.y - (height - geometry.height) / 2).toFixed(2)}px, 0)`;
    el.style.boxShadow = `0 ${6 + 7 * lift}px ${16 + 12 * lift}px rgba(0, 0, 0, ${(0.16 + 0.22 * lift).toFixed(3)})`;
    const contentEl = lensContentElRef.current;
    if (contentEl) {
      contentEl.style.width = el.style.width;
      contentEl.style.height = el.style.height;
      contentEl.style.clipPath = el.style.clipPath;
      contentEl.style.transform = el.style.transform;
    }
    let nextTint: HTMLElement | null = null;
    if (!liquidGlassRef.current) {
      const layout = navLayoutRef.current;
      if (layout) {
        const centerX = layout.content.x + pos.x + geometry.width / 2;
        const centerY = layout.content.y + pos.y + geometry.height / 2;
        for (const [path, item] of layout.items) {
          if (centerX >= item.vx && centerX <= item.vx + item.w && centerY >= item.vy && centerY <= item.vy + item.h) {
            nextTint = layout.visuals.find((v) => v.path === path)?.el ?? null;
            break;
          }
        }
      }
    }
    const tintColor = lensSceneRef.current.contentColor;
    const currentTint = sweepTintRef.current;
    if (currentTint !== nextTint) {
      if (currentTint) {
        currentTint.style.color = "";
        currentTint.style.transition = "";
      }
      if (nextTint) {
        nextTint.style.transition = "none";
        nextTint.style.color = tintColor;
      }
      sweepTintRef.current = nextTint;
      sweepTintColorRef.current = nextTint ? tintColor : "";
    } else if (nextTint && sweepTintColorRef.current !== tintColor) {
      nextTint.style.color = tintColor;
      sweepTintColorRef.current = tintColor;
    }
    drawLensSurface();
  }, [drawLensSurface]);

  useLayoutEffect(() => {
    const canvas = lensCanvasRef.current;
    const el = lensElRef.current;
    if (!liquidGlassEnabled || !canvas || !el) return;
    const renderer = createNavigationLensRenderer(canvas);
    const contentCanvas = lensContentCanvasRef.current;
    const contentRenderer = contentCanvas ? createNavigationLensRenderer(contentCanvas) : null;
    lensRendererRef.current = renderer;
    lensContentRendererRef.current = contentRenderer;
    canvas.style.display = renderer ? "block" : "none";
    if (contentCanvas) contentCanvas.style.display = contentRenderer ? "block" : "none";
    el.style.backdropFilter = renderer ? "none" : `blur(var(--nexbox-liquid-glass-blur, ${liquidGlassBlur}px)) saturate(1.3)`;
    applyLensTransform();
    return () => {
      renderer?.dispose();
      contentRenderer?.dispose();
      lensRendererRef.current = null;
      lensContentRendererRef.current = null;
      const container = sidebarContentRef.current;
      if (container) {
        for (const visual of container.querySelectorAll<HTMLElement>("[data-nav-visual]")) {
          visual.style.clipPath = "";
        }
      }
      lensClipStateRef.current = new WeakMap();
      if (navigationBackgroundRef.current) navigationBackgroundRef.current.style.clipPath = "";
    };
  }, [liquidGlassEnabled, liquidGlassBlur, drawLensSurface, applyLensTransform]);

  useEffect(() => {
    const container = sidebarContentRef.current;
    if (!liquidGlassEnabled || !container) return;
    let generation = 0;
    const capture = () => {
      measureNavLayout();
      const current = ++generation;
      captureNavigationContent(container, iconColor).then((canvas) => {
        if (current !== generation) return;
        navigationContentRef.current = canvas;
        drawLensSurface();
      }).catch((error) => console.warn("Navigation lens content:", error));
    };
    capture();
    const observer = new ResizeObserver(capture);
    observer.observe(container);
    const onResize = () => {
      measureNavLayout();
      capture();
    };
    window.addEventListener("resize", onResize);
    const onLoad = (event: Event) => {
      if (event.target instanceof HTMLImageElement && container.contains(event.target)) capture();
    };
    container.addEventListener("load", onLoad, true);
    return () => {
      generation++;
      observer.disconnect();
      window.removeEventListener("resize", onResize);
      container.removeEventListener("load", onLoad, true);
      navigationContentRef.current = null;
    };
  }, [liquidGlassEnabled, showLabel, navVisibilityKey, navOrderKey, iconColor,
    colorMode, drawLensSurface, measureNavLayout]);

  useEffect(() => {
    if (!liquidGlassEnabled) return;
    drawLensSurface();
    const onLoad = (event: Event) => {
      if (event.target instanceof Element && event.target.hasAttribute("data-nexbox-background-source")) {
        drawLensSurface();
      }
    };
    document.addEventListener("load", onLoad, true);
    let frame: number | null = null;
    const movingBackground = backgroundMode === "dynamic" || backgroundMode === "mr";
    const update = () => {
      if (!document.hidden) drawLensSurface();
      frame = requestAnimationFrame(update);
    };
    if (movingBackground) frame = requestAnimationFrame(update);
    return () => {
      document.removeEventListener("load", onLoad, true);
      if (frame !== null) cancelAnimationFrame(frame);
    };
  }, [liquidGlassEnabled, backgroundMode, activeBgIndex, activePresetIndex, backgroundBlur,
    backgroundBrightness, backgroundContrast, backgroundSaturation, backgroundOpacity, colorMode, activeBg, drawLensSurface]);

  const runLensSpring = useCallback(() => {
    if (lensRafRef.current !== null) return;
    lensLastFrameRef.current = 0;
    const tick = (now: number) => {
      const el = lensElRef.current;
      const target = lensTargetRef.current;
      const pos = lensPosRef.current;
      const vel = lensVelRef.current;
      if (!el || !target.initialized) {
        lensRafRef.current = null;
        return;
      }
      if (!lensLastFrameRef.current) lensLastFrameRef.current = now;
      const dt = Math.min(0.032, Math.max(0.001, (now - lensLastFrameRef.current) / 1000));
      lensLastFrameRef.current = now;
      const steps = 2;
      const h = dt / steps;
      const returning = target.lift === 0;
      const liftStiffness = returning ? 210 : 460;
      const liftDamping = returning ? 26 : 31;
      const dragging = Boolean(dragRef.current);
      if (dragging) {
        vel.x = 0;
        vel.y = 0;
      }
      for (let i = 0; i < steps; i++) {
        if (!dragging) {
          vel.x += ((target.x - pos.x) * 400 - vel.x * 30) * h;
          pos.x += vel.x * h;
          vel.y += ((target.y - pos.y) * 400 - vel.y * 30) * h;
          pos.y += vel.y * h;
        }
        vel.lift += ((target.lift - pos.lift) * liftStiffness - vel.lift * liftDamping) * h;
        pos.lift += vel.lift * h;
      }
      if (target.releasing) {
        const arrived =
          Math.abs(pos.x - target.x) < 0.6 &&
          Math.abs(pos.y - target.y) < 0.6 &&
          pos.lift > 0.94;
        if (arrived) {
          target.releasing = false;
          target.lift = 0;
          const activeRect = getItemRect(locationRef.current);
          if (activeRect) {
            target.x = activeRect.x;
            target.y = activeRect.y;
            lensGeometryRef.current = { width: activeRect.w, height: activeRect.h, radius: activeRect.radius };
          }
        }
      }
      const resting = !pressRef.current && !dragRef.current && target.lift === 0 && !target.releasing;
      const visibleThreshold = 0.5 / Math.max(1, window.devicePixelRatio);
      const landed = resting &&
        Math.abs(pos.x - target.x) <= visibleThreshold &&
        Math.abs(pos.y - target.y) <= visibleThreshold &&
        Math.max(0, pos.lift) * NAV_LENS_PRESS_GROWTH *
          Math.max(lensGeometryRef.current.width, lensGeometryRef.current.height) <= visibleThreshold;
      const settled =
        Math.abs(pos.x - target.x) < 0.06 &&
        Math.abs(pos.y - target.y) < 0.06 &&
        Math.abs(pos.lift - target.lift) < 0.001 &&
        Math.abs(vel.x) < 0.4 &&
        Math.abs(vel.y) < 0.4 &&
        Math.abs(vel.lift) < 0.01;
      if (landed || settled) {
        pos.x = target.x;
        pos.y = target.y;
        pos.lift = target.lift;
        vel.x = 0;
        vel.y = 0;
        vel.lift = 0;
        if (resting && !activeFillVisibleRef.current) {
          activeFillVisibleRef.current = true;
          setActiveFillVisible(true);
        }
        applyLensTransform();
        lensRafRef.current = null;
        return;
      }
      applyLensTransform();
      lensRafRef.current = requestAnimationFrame(tick);
    };
    lensRafRef.current = requestAnimationFrame(tick);
  }, [applyLensTransform, getItemRect]);

  const retargetLensToActive = useCallback((snap: boolean) => {
    const rect = getItemRect(locationRef.current);
    if (!rect) return;
    const target = lensTargetRef.current;
    target.x = rect.x;
    target.y = rect.y;
    lensGeometryRef.current = { width: rect.w, height: rect.h, radius: rect.radius };
    target.vertical = !isTop;
    if (snap || !target.initialized) {
      target.initialized = true;
      target.lift = 0;
      target.releasing = false;
      lensPosRef.current = { x: rect.x, y: rect.y, lift: 0 };
      lensVelRef.current = { x: 0, y: 0, lift: 0 };
      applyLensTransform();
      return;
    }
    runLensSpring();
  }, [getItemRect, isTop, applyLensTransform, runLensSpring]);

  useLayoutEffect(() => {
    measureNavLayout();
    if (!pressRef.current && !dragRef.current) {
      retargetLensToActive(!lensTargetRef.current.initialized);
    }
    const t = setTimeout(() => {
      measureNavLayout();
      if (!pressRef.current && !dragRef.current) retargetLensToActive(false);
    }, 550);
    return () => clearTimeout(t);
  }, [location.pathname, showLabel, navVisibilityKey, navOrderKey, isTop, liquidGlassEnabled, retargetLensToActive, measureNavLayout]);

  useEffect(() => {
    const el = sidebarContainerRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      measureNavLayout();
      if (!pressRef.current && !dragRef.current) retargetLensToActive(false);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [retargetLensToActive, measureNavLayout]);

  const itemRefCallbacks = useRef(new Map<string, (el: HTMLAnchorElement | null) => void>());
  const registerItemRef = useCallback((path: string) => {
    let callback = itemRefCallbacks.current.get(path);
    if (!callback) {
      callback = (el: HTMLAnchorElement | null) => {
        if (el) itemEls.current.set(path, el);
        else itemEls.current.delete(path);
      };
      itemRefCallbacks.current.set(path, callback);
    }
    return callback;
  }, []);

  useEffect(() => () => {
    if (lensRafRef.current !== null) {
      cancelAnimationFrame(lensRafRef.current);
      lensRafRef.current = null;
    }
    if (sweepTintRef.current) {
      sweepTintRef.current.style.color = "";
      sweepTintRef.current.style.transition = "";
      sweepTintRef.current = null;
      sweepTintColorRef.current = "";
    }
  }, []);

  const handleNavPointerDown = (item: NavItem, index: number, e: React.PointerEvent) => {
    if (e.button !== 0 || dragRef.current) return;
    const rect = getItemRect(item.path);
    const el = itemEls.current.get(item.path);
    if (!rect || !el) return;
    activeFillVisibleRef.current = false;
    setActiveFillVisible(false);
    const vertical = !isTop;
    pressRef.current = {
      path: item.path,
      index,
      startX: e.clientX,
      startY: e.clientY,
      vertical,
      perp: vertical ? rect.cx : rect.cy,
      lastT: performance.now(),
    };
    dragRef.current = null;
    const target = lensTargetRef.current;
    if (!target.initialized) {
      target.initialized = true;
      lensPosRef.current = { x: rect.x, y: rect.y, lift: 0 };
      lensVelRef.current = { x: 0, y: 0, lift: 0 };
    }
    target.x = rect.x;
    target.y = rect.y;
    lensGeometryRef.current = { width: rect.w, height: rect.h, radius: rect.radius };
    target.vertical = vertical;
    target.lift = 1;
    target.releasing = false;
    runLensSpring();
  };

  useEffect(() => {
    const restoreBody = () => {
      document.body.style.userSelect = "";
      document.body.style.cursor = "";
      if (sidebarContentRef.current) sidebarContentRef.current.style.pointerEvents = "";
    };

    const onMove = (e: PointerEvent) => {
      const press = pressRef.current;
      if (!press) return;
      if (!dragRef.current) {
        if (Math.hypot(e.clientX - press.startX, e.clientY - press.startY) > NAV_DRAG_MOVE_ACTIVATE_PX) {
          dragRef.current = {
            target: press.path,
            vertical: press.vertical,
            originLensX: lensPosRef.current.x,
            originLensY: lensPosRef.current.y,
            startX: e.clientX,
            startY: e.clientY,
          };
          press.lastT = performance.now();
          dragVelRef.current = { x: 0, y: 0 };
          lensVelRef.current.x = 0;
          lensVelRef.current.y = 0;
          document.body.style.userSelect = "none";
          if (sidebarContentRef.current) sidebarContentRef.current.style.pointerEvents = "none";
        }
      }
      const drag = dragRef.current;
      if (!drag) return;
      const paths = visiblePathsRef.current;
      if (paths.length === 0) return;
      const firstEl = itemEls.current.get(paths[0]);
      const lastEl = itemEls.current.get(paths[paths.length - 1]);
      if (!firstEl || !lastEl) return;
      const vertical = drag.vertical;
      const firstCenter = vertical ? firstEl.offsetTop + firstEl.offsetHeight / 2 : firstEl.offsetLeft + firstEl.offsetWidth / 2;
      const lastCenter = vertical ? lastEl.offsetTop + lastEl.offsetHeight / 2 : lastEl.offsetLeft + lastEl.offsetWidth / 2;
      const alongDelta = vertical ? e.clientY - drag.startY : e.clientX - drag.startX;
      let tx = drag.originLensX + (vertical ? 0 : alongDelta);
      let ty = drag.originLensY + (vertical ? alongDelta : 0);
      const minCenter = Math.min(firstCenter, lastCenter);
      const maxCenter = Math.max(firstCenter, lastCenter);
      const lensCenterAlong = (vertical ? ty : tx) + NAV_LENS_SIZE / 2;
      const clampedCenter = Math.max(minCenter, Math.min(maxCenter, lensCenterAlong));
      if (vertical) ty = clampedCenter - NAV_LENS_SIZE / 2;
      else tx = clampedCenter - NAV_LENS_SIZE / 2;
      const now = performance.now();
      const dt = Math.max(0.008, Math.min(0.05, (now - press.lastT) / 1000));
      press.lastT = now;
      const pos = lensPosRef.current;
      dragVelRef.current.x = (tx - pos.x) / dt;
      dragVelRef.current.y = (ty - pos.y) / dt;
      pos.x = tx;
      pos.y = ty;
      const target = lensTargetRef.current;
      target.x = tx;
      target.y = ty;
      target.lift = 1;
      target.vertical = vertical;
      target.releasing = false;

      let nearest = drag.target;
      let best = Infinity;
      for (const path of paths) {
        const itemEl = itemEls.current.get(path);
        if (!itemEl) continue;
        const c = vertical ? itemEl.offsetTop + itemEl.offsetHeight / 2 : itemEl.offsetLeft + itemEl.offsetWidth / 2;
        const dist = Math.abs(c - clampedCenter);
        if (dist < best) {
          best = dist;
          nearest = path;
        }
      }
      drag.target = nearest;
      applyLensTransform();
      runLensSpring();
    };

    const onUp = (e: PointerEvent, cancelled: boolean) => {
      const press = pressRef.current;
      if (!press) return;
      const drag = dragRef.current;
      pressRef.current = null;
      dragRef.current = null;
      restoreBody();
      const target = lensTargetRef.current;
      if (drag) {
        const vertical = drag.vertical;
        const paths = visiblePathsRef.current;
        const pos = lensPosRef.current;
        const currentCenter = vertical ? pos.y + NAV_LENS_SIZE / 2 : pos.x + NAV_LENS_SIZE / 2;
        const speed = vertical ? dragVelRef.current.y : dragVelRef.current.x;
        const projected = currentCenter + speed * 0.12;
        let chosen = drag.target;
        let best = Infinity;
        for (const path of paths) {
          const itemEl = itemEls.current.get(path);
          if (!itemEl) continue;
          const c = vertical ? itemEl.offsetTop + itemEl.offsetHeight / 2 : itemEl.offsetLeft + itemEl.offsetWidth / 2;
          const dist = Math.abs(c - projected);
          if (dist < best) {
            best = dist;
            chosen = path;
          }
        }
        const rect = getItemRect(chosen);
        if (rect) {
          target.x = rect.x;
          target.y = rect.y;
          lensGeometryRef.current = { width: rect.w, height: rect.h, radius: rect.radius };
        }
        target.vertical = vertical;
        target.lift = 1;
        target.releasing = true;
        lastDropRef.current = performance.now();
        activeFillVisibleRef.current = true;
        setActiveFillVisible(true);
        if (!cancelled && chosen !== locationRef.current) navigate(chosen);
        applyLensTransform();
        runLensSpring();
        return;
      }
      activeFillVisibleRef.current = true;
      setActiveFillVisible(true);
      target.lift = 1;
      target.releasing = true;
      applyLensTransform();
      runLensSpring();
    };

    const onPointerUp = (e: PointerEvent) => onUp(e, false);
    const onPointerCancel = (e: PointerEvent) => onUp(e, true);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
    window.addEventListener("blur", onPointerCancel);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerCancel);
      window.removeEventListener("blur", onPointerCancel);
      restoreBody();
    };
  }, [applyLensTransform, runLensSpring, getItemRect, navigate]);

  const handleNavClick = useCallback((e: React.MouseEvent) => {
    if (performance.now() - lastDropRef.current < 350) {
      e.preventDefault();
      e.stopPropagation();
    }
  }, []);

  const sidebarContent = (
    <Flex
      ref={sidebarContentRef}
      className="nav-lens-content"
      direction="row" wrap="wrap" align="center" justify="center" transition="gap 0.4s cubic-bezier(0.4, 0, 0.2, 1)"
      gap="8px"
      position="relative"
      userSelect="none"
    >
      {visibleNavItems.map((item, index) => (
        <NavButton
          key={item.path}
          item={item}
          isActive={location.pathname === item.path}
          activeFillVisible={activeFillVisible}
          liquidGlassEnabled={liquidGlassEnabled}
          activeBg={activeBg}
          activeFillBg={activeFillBg}
          plainStateBg={plainStateBg}
          iconColor={iconColor}
          showLabel={showLabel}
          registerRef={registerItemRef(item.path)}
          onPointerDown={(e) => handleNavPointerDown(item, index, e)}
          onNavClick={handleNavClick}
        />
      ))}
      <ChakraBox
        ref={lensElRef}
        data-nav-lens=""
        aria-hidden
        pointerEvents="none"
        position="absolute"
        top={0}
        left={0}
        zIndex={0}
        borderRadius="none"
        style={{
          width: NAV_LENS_SIZE,
          height: NAV_LENS_SIZE,
          clipPath: `path("${navigationLensOutline(0, 0, NAV_LENS_SIZE, NAV_LENS_SIZE)}")`,
          background: liquidGlassEnabled
            ? (colorMode === "dark" ? "rgba(255,255,255,0.05)" : "rgba(255,255,255,0.18)")
            : undefined,
          backgroundColor: liquidGlassEnabled ? undefined : plainStateBg,
          transition: liquidGlassEnabled ? undefined : "background-color 0.22s ease",
          boxShadow: "0 6px 16px rgba(0,0,0,0.16)",
          transformOrigin: "center center",
          willChange: "transform, box-shadow",
          overflow: "hidden",
        }}
      >
        {liquidGlassEnabled && (
          <canvas ref={lensCanvasRef} data-nav-lens-raster=""
            style={{ width: "100%", height: "100%", display: "block", pointerEvents: "none" }} />
        )}
      </ChakraBox>
      {liquidGlassEnabled && (
        <ChakraBox ref={lensContentElRef} data-nav-lens-content=""
          aria-hidden pointerEvents="none" position="absolute" top={0} left={0} zIndex={2}
          borderRadius="none" overflow="hidden" w={`${NAV_LENS_SIZE}px`} h={`${NAV_LENS_SIZE}px`}
          style={{ clipPath: `path("${navigationLensOutline(0, 0, NAV_LENS_SIZE, NAV_LENS_SIZE)}")` }}>
          <canvas ref={lensContentCanvasRef}
            style={{ width: "100%", height: "100%", display: "block", pointerEvents: "none" }} />
        </ChakraBox>
      )}
    </Flex>
  );

  const containerTransition = "max-width 0.25s cubic-bezier(0.95, 0, 1, 1), left 0.4s cubic-bezier(0.4, 0, 0.2, 1), top 0.4s cubic-bezier(0.4, 0, 0.2, 1), transform 0.4s cubic-bezier(0.4, 0, 0.2, 1), padding 0.4s cubic-bezier(0.4, 0, 0.2, 1)";

  const leftContainerStyles = {
    position: "fixed" as const,
    left: 6,
    top: "50%",
    transform: "translateY(-50%) translateZ(0)",
    zIndex: 40,
    borderRadius: "3xl",
    boxShadow: "none",
    py: 2,
    px: 2,
    maxWidth: "64px",
    transition: containerTransition,
    sx: { WebkitBackfaceVisibility: "hidden" as const, backfaceVisibility: "hidden" as const },
  };

  const topContainerStyles = {
    position: "fixed" as const,
    top: "54px",
    left: "50%",
    transform: "translateX(-50%) translateZ(0)",
    zIndex: 40,
    borderRadius: "3xl",
    boxShadow: "none",
    py: 2,
    px: 2,
    maxWidth: "2000px",
    width: "max-content",
    transition: containerTransition,
    sx: { WebkitBackfaceVisibility: "hidden" as const, backfaceVisibility: "hidden" as const },
  };

  const containerStyles = isTop ? topContainerStyles : leftContainerStyles;

  return (
    <ChakraBox
      ref={sidebarContainerRef}
      id="main-sidebar"
      {...containerStyles}
      bg="transparent"
      border="none"
      transition="max-width 0.25s cubic-bezier(0.95, 0, 1, 1), left 0.4s cubic-bezier(0.4, 0, 0.2, 1), top 0.4s cubic-bezier(0.4, 0, 0.2, 1), transform 0.4s cubic-bezier(0.4, 0, 0.2, 1), padding 0.4s cubic-bezier(0.4, 0, 0.2, 1)"
      sx={{
        ...containerStyles.sx,
        willChange: "auto",
      }}
    >
      <ChakraBox
        ref={navigationBackgroundRef}
        aria-hidden
        pointerEvents="none"
        position="absolute"
        inset={0}
        borderRadius="inherit"
        bg={liquidGlassEnabled ? glassBgColor : defaultBgColor}
        border={liquidGlassEnabled ? "none" : "1px solid"}
        borderColor={liquidGlassEnabled ? "transparent" : defaultBorderColor}
        backdropFilter={backdropFilter}
        transition="background 0.45s cubic-bezier(0.4, 0, 0.2, 1)"
        sx={{ WebkitBackdropFilter: backdropFilter }}
      />
      {sidebarContent}
      <svg ref={navigationOutlineSvgRef} aria-hidden focusable="false"
        style={{ position: "absolute", inset: 0, width: "100%", height: "100%", overflow: "visible",
          pointerEvents: "none", opacity: liquidGlassEnabled ? 1 : 0 }}>
        <defs>
          <linearGradient id={`navigation-rim-${navigationGradientId}`} x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stopColor={glowColor} />
            <stop offset="35%" stopColor={glowColor} stopOpacity="0.2" />
            <stop offset="50%" stopColor={glowColor} stopOpacity="0" />
            <stop offset="65%" stopColor={glowColor} stopOpacity="0.2" />
            <stop offset="100%" stopColor={glowColor} />
          </linearGradient>
        </defs>
        <path ref={navigationOutlineRef} fill="none" stroke={`url(#navigation-rim-${navigationGradientId})`}
          strokeWidth="1.5" />
      </svg>
    </ChakraBox>
  );
}
