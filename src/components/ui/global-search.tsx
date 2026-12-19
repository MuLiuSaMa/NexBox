import { Box, Input, InputGroup, InputLeftElement, VStack, Text, HStack, Icon, Kbd } from "@chakra-ui/react";
import { Search } from "lucide-react";
import { useState, useEffect, useRef, useCallback, useMemo } from "react";
import { useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { useBackground } from "@/contexts/background-context";
import { useThemeColor } from "@/contexts/theme-color-context";
import { useAppStartup } from "@/contexts/app-startup-context";
import {
  searchIndex,
  categoryLabels,
  categoryOrder,
  getThirdPartyToolIcon,
  type SearchItem,
} from "@/config/search-index";
import { invoke } from "@tauri-apps/api/core";
import { IS_STORE_BUILD } from "@/lib/build-flags";
import { useDynamicIsland } from "@/components/ui/dynamic-island";

import { useColorValue } from "@/hooks/use-color-value";
import { getBorderGlowStyle } from "@/hooks/use-glow-effect";

const EXPAND_ENTER_TRANSITION = "260ms cubic-bezier(0.22, 1, 0.36, 1)";
const EXPAND_EXIT_TRANSITION = "180ms cubic-bezier(0.4, 0, 1, 1)";

interface GroupedResults {
  [key: string]: SearchItem[];
}

function matchSearch(query: string, item: SearchItem, t: (key: string) => string): boolean {
  const lowerQuery = query.toLowerCase();
  const name = t(item.nameKey).toLowerCase();
  const keywords = item.keywords?.map((k) => k.toLowerCase()) || [];

  if (name.includes(lowerQuery)) return true;

  for (const keyword of keywords) {
    if (keyword.includes(lowerQuery)) return true;
  }

  return false;
}

export function GlobalSearch() {
  const cm = useColorValue();
  const { t } = useTranslation();
  const navigate = useNavigate();
  const toast = useDynamicIsland("search");
  const { liquidGlassEnabled, liquidGlassBlur } = useBackground();
  const { getActiveColor, getContrastTextColor } = useThemeColor();
  const { tools } = useAppStartup();

  const [isOpen, setIsOpen] = useState(false);
  // keydown 监听 deps 为空，用 ref 读取最新的开关状态
  const isOpenRef = useRef(false);
  isOpenRef.current = isOpen;
  const [query, setQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [results, setResults] = useState<GroupedResults>({});
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [flatResults, setFlatResults] = useState<SearchItem[]>([]);

  const inputRef = useRef<HTMLInputElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const debounceTimerRef = useRef<NodeJS.Timeout | null>(null);

  const activeBg = getActiveColor();
  const activeIconColor = getContrastTextColor();

  // 模糊立即生效
  const effectiveBlur = liquidGlassEnabled ? liquidGlassBlur : 0;
  const dropdownBackdropFilter = liquidGlassEnabled
    ? `blur(var(--nexbox-liquid-glass-blur, ${effectiveBlur}px)) saturate(1)`
    : "none";
  const dropdownShadow =
    "0 25px 50px -12px rgba(0, 0, 0, 0.25)";
  const expandTransition = isOpen
    ? EXPAND_ENTER_TRANSITION
    : EXPAND_EXIT_TRANSITION;

  const inputBg = cm(
    liquidGlassEnabled ? "rgba(255,255,255,0.25)" : "rgba(255,255,255,0.9)",
    liquidGlassEnabled ? "rgba(0,0,0,0.25)" : "rgba(17,17,17,0.95)"
  );
  const inputBorderColor = cm(
    liquidGlassEnabled ? "rgba(255,255,255,0.8)" : "rgba(200,200,200,0.3)",
    liquidGlassEnabled ? "rgba(255,255,255,0.5)" : "rgba(51,51,51,0.5)"
  );
  const textColor = cm("gray.700", "#ffffff");
  const placeholderColor = cm("gray.500", "gray.400");
  const resultItemHoverBg = cm("gray.100", "gray.700");
  const kbdBg = cm("gray.100", "gray.700");
  const categoryColor = cm("gray.500", "gray.400");
  const noResultColor = cm("gray.400", "gray.500");
  const glowColor = cm("rgba(255,255,255,0.8)", "rgba(255,255,255,0.5)");

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "k") {
        e.preventDefault();
        setIsOpen(true);
        setTimeout(() => inputRef.current?.focus(), 0);
      }
      if (e.key === "Escape" && isOpenRef.current) {
        // 搜索浮层打开时 Esc 只关闭浮层，不触发全局 Esc 返回
        e.stopPropagation();
        setIsOpen(false);
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setIsOpen(false);
      }
    };

    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  useEffect(() => {
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
    }

    debounceTimerRef.current = setTimeout(() => {
      setDebouncedQuery(query);
    }, 150);

    return () => {
      if (debounceTimerRef.current) {
        clearTimeout(debounceTimerRef.current);
      }
    };
  }, [query]);

  useEffect(() => {
    if (isOpen) return;
    const timer = window.setTimeout(() => setQuery(""), 240);
    return () => window.clearTimeout(timer);
  }, [isOpen]);

  const allSearchItems = useMemo(() => {
    const items: SearchItem[] = [...searchIndex];

    // 商店版不把第三方工具作为可执行搜索结果（商店政策 10.1.5 / 10.2.3）
    if (!IS_STORE_BUILD) {
      tools.forEach((tool) => {
        items.push({
          id: tool.id,
          nameKey: `tools.tools.${tool.id}`,
          path: "/tools",
          icon: getThirdPartyToolIcon(tool.id),
          category: "thirdparty-tool",
          keywords: [tool.name, tool.description, tool.category],
          action: "run-tool",
          toolId: tool.id,
        });
      });
    }

    return items;
  }, [tools]);

  useEffect(() => {
    if (!debouncedQuery.trim()) {
      setResults({});
      setFlatResults([]);
      setSelectedIndex(0);
      return;
    }

    const matched = allSearchItems.filter((item) => matchSearch(debouncedQuery, item, t));

    const grouped: GroupedResults = {};
    categoryOrder.forEach((cat) => {
      grouped[cat] = [];
    });

    matched.forEach((item) => {
      if (grouped[item.category]) {
        grouped[item.category].push(item);
      }
    });

    Object.keys(grouped).forEach((key) => {
      if (grouped[key].length === 0) {
        delete grouped[key];
      }
    });

    setResults(grouped);

    const flat: SearchItem[] = [];
    categoryOrder.forEach((cat) => {
      if (grouped[cat]) {
        flat.push(...grouped[cat]);
      }
    });
    setFlatResults(flat);
    setSelectedIndex(0);
  }, [debouncedQuery, t, allSearchItems]);

  const handleSelect = useCallback(
    async (item: SearchItem) => {
      if (item.action === "run-tool" && item.toolId) {
        try {
          await invoke("run_tool", { toolId: item.toolId });
        } catch (error) {
          toast({
            title: t("tools.messages.runFailed"),
            description: String(error),
            status: "error",
            duration: 3000,
            isClosable: true,
          });
        }
      } else {
        navigate(item.path);
      }
      setIsOpen(false);
    },
    [navigate, toast, t]
  );

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelectedIndex((prev) => (prev < flatResults.length - 1 ? prev + 1 : prev));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelectedIndex((prev) => (prev > 0 ? prev - 1 : 0));
    } else if (e.key === "Enter" && flatResults[selectedIndex]) {
      e.preventDefault();
      handleSelect(flatResults[selectedIndex]);
    }
  };

  const totalResults = flatResults.length;

  return (
    <Box id="global-search" position="relative" ref={containerRef}>
      <InputGroup
        size="sm"
        w="180px"
        onMouseDown={(e) => {
          // 只有鼠标真实按下搜索框才展开下拉。
          // 不能用 onFocus：Chakra Modal 关闭时会焦点恢复（把焦点还给弹窗打开前的元素），
          // 若此前焦点恰好在搜索框，恢复聚焦会误触发 withTrusted 事件导致搜索框自己弹出来。
          e.stopPropagation();
          setIsOpen(true);
        }}
      >
        <InputLeftElement pointerEvents="none">
          <Icon as={Search} boxSize={4} color={placeholderColor} />
        </InputLeftElement>
        <Input
          ref={inputRef}
          placeholder={t("search.placeholder")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={handleKeyDown}
          bg={inputBg}
          borderColor={inputBorderColor}
          color={textColor}
          borderRadius="lg"
          _placeholder={{ color: placeholderColor }}
          _focus={{
            borderColor: activeBg,
            boxShadow: `0 0 0 1px ${activeBg}`,
          }}
          backdropFilter={`blur(var(--nexbox-liquid-glass-blur, ${effectiveBlur}px))`}
          sx={{
            transform: "translateZ(0)",
            WebkitTransform: "translateZ(0)",
            willChange: "auto",
            transition: "backdrop-filter 0.45s cubic-bezier(0.4, 0, 0.2, 1)",
          }}
          pr="60px"
        />
        {!isOpen && (
          <Box position="absolute" right={3} top="50%" transform="translateY(-50%)">
            <HStack spacing={1}>
              <Kbd fontSize="10px" px={1} py={0.5} borderRadius="md" bg={kbdBg}>
                Ctrl
              </Kbd>
              <Kbd fontSize="10px" px={1} py={0.5} borderRadius="md" bg={kbdBg}>
                K
              </Kbd>
            </HStack>
          </Box>
        )}
      </InputGroup>

      <div
        data-state={isOpen ? "open" : "closed"}
        aria-hidden={!isOpen}
        inert={!isOpen}
        style={{
          position: "absolute",
          top: "calc(100% + 8px)",
          left: 0,
          width: "320px",
          zIndex: 1000,
          pointerEvents: isOpen ? "auto" : "none",
          visibility: isOpen ? "visible" : "hidden",
          transform: isOpen ? "translateY(0)" : "translateY(-6px)",
          transition: `transform ${expandTransition}, visibility 0s linear ${
            isOpen ? "0s" : "200ms"
          }`,
        }}
      >
        <Box
          data-backdrop-filter
          style={{
            backgroundColor: isOpen ? inputBg : "rgba(0, 0, 0, 0)",
            borderColor: isOpen
              ? (liquidGlassEnabled ? "transparent" : inputBorderColor)
              : "rgba(0, 0, 0, 0)",
            boxShadow: isOpen ? dropdownShadow : "0 0 0 0 rgba(0, 0, 0, 0)",
            backdropFilter: dropdownBackdropFilter,
            WebkitBackdropFilter: dropdownBackdropFilter,
            transition: `background-color ${expandTransition}, border-color ${expandTransition}, box-shadow ${expandTransition}`,
          }}
          sx={{
            transform: "translateZ(0)",
            WebkitTransform: "translateZ(0)",
            willChange: "auto",
            "&::-webkit-scrollbar": {
              width: "4px",
            },
            "&::-webkit-scrollbar-track": {
              background: "transparent",
            },
            "&::-webkit-scrollbar-thumb": {
              background: activeBg,
              borderRadius: "2px",
            },
          }}
          border={liquidGlassEnabled ? "none" : "1px solid"}
          borderRadius="xl"
          maxH="400px"
          overflowY="auto"
          py={2}
        >
          <div
            style={{
              opacity: isOpen ? 1 : 0,
              transition: `opacity ${expandTransition}`,
            }}
          >
            {liquidGlassEnabled && (
              <Box aria-hidden style={getBorderGlowStyle(glowColor)} />
            )}
            {totalResults === 0 ? (
              <Text px={4} py={3} color={noResultColor} fontSize="sm" textAlign="center">
                {query.trim() ? t("search.noResults") : t("search.typeToSearch") || "输入关键词搜索..."}
              </Text>
            ) : (
              <VStack align="stretch" spacing={1}>
                {categoryOrder.map((category) => {
                  const items = results[category];
                  if (!items || items.length === 0) return null;

                  return (
                    <Box key={category}>
                      <Text px={4} py={1} fontSize="xs" fontWeight="medium" color={categoryColor} textTransform="uppercase">
                        {t(categoryLabels[category])}
                      </Text>
                      {items.map((item) => {
                        const globalIndex = flatResults.indexOf(item);
                        const isSelected = globalIndex === selectedIndex;

                        return (
                          <Box
                            key={item.id}
                            px={3}
                            py={2}
                            mx={2}
                            borderRadius="lg"
                            cursor="pointer"
                            bg={isSelected ? activeBg : "transparent"}
                            color={isSelected ? activeIconColor : textColor}
                            onMouseEnter={() => setSelectedIndex(globalIndex)}
                            onClick={() => handleSelect(item)}
                            transition="all 0.15s"
                            _hover={{
                              bg: isSelected ? activeBg : resultItemHoverBg,
                            }}
                          >
                            <HStack spacing={3}>
                              <Icon as={item.icon} boxSize={4} />
                              <Text fontSize="sm" fontWeight="medium">
                                {t(item.nameKey)}
                              </Text>
                            </HStack>
                          </Box>
                        );
                      })}
                    </Box>
                  );
                })}
              </VStack>
            )}
          </div>
        </Box>
      </div>
    </Box>
  );
}
