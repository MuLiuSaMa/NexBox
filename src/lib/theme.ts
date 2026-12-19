import { extendTheme, theme as chakraTheme, type ThemeConfig } from "@chakra-ui/react";

export const LS_THEME_MODE = "nexbox-theme-mode";
export type ThemeMode = "light" | "dark" | "system";

/** 判断任意值是否为合法的主题模式 */
export function isThemeMode(v: unknown): v is ThemeMode {
  return v === "light" || v === "dark" || v === "system";
}

/** 同步读取持久化的主题模式：light/dark/system，无记录时默认跟随系统 */
export function readInitialThemeMode(): ThemeMode {
  try {
    const m = localStorage.getItem(LS_THEME_MODE);
    if (isThemeMode(m)) return m;

    // 迁移：老版本只有 chakra-ui-color-mode，尊重既有显式选择。
    // 注意：新版本每次应用主题都会写 chakra-ui-color-mode（托盘菜单跨窗口同步依赖该键），
    // 因此仅凭该键无法区分"用户选了浅色"与"跟随系统时系统恰好是浅色"。
    // 若直接迁移会把 system 误判成 light/dark 并固化，故此后不再据此推断；
    // 真实模式由 ThemeModeProvider 从 settings.json 恢复。
  } catch {
    // localStorage 不可用时返回默认跟随系统
  }
  return "system";
}

/** 系统是否偏好深色 */
export function systemPrefersDark(): boolean {
  try {
    return window.matchMedia("(prefers-color-scheme: dark)").matches;
  } catch {
    return false;
  }
}

/** 把主题模式解析为具体的浅/深方案 */
export function resolveScheme(mode: ThemeMode): "light" | "dark" {
  if (mode === "light") return "light";
  if (mode === "dark") return "dark";
  return systemPrefersDark() ? "dark" : "light";
}

/** 根据持久化主题模式的解析浅/深，用作首帧初始 colorMode、避免闪烁 */
function readInitialScheme(): "light" | "dark" {
  return resolveScheme(readInitialThemeMode());
}

const config: ThemeConfig = {
  initialColorMode: readInitialScheme(),
  useSystemColorMode: false,
};

const unifiedCheckboxSize = {
  control: {
    w: "20px",
    h: "20px",
    "--checkbox-size": "20px",
  },
  label: {
    fontSize: "sm",
    marginStart: "10px",
    lineHeight: "1.4",
  },
  icon: {
    fontSize: "13px",
  },
};

const roundedCheckMask = `url("data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3 8.4L6.2 11.5L13 4.7" fill="none" stroke="white" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/></svg>'
)}")`;

const dropdownGlassStyle = {
  backgroundColor:
    "var(--nexbox-dropdown-bg, rgba(255,255,255,0.72)) !important",
  borderColor:
    "var(--nexbox-dropdown-border, rgba(255,255,255,0.72)) !important",
  boxShadow:
    "var(--nexbox-dropdown-shadow, 0 18px 48px rgba(15,23,42,0.16)) !important",
  backdropFilter:
    "var(--nexbox-dropdown-blur, blur(14px) saturate(1.25)) !important",
  WebkitBackdropFilter:
    "var(--nexbox-dropdown-blur, blur(14px) saturate(1.25)) !important",
} as const;

const theme = extendTheme({
  config,
  fonts: {
    heading: 'var(--app-font-family, Inter), system-ui, sans-serif',
    body: 'var(--app-font-family, Inter), system-ui, sans-serif',
  },
  /**
   * 圆角尺度：全部由 index.css 的 --nb-r 基准单位派生，
   * 改一个变量就能整体放大／缩小，比例与原设计一致（--nb-r: 4px 即原尺度）。
   */
  radii: {
    none: "0",
    sm: "calc(var(--nb-r) * 0.5)",
    base: "calc(var(--nb-r) * 1)",
    md: "calc(var(--nb-r) * 1.5)",
    lg: "calc(var(--nb-r) * 2)",
    xl: "calc(var(--nb-r) * 3)",
    "2xl": "calc(var(--nb-r) * 4)",
    "3xl": "calc(var(--nb-r) * 6)",
    full: "9999px",
  },
  colors: {
    brand: {
      50: "#eef2ff",
      100: "#e0e7ff",
      200: "#c7d2fe",
      300: "#a5b4fc",
      400: "#818cf8",
      500: "#6366f1",
      600: "#4f46e5",
      700: "#4338ca",
      800: "#3730a3",
      900: "#312e81",
    },
  },
  styles: {
    global: (props: { colorMode: string }) => ({
      body: {
        bg: props.colorMode === 'dark' ? '#000000' : '#f7fafc',
        color: props.colorMode === 'dark' ? '#e0e0e0' : '#1a202c',
      },
      ".chakra-modal__overlay": {
        backdropFilter: "var(--nexbox-modal-backdrop-blur, blur(10px) saturate(1.15))",
        WebkitBackdropFilter: "var(--nexbox-modal-backdrop-blur, blur(10px) saturate(1.15))",
      },
      // 弹窗内容统一只做淡入淡出，移除 Chakra 默认的 scale 缩放动画。
      "section.chakra-modal__content": {
        transform: "none !important",
      },
      // 弹窗不能有玻璃：内部控件全部去掉模糊与玻璃描边，改用实色底。
      "section.chakra-modal__content :is(.jelly-bounce-card, .jelly-bounce-button, [data-backdrop-filter])":
        {
          backdropFilter: "none !important",
          WebkitBackdropFilter: "none !important",
        },
      "section.chakra-modal__content .jelly-bounce-card": {
        backgroundColor:
          props.colorMode === "dark" ? "#2d3748 !important" : "#f7fafc !important",
        borderColor:
          props.colorMode === "dark" ? "#4a5568 !important" : "#e2e8f0 !important",
        color: props.colorMode === "dark" ? "#ffffff !important" : "gray.900 !important",
        textShadow: "none !important",
      },
      "section.chakra-modal__content [data-liquid-glass-glow]": {
        display: "none !important",
      },
      ".chakra-menu__menu-list": dropdownGlassStyle,
      ".chakra-popover__content": {
        ...dropdownGlassStyle,
        "--popper-arrow-bg":
          "var(--nexbox-dropdown-arrow-bg, rgba(255,255,255,0.9)) !important",
        "--popper-arrow-shadow-color":
          "var(--nexbox-dropdown-border, rgba(255,255,255,0.72)) !important",
      },
    }),
  },
  components: {
    Checkbox: {
      baseStyle: {
        container: {
          cursor: "pointer",
        },
        control: {
          w: "20px",
          h: "20px",
          "--checkbox-size": "20px",
          borderWidth: "2px",
          borderRadius: "6px",
          transition:
            "background-color 0.15s ease, border-color 0.15s ease, box-shadow 0.15s ease",
          "&[data-checked]:not([data-indeterminate])": {
            "& svg, & > div": {
              display: "none",
            },
            "&::after": {
              content: '""',
              display: "block",
              width: "14px",
              height: "14px",
              backgroundColor: "currentColor",
              maskImage: roundedCheckMask,
              maskRepeat: "no-repeat",
              maskPosition: "center",
              maskSize: "contain",
              WebkitMaskImage: roundedCheckMask,
              WebkitMaskRepeat: "no-repeat",
              WebkitMaskPosition: "center",
              WebkitMaskSize: "contain",
            },
          },
          "&[data-indeterminate] svg": {
            width: "14px",
            height: "14px",
          },
          "&[data-indeterminate] svg line": {
            strokeLinecap: "round",
            strokeWidth: "3.6",
          },
        },
        label: {
          fontSize: "sm",
          marginStart: "10px",
          lineHeight: "1.4",
        },
        icon: {
          fontSize: "13px",
        },
      },
      sizes: {
        sm: unifiedCheckboxSize,
        md: unifiedCheckboxSize,
        lg: unifiedCheckboxSize,
      },
    },
    Button: {
      baseStyle: {
        borderRadius: "xl",
        fontWeight: "medium",
      },
      variants: {
        outline: (props: Record<string, unknown>) => {
          const buttonVariants = chakraTheme.components?.Button?.variants as unknown as
            | Record<string, unknown>
            | undefined;
          const defaultVariant = buttonVariants?.outline as
            | ((variantProps: unknown) => Record<string, unknown>)
            | undefined;
          return {
            ...(defaultVariant ? defaultVariant(props) : {}),
            "html[data-liquid-glass] &": {
              bg: "var(--nexbox-glass-button-bg)",
              color: "var(--nexbox-glass-button-color)",
              border: "1px solid var(--nexbox-glass-button-border)",
              borderColor: "var(--nexbox-glass-button-border)",
              backdropFilter: "var(--nexbox-glass-button-filter)",
              WebkitBackdropFilter: "var(--nexbox-glass-button-filter)",
              transform: "translateZ(0)",
              WebkitBackfaceVisibility: "hidden",
              backfaceVisibility: "hidden",
              transition:
                "background 0.45s cubic-bezier(0.4, 0, 0.2, 1), border-color 0.45s cubic-bezier(0.4, 0, 0.2, 1), backdrop-filter 0.45s cubic-bezier(0.4, 0, 0.2, 1)",
              "&::after": {
                content: '""',
                position: "absolute",
                inset: "-1px",
                borderRadius: "inherit",
                padding: "1px",
                background: "var(--nexbox-glass-button-border)",
                WebkitMask:
                  "linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)",
                WebkitMaskComposite: "xor",
                maskComposite: "exclude",
                pointerEvents: "none",
              },
              _hover: {
                bg: "var(--nexbox-glass-button-bg-hover)",
                borderColor: "var(--nexbox-glass-button-border)",
              },
              _active: {
                bg: "var(--nexbox-glass-button-bg-active)",
              },
              '&[aria-expanded="true"]': {
                bg: "var(--nexbox-glass-button-bg-hover)",
                borderColor: "var(--nexbox-glass-button-border)",
              },
            },
          };
        },
      },
    },
    Menu: {
      baseStyle: {
        list: {
          borderRadius: "2xl",
          ...dropdownGlassStyle,
        },
        item: {
          borderRadius: "xl",
          bg: "transparent",
          _focus: {
            bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))",
          },
          _active: {
            bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))",
          },
          _expanded: {
            bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))",
          },
        },
      },
    },
    Card: {
      baseStyle: {
        container: {
          borderRadius: "3xl",
          bg: undefined,
          borderColor: undefined,
          borderWidth: undefined,
        },
      },
    },
    Tooltip: {
      baseStyle: {
        // 由 BackgroundProvider 通过 CSS 变量驱动：跟随液态玻璃开关与深浅主题
        bg: "var(--nexbox-tooltip-bg, #ffffff)",
        color: "var(--nexbox-tooltip-fg, #1a1a1a)",
        // 覆盖默认 css var，使箭头颜色与胶囊背景一致
        "--tooltip-bg": "var(--nexbox-tooltip-bg, #ffffff)",
        "--tooltip-fg": "var(--nexbox-tooltip-fg, #1a1a1a)",
        "--popper-arrow-bg": "var(--nexbox-tooltip-bg, #ffffff)",
        px: "8px",
        py: "2px",
        borderRadius: "full", // 胶囊全圆角
        fontWeight: "medium",
        fontSize: "xs",
        backdropFilter: "var(--nexbox-tooltip-blur, none)",
        WebkitBackdropFilter: "var(--nexbox-tooltip-blur, none)",
        border: "1px solid",
        borderColor: "var(--nexbox-tooltip-border, rgba(0,0,0,0.10))",
        maxW: "xs",
        zIndex: "tooltip",
      },
      // 全局兜底：点一下提示框即关闭、关闭零延迟，避免部分情况下悬浮提示常驻不消失
      defaultProps: {
        closeOnMouseDown: true,
        closeDelay: 0,
        openDelay: 150,
      },
    },
  },
});

export default theme;
