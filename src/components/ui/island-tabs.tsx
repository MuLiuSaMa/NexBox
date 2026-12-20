"use client";

import {
  Box,
  Tab,
  TabList,
  Tabs,
  useTabsContext,
  type BoxProps,
  type TabListProps,
  type TabProps,
  type TabsProps,
} from "@chakra-ui/react";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
} from "react";
import { useThemeColor } from "@/contexts/theme-color-context";
import { useColorValue } from "@/hooks/use-color-value";
import { useBackground } from "@/contexts/background-context";
import { useDragScroll } from "@/hooks/use-drag-scroll";
import { getBorderGlowStyle } from "@/hooks/use-glow-effect";

interface Registration {
  el: HTMLElement;
  /** Chakra 页签不传选中态，由 DOM 的 aria-selected 判定 */
  active: boolean | undefined;
}

interface IslandContextValue {
  register: (id: string, el: HTMLElement | null, active: boolean | undefined) => void;
}

const IslandContext = createContext<IslandContextValue | null>(null);

const hideScrollbar = {
  "&::-webkit-scrollbar": { display: "none" },
  scrollbarWidth: "none",
} as const;

/** 滑动高亮块：与左侧导航一致，无回弹 */
const PILL_TRANSITION =
  "transform 0.3s cubic-bezier(0.4, 0, 0.2, 1), width 0.3s cubic-bezier(0.4, 0, 0.2, 1), height 0.3s cubic-bezier(0.4, 0, 0.2, 1)";

/** 连续曲率圆角：index.css 把 .chakra-tabs__tab 归为胶囊（corner-shape: round），这里显式改回超椭圆 */
const continuousCornerStyle = {
  cornerShape: "var(--nb-corner-shape, squircle)",
} as CSSProperties;

function useIslandStyle() {
  const cm = useColorValue();
  const { getActiveColor, getHoverColor, getContrastTextColor } = useThemeColor();
  const { liquidGlassEnabled, liquidGlassBlur } = useBackground();

  return {
    liquidGlassEnabled,
    islandBg: liquidGlassEnabled
      ? cm("rgba(255,255,255,0.25)", "rgba(0,0,0,0.25)")
      : cm("rgba(255,255,255,1)", "rgba(17,17,17,1)"),
    islandBorder: liquidGlassEnabled
      ? "transparent"
      : cm("rgba(200,200,200,0.3)", "rgba(51,51,51,0.5)"),
    glowColor: cm("rgba(255,255,255,0.8)", "rgba(255,255,255,0.5)"),
    backdropFilter: liquidGlassEnabled ? `blur(var(--nexbox-liquid-glass-blur, ${liquidGlassBlur}px))` : undefined,
    pillBg: getActiveColor(),
    hoverBg: getHoverColor(true),
    idleColor: cm("rgba(0,0,0,0.75)", "rgba(255,255,255,0.8)"),
    activeColor: getContrastTextColor(),
  };
}

function useIslandBar() {
  const itemsRef = useRef(new Map<string, Registration>());
  const animatedRef = useRef(false);
  const [version, setVersion] = useState(0);
  const [pill, setPill] = useState<{ x: number; y: number; w: number; h: number } | null>(null);

  const register = useCallback((id: string, el: HTMLElement | null, active: boolean | undefined) => {
    const prev = itemsRef.current.get(id);
    if (prev && prev.el === el && prev.active === active) return;
    if (el) itemsRef.current.set(id, { el, active });
    else itemsRef.current.delete(id);
    setVersion((v) => v + 1);
  }, []);

  const measure = useCallback(() => {
    let target: HTMLElement | null = null;
    for (const item of itemsRef.current.values()) {
      const active = item.active ?? item.el.getAttribute("aria-selected") === "true";
      if (active) {
        target = item.el;
        break;
      }
    }
    // 用布局坐标（offsetLeft/Top），避免把 hover 缩放等 transform 算进去
    if (!target || target.offsetWidth === 0 || target.offsetHeight === 0) {
      setPill(null);
      return;
    }
    setPill({ x: target.offsetLeft, y: target.offsetTop, w: target.offsetWidth, h: target.offsetHeight });
    animatedRef.current = true;
  }, []);

  return { register, measure, pill, version, animatedRef };
}

function useIslandResize(containerRef: React.RefObject<HTMLElement | null>, measure: () => void) {
  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(el);
    return () => ro.disconnect();
  }, [containerRef, measure]);
}

function IslandPill({
  pill,
  bg,
}: {
  pill: { x: number; y: number; w: number; h: number } | null;
  bg: string;
}) {
  if (!pill) return null;
  return (
    <Box
      aria-hidden
      pointerEvents="none"
      position="absolute"
      top={0}
      left={0}
      zIndex={0}
      borderRadius="lg"
      bg={bg}
      w={`${pill.w}px`}
      h={`${pill.h}px`}
      style={{
        ...continuousCornerStyle,
        transform: `translate(${pill.x}px, ${pill.y}px)`,
        willChange: "transform",
        transition: PILL_TRANSITION,
      }}
    />
  );
}

const islandContainerProps = {
  position: "relative" as const,
  gap: 2,
  w: "max-content",
  maxW: "100%",
  minW: 0,
  py: 2,
  px: 2,
  borderRadius: "3xl",
  boxShadow: "none",
  border: "1px solid",
  flexWrap: "nowrap" as const,
  overflowX: "auto" as const,
  overscrollBehaviorX: "contain" as const,
  sx: hideScrollbar,
};

const tabItemProps = {
  position: "relative" as const,
  zIndex: 1,
  px: 4,
  py: 2,
  // lg（--nb-r 放大后约 16px）在页签高度下是圆角矩形而非胶囊，配合连续曲率
  borderRadius: "lg",
  fontSize: "sm",
  fontWeight: 500,
  whiteSpace: "nowrap",
  flexShrink: 0,
  style: continuousCornerStyle,
  transition: "color 0.2s cubic-bezier(0.4, 0, 0.2, 1)",
};

/** 岛式页签容器（Chakra Tabs 体系） */
export function IslandTabs(props: TabsProps) {
  return <Tabs variant="unstyled" {...props} />;
}

/** wrap 模式：页签超出时换行成多行，而不是横向滚动 */
const wrapContainerProps = {
  w: "100%",
  maxW: "100%",
  flexWrap: "wrap" as const,
  overflowX: "visible" as const,
};

export function IslandTabList({
  children,
  framed = true,
  wrap = false,
  ...props
}: TabListProps & { framed?: boolean; wrap?: boolean }) {
  const styles = useIslandStyle();
  const { register, measure, pill, version } = useIslandBar();
  const { selectedIndex } = useTabsContext();
  const containerRef = useRef<HTMLDivElement>(null);
  // 页签超出容器宽度时（wrap=false）：滚轮 / 触控板横向滑动 + 按住拖拽滚动（触摸屏走原生滑动）
  const dragScroll = useDragScroll<HTMLDivElement>(containerRef, !wrap, 6, "x");
  // Chakra 页签「聚焦即选中」：可滚动时阻止按下默认聚焦，避免按住拖拽页签条时顺带切换页签；
  // 普通点击仍会正常派发 click 并选中页签。
  const handleMouseDown = useCallback((e: ReactMouseEvent<HTMLDivElement>) => {
    if (wrap) return;
    const el = containerRef.current;
    if (el && el.scrollWidth > el.clientWidth + 1) e.preventDefault();
  }, [wrap]);
  const ctx = useMemo(() => ({ register }), [register]);

  useLayoutEffect(() => {
    measure();
  }, [measure, version, selectedIndex]);

  useIslandResize(containerRef, measure);

  return (
    <IslandContext.Provider value={ctx}>
      <TabList
        ref={containerRef}
        {...islandContainerProps}
        {...(wrap ? wrapContainerProps : null)}
        {...dragScroll}
        onMouseDown={handleMouseDown}
        {...(framed
          ? {
              bg: styles.islandBg,
              border: styles.liquidGlassEnabled ? "none" : "1px solid",
              borderColor: styles.islandBorder,
              backdropFilter: styles.backdropFilter,
            }
          : {
              bg: "transparent",
              border: "none",
              boxShadow: "none",
              px: 0,
              py: 0,
              backdropFilter: undefined,
            })}
        {...props}
      >
        {framed && styles.liquidGlassEnabled && (
          <Box aria-hidden style={getBorderGlowStyle(styles.glowColor)} />
        )}
        <IslandPill pill={pill} bg={styles.pillBg} />
        {children}
      </TabList>
    </IslandContext.Provider>
  );
}

export function IslandTab({ icon, children, ...props }: TabProps & { icon?: ReactNode }) {
  const ctx = useContext(IslandContext);
  const id = useId();
  const ref = useRef<HTMLButtonElement>(null);
  const { idleColor, activeColor, hoverBg } = useIslandStyle();

  useLayoutEffect(() => {
    ctx?.register(id, ref.current, undefined);
    return () => ctx?.register(id, null, undefined);
  }, [ctx, id]);

  return (
    <Tab
      ref={ref}
      {...tabItemProps}
      color={idleColor}
      // 悬停：主题色半透明底，文字保持常驻色
      _hover={{ bg: hoverBg }}
      // 选中态底色由滑动高亮块承担，自身保持透明避免叠色
      _selected={{ color: activeColor, fontWeight: 600, _hover: { bg: "transparent", color: activeColor } }}
      {...props}
    >
      {icon && (
        <Box as="span" mr={2} display="inline-flex" alignItems="center">
          {icon}
        </Box>
      )}
      {children}
    </Tab>
  );
}

/** 非 Chakra Tabs 的自绘岛式页签栏 */
export function IslandTabBar({ children, ...props }: BoxProps) {
  const styles = useIslandStyle();
  const { register, measure, pill, version } = useIslandBar();
  const containerRef = useRef<HTMLDivElement>(null);
  const ctx = useMemo(() => ({ register }), [register]);

  useLayoutEffect(() => {
    measure();
  }, [measure, version]);

  useIslandResize(containerRef, measure);

  return (
    <IslandContext.Provider value={ctx}>
      <Box
        ref={containerRef}
        display="flex"
        alignItems="center"
        {...islandContainerProps}
        bg={styles.islandBg}
        border={styles.liquidGlassEnabled ? "none" : "1px solid"}
        borderColor={styles.islandBorder}
        backdropFilter={styles.backdropFilter}
        {...props}
      >
        {styles.liquidGlassEnabled && (
          <Box aria-hidden style={getBorderGlowStyle(styles.glowColor)} />
        )}
        <IslandPill pill={pill} bg={styles.pillBg} />
        {children}
      </Box>
    </IslandContext.Provider>
  );
}

export function IslandTabItem({
  active,
  icon,
  children,
  ...props
}: BoxProps & { active: boolean; icon?: ReactNode }) {
  const ctx = useContext(IslandContext);
  const id = useId();
  const ref = useRef<HTMLButtonElement>(null);
  const { idleColor, activeColor, hoverBg } = useIslandStyle();

  useLayoutEffect(() => {
    ctx?.register(id, ref.current, active);
    return () => ctx?.register(id, null, false);
  }, [ctx, id, active]);

  return (
    <Box
      as="button"
      ref={ref}
      {...tabItemProps}
      cursor="pointer"
      color={active ? activeColor : idleColor}
      fontWeight={active ? 600 : 500}
      // 悬停：主题色半透明底；选中态底色由滑动高亮块承担，自身保持透明
      _hover={active ? { bg: "transparent", color: activeColor } : { bg: hoverBg }}
      {...props}
    >
      {icon && (
        <Box as="span" mr={2} display="inline-flex" alignItems="center">
          {icon}
        </Box>
      )}
      {children}
    </Box>
  );
}
