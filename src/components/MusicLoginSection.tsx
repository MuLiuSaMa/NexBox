import { useEffect, useRef, useState } from "react";
import { HStack, VStack, Button, Text, IconButton, Tooltip, Avatar, Box, Badge, Modal, ModalContent, ModalHeader, ModalCloseButton, ModalBody, Menu, MenuButton, MenuList, MenuItem, Spinner, Input } from "@chakra-ui/react";
import { QRCodeSVG } from "qrcode.react";
import { invoke } from "@tauri-apps/api/core";
import { useDynamicIsland } from "@/components/ui/dynamic-island";
import {
  ExternalLink,
  LogOut,
  Crown,
  Plus,
  ChevronDown,
  Check,
  Construction,
  Gift,
  CalendarCheck,
} from "lucide-react";
import { useShallow } from "zustand/react/shallow";
import { useMusicStore, coverProxyUrl } from "@/stores/music-store";
import { useThemeColor } from "@/contexts/theme-color-context";
import type { MusicProvider, LoginInfo } from "@/types/music";

import { useColorValue } from "@/hooks/use-color-value";
import { BlurredModalOverlay } from "@/components/special/blurred-modal-overlay";
interface ProviderOption {
  id: MusicProvider;
  name: string;
  desc: string;
  color: string;
  logo: string;
  /** 开发中：仅展示，不响应交互 */
  disabled?: boolean;
}

const PROVIDERS: ProviderOption[] = [
  {
    id: "netease",
    name: "网易云音乐",
    desc: "海量曲库 · 歌单 · 云村社区",
    color: "#C20C0C",
    logo: "/music-providers/wyy.webp",
  },
  {
    id: "kugou",
    name: "酷狗音乐",
    desc: "千万曲库 · 高品质音效",
    color: "#00A0E9",
    logo: "/music-providers/kugou.webp",
  },
  {
    id: "kugou_concept",
    name: "酷狗概念版",
    desc: "概念版曲库 · 每日签到领 VIP",
    color: "#00A0E9",
    logo: "/music-providers/kugou-concept.webp",
  },
  {
    id: "qqmusic",
    name: "QQ 音乐",
    desc: "海量曲库 · Hi-Res · 精准推荐",
    color: "#FEC135",
    logo: "/music-providers/qqmusic.webp",
  },
  {
    id: "migu",
    name: "咪咕音乐",
    desc: "华语曲库 · 臻品音质",
    color: "#FF69B4",
    logo: "/music-providers/migu.webp",
  },
  {
    id: "qishui",
    name: "汽水音乐",
    desc: "字节曲库 · 视频热门 BGM",
    color: "#22C55E",
    logo: "/music-providers/qishui.webp",
  },
];

/** 平台 Logo 圆角图片容器（用于选择 Modal 与下拉菜单） */
function ProviderLogo({ src, size = 40, rounded = "lg" }: { src: string; size?: number; rounded?: string }) {
  return (
    <Box
      w={`${size}px`}
      h={`${size}px`}
      borderRadius={rounded}
      data-corner={rounded === "full" ? "round" : undefined}
      overflow="hidden"
      flexShrink={0}
      bg="white"
      display="flex"
      alignItems="center"
      justifyContent="center"
    >
      <img
        src={src}
        alt=""
        style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
        draggable={false}
      />
    </Box>
  );
}

/** 会员徽章（各平台统一样式）：VIP 与 SVIP 同款金底，只有文字不同；非会员显示「普通用户」 */
export function VipBadge({
  isVip,
  isSvip,
  fallbackColor,
}: {
  isVip?: boolean;
  isSvip?: boolean;
  fallbackColor: string;
}) {
  if (!isSvip && !isVip) {
    return (
      <Text color={fallbackColor} fontSize="xs">
        普通用户
      </Text>
    );
  }
  return (
    <Box
      as="span"
      display="inline-flex"
      alignItems="center"
      gap={1}
      px={1.5}
      py={0.5}
      borderRadius="sm"
      fontSize="10px"
      fontWeight="bold"
      bg="linear-gradient(135deg, #f6d365 0%, #fda085 50%, #f6d365 100%)"
      color="#5a3000"
    >
      <Crown size={10} strokeWidth={2.5} />
      {isSvip ? "SVIP" : "VIP"}
    </Box>
  );
}

export function MusicLoginSection() {
  const cm = useColorValue();
  const {
    loginInfo,
    loginInfos,
    playbackSource,
    proxyPort,
    logout,
    openLoginWindow,
    switchPlaybackSource,
    qishuiQrOpen,
    qishuiQrUrl,
    qishuiQrLoading,
    qishuiQrStatus,
    openQishuiQr,
    closeQishuiQr,
  } = useMusicStore(
    useShallow((s) => ({
      loginInfo: s.loginInfo,
      loginInfos: s.loginInfos,
      playbackSource: s.playbackSource,
      proxyPort: s.proxyPort,
      logout: s.logout,
      openLoginWindow: s.openLoginWindow,
      switchPlaybackSource: s.switchPlaybackSource,
      qishuiQrOpen: s.qishuiQrOpen,
      qishuiQrUrl: s.qishuiQrUrl,
      qishuiQrLoading: s.qishuiQrLoading,
      qishuiQrStatus: s.qishuiQrStatus,
      openQishuiQr: s.openQishuiQr,
      closeQishuiQr: s.closeQishuiQr,
    }))
  );
  const { getActiveColor, getContrastTextColor } = useThemeColor();
  const toast = useDynamicIsland("music");
  const [isSelecting, setIsSelecting] = useState(false);
  const [conceptModalOpen, setConceptModalOpen] = useState(false);

  // 其他入口（如歌单加载失败提示「重新登录」）请求打开概念版登录弹窗
  useEffect(() => {
    const open = () => setConceptModalOpen(true);
    window.addEventListener("nexbox:open-kugou-concept-login", open);
    return () => window.removeEventListener("nexbox:open-kugou-concept-login", open);
  }, []);

  const activeColor = getActiveColor();
  const contrastText = getContrastTextColor();

  const textColor = cm("gray.800", "#ffffff");
  const subTextColor = cm("gray.500", "#ffffff");
  const modalBg = cm("white", "#1a1a1a");
  const modalBorder = cm("gray.200", "#333333");
  const menuBg = cm("white", "#1a1a1a");
  const menuBorder = cm("gray.200", "#333333");
  const menuHoverBg = cm("gray.50", "#252525");

  // 已登录的平台数量
  const loggedInProviders = PROVIDERS.filter((p) => !p.disabled && loginInfos[p.id]?.logged_in);
  const hasMultipleLoggedIn = loggedInProviders.length > 1;

  // 处理平台选择点击（开发中平台仅提示，不响应）
  const handleProviderClick = (p: ProviderOption) => {
    if (p.disabled) {
      toast({
        title: `${p.name} 正在开发中`,
        description: "该平台暂未上线，敬请期待",
        status: "info",
        duration: 2500,
        isClosable: true,
      });
      return;
    }
    setIsSelecting(false);
    if (loginInfos[p.id]?.logged_in) {
      switchPlaybackSource(p.id);
    } else if (p.id === "kugou_concept") {
      setConceptModalOpen(true);
    } else {
      openLoginWindow(p.id);
    }
  };

  const isConceptCurrent = loginInfo?.provider === "kugou_concept" && !!loginInfo?.logged_in;

  const handleConceptSign = async () => {
    try {
      const r = await useMusicStore.getState().kugouConceptSign();
      toast({
        title: r.message || "签到成功",
        status: r.ok ? "success" : "warning",
        duration: 3000,
        isClosable: true,
      });
    } catch (e) {
      toast({
        title: "签到失败",
        description: String(e),
        status: "warning",
        duration: 3000,
        isClosable: true,
      });
    }
  };

  const handleConceptClaimVip = async () => {
    try {
      const r = await useMusicStore.getState().kugouConceptClaimVip();
      const parts: string[] = [];
      if (r.day?.message) parts.push(`畅听VIP：${r.day.message}`);
      if (r.upgrade?.message) parts.push(`概念版VIP：${r.upgrade.message}`);
      const anyOk = r.day?.ok || r.upgrade?.ok;
      toast({
        title: anyOk ? "VIP 领取完成" : "领取未成功",
        description: parts.join("；") || "请稍后重试",
        status: anyOk ? "success" : "warning",
        duration: 3500,
        isClosable: true,
      });
    } catch (e) {
      toast({
        title: "领取失败",
        description: String(e),
        status: "warning",
        duration: 3000,
        isClosable: true,
      });
    }
  };

  const conceptLoginModal = (
    <KugouConceptLoginModal isOpen={conceptModalOpen} onClose={() => setConceptModalOpen(false)} />
  );

  // 平台选择 Modal (已登录/未登录共用)
  const platformModal = (
    <Modal isOpen={isSelecting} onClose={() => setIsSelecting(false)} isCentered>
      <BlurredModalOverlay />
      <ModalContent bg={modalBg} border="1px solid" borderColor={modalBorder} maxW="400px" mx={4}>
        <ModalHeader fontSize="md" pb={2}>
          选择登录平台
        </ModalHeader>
        <ModalCloseButton />
        <ModalBody pb={5}>
          <VStack spacing={3} align="stretch">
            {PROVIDERS.map((p) => {
              const loggedIn = !p.disabled && loginInfos[p.id]?.logged_in;
              return (
                <Button
                  key={p.id}
                  variant="outline"
                  h="auto"
                  justifyContent="flex-start"
                  px={4}
                  py={3}
                  borderColor={modalBorder}
                  opacity={p.disabled ? 0.65 : 1}
                  cursor={p.disabled ? "not-allowed" : "pointer"}
                  _hover={
                    p.disabled
                      ? { borderColor: modalBorder }
                      : { bg: `${p.color}12`, borderColor: p.color }
                  }
                  _disabled={{ opacity: 0.65, cursor: "not-allowed" }}
                  isDisabled={p.disabled}
                  onClick={() => handleProviderClick(p)}
                >
                  <HStack spacing={3} w="100%">
                    <ProviderLogo src={p.logo} size={40} />
                    <VStack spacing={0} align="start" flex={1}>
                      <HStack spacing={1.5}>
                        <Text fontSize="sm" fontWeight="semibold" color={textColor}>
                          {p.name}
                        </Text>
                        {p.disabled && (
                          <Badge
                            variant="subtle"
                            colorScheme="orange"
                            fontSize="9px"
                            display="inline-flex"
                            alignItems="center"
                            gap={0.5}
                            px={1.5}
                          >
                            <Construction size={9} />
                            开发中
                          </Badge>
                        )}
                      </HStack>
                      <Text fontSize="xs" color={subTextColor}>
                        {p.desc}
                      </Text>
                    </VStack>
                    {!p.disabled && (
                      <Badge variant="subtle" colorScheme={loggedIn ? "green" : "gray"} fontSize="10px">
                        {loggedIn ? "已登录" : "未登录"}
                      </Badge>
                    )}
                  </HStack>
                </Button>
              );
            })}
          </VStack>
        </ModalBody>
      </ModalContent>
    </Modal>
  );

  // 汽水音乐扫码弹窗（官方 Passport Web 扫码，需汽水音乐 / 抖音 App 扫码确认）
  const qishuiQrModal = (
    <Modal isOpen={qishuiQrOpen} onClose={() => closeQishuiQr()} isCentered>
      <BlurredModalOverlay />
      <ModalContent bg={modalBg} border="1px solid" borderColor={modalBorder} maxW="360px" mx={4}>
        <ModalHeader fontSize="md" pb={2}>
          汽水音乐扫码登录
        </ModalHeader>
        <ModalCloseButton />
        <ModalBody pb={5}>
          <VStack spacing={3}>
            <Text fontSize="xs" color={subTextColor}>
              请用 <b>汽水音乐 App</b> 扫码并确认登录
            </Text>
            <Box
              p={3}
              borderRadius="lg"
              bg="white"
              border="1px solid"
              borderColor={modalBorder}
              w="100%"
              display="flex"
              alignItems="center"
              justifyContent="center"
            >
              {qishuiQrLoading ? (
                <Spinner color={activeColor} />
              ) : qishuiQrUrl ? (
                <QRCodeSVG value={qishuiQrUrl} size={220} />
              ) : (
                <Text color={subTextColor} fontSize="sm">二维码加载中...</Text>
              )}
            </Box>
            <Text fontSize="sm" color={qishuiQrStatus.includes("成功") ? "green.400" : subTextColor}>
              {qishuiQrStatus || "正在获取二维码..."}
            </Text>
            {qishuiQrOpen && !qishuiQrLoading && (
              <Button size="sm" variant="ghost" color={activeColor} onClick={() => openQishuiQr()}>
                重新获取二维码
              </Button>
            )}
          </VStack>
        </ModalBody>
      </ModalContent>
    </Modal>
  );

  // 未登录状态：点击登录后弹出平台选择
  if (!loginInfo?.logged_in) {
    return (
      <>
        <Button
          size="sm"
          leftIcon={<ExternalLink size={14} />}
          onClick={() => setIsSelecting(true)}
          sx={{
            bg: activeColor,
            color: contrastText,
            _hover: { bg: activeColor, filter: "brightness(0.9)" },
            _active: { bg: activeColor, filter: "brightness(0.8)" },
          }}
        >
          登录
        </Button>
        {platformModal}
        {qishuiQrModal}
        {conceptLoginModal}
      </>
    );
  }

  // 已登录状态
  return (
    <>
      <HStack spacing={2} justify="space-between">
        <HStack spacing={2}>
          {/* 酷狗概念版：头像左侧福利入口 */}
          {isConceptCurrent && (
            <HStack spacing={1}>
              <Tooltip label="每日签到领 VIP 时长">
                <Button
                  size="xs"
                  variant="ghost"
                  leftIcon={<CalendarCheck size={13} />}
                  onClick={handleConceptSign}
                  sx={{ color: activeColor, _hover: { bg: cm("gray.100", "#252525") } }}
                >
                  签到
                </Button>
              </Tooltip>
              <Tooltip label="领取每日畅听 VIP / 升级概念版 VIP">
                <Button
                  size="xs"
                  variant="ghost"
                  leftIcon={<Gift size={13} />}
                  onClick={handleConceptClaimVip}
                  sx={{ color: activeColor, _hover: { bg: cm("gray.100", "#252525") } }}
                >
                  领VIP
                </Button>
              </Tooltip>
            </HStack>
          )}
          {/* 平台切换 Menu */}
          {hasMultipleLoggedIn ? (
            <Menu placement="bottom-start">
              <MenuButton
                as={Box}
                cursor="pointer"
                borderRadius="md"
                _hover={{ bg: cm("gray.100", "#252525") }}
                p={1}
              >
                <HStack spacing={2}>
                  <Avatar size="sm" src={coverProxyUrl(loginInfo.avatar, proxyPort)} />
                  <VStack spacing={0} align="start" maxW="120px">
                    <Text color={textColor} fontSize="sm" fontWeight="medium" noOfLines={1}>
                      {loginInfo.nickname}
                    </Text>
                    <HStack spacing={1}>
                      <VipBadge
                        isVip={loginInfo.is_vip}
                        isSvip={loginInfo.is_svip}
                        fallbackColor={subTextColor}
                      />
                    </HStack>
                  </VStack>
                  <ChevronDown size={14} color={subTextColor} />
                </HStack>
              </MenuButton>
              <MenuList
                data-backdrop-filter
                minW="220px"
                p={2}
                bg="var(--nexbox-dropdown-bg, rgba(255,255,255,0.72))"
                border="1px solid"
                borderColor="var(--nexbox-dropdown-border, rgba(255,255,255,0.72))"
                borderRadius="2xl"
                boxShadow="var(--nexbox-dropdown-shadow, 0 18px 48px rgba(15,23,42,0.16))"
                backdropFilter="var(--nexbox-dropdown-blur, blur(14px) saturate(1.25))"
                sx={{
                  WebkitBackdropFilter: "var(--nexbox-dropdown-blur, blur(14px) saturate(1.25))",
                  "&::-webkit-scrollbar": { width: "4px" },
                  "&::-webkit-scrollbar-track": { background: "transparent" },
                  "&::-webkit-scrollbar-thumb": { background: `${activeColor}66`, borderRadius: "2px" },
                }}
              >
                {loggedInProviders.map((p) => {
                  const info = loginInfos[p.id]!;
                  const active = playbackSource === p.id;
                  return (
                    <MenuItem
                      key={p.id}
                      bg={active ? cm("rgba(0,0,0,0.06)", "rgba(255,255,255,0.10)") : "transparent"}
                      color={textColor}
                      borderRadius="lg"
                      transition="background-color 0.15s"
                      _hover={{ bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))" }}
                      _focus={{ bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))" }}
                      onClick={() => switchPlaybackSource(p.id)}
                    >
                      <HStack spacing={3} w="100%">
                        <Avatar size="xs" src={coverProxyUrl(info.avatar, proxyPort)} />
                        <VStack spacing={0} align="start" flex={1}>
                          <Text fontSize="sm" color={textColor} noOfLines={1}>
                            {info.nickname}
                          </Text>
                          <Text fontSize="xs" color={p.color}>
                            {p.name}
                          </Text>
                        </VStack>
                        {active && (
                          <Check size={16} color={p.color} />
                        )}
                      </HStack>
                    </MenuItem>
                  );
                })}
                {/* 分隔线 + 添加平台 / 开发中平台 */}
                {PROVIDERS.filter((p) => p.disabled || !loginInfos[p.id]?.logged_in).length > 0 && (
                  <Box my={1} borderTop="1px solid" borderColor={cm("rgba(0,0,0,0.08)", "rgba(255,255,255,0.14)")} />
                )}
                {PROVIDERS.filter((p) => p.disabled || !loginInfos[p.id]?.logged_in).map((p) => (
                  <MenuItem
                    key={p.id}
                    bg="transparent"
                    color={textColor}
                    borderRadius="lg"
                    transition="background-color 0.15s"
                    opacity={p.disabled ? 0.6 : 1}
                    cursor={p.disabled ? "not-allowed" : "pointer"}
                    _hover={p.disabled ? { bg: "transparent" } : { bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))" }}
                    _focus={p.disabled ? { bg: "transparent" } : { bg: "var(--nexbox-dropdown-item-hover, rgba(15,23,42,0.06))" }}
                    onClick={() => handleProviderClick(p)}
                  >
                    <HStack spacing={3} w="100%">
                      <ProviderLogo src={p.logo} size={28} rounded="full" />
                      <Text fontSize="sm" color={textColor} flex={1}>
                        {p.disabled ? p.name : `添加${p.name}`}
                      </Text>
                      {p.disabled ? (
                        <Badge
                          variant="subtle"
                          colorScheme="orange"
                          fontSize="9px"
                          display="inline-flex"
                          alignItems="center"
                          gap={0.5}
                        >
                          <Construction size={9} />
                          开发中
                        </Badge>
                      ) : (
                        <Plus size={14} color={subTextColor} />
                      )}
                    </HStack>
                  </MenuItem>
                ))}
              </MenuList>
            </Menu>
          ) : (
            <HStack spacing={2}>
              <Avatar size="sm" src={coverProxyUrl(loginInfo.avatar, proxyPort)} />
              <VStack spacing={0} align="start" maxW="120px">
                <Text color={textColor} fontSize="sm" fontWeight="medium" noOfLines={1}>
                  {loginInfo.nickname}
                </Text>
                <VipBadge
                  isVip={loginInfo.is_vip}
                  isSvip={loginInfo.is_svip}
                  fallbackColor={subTextColor}
                />
              </VStack>
            </HStack>
          )}

          {/* 添加平台按钮（只在存在非开发中且未登录平台时显示） */}
          {!hasMultipleLoggedIn &&
            PROVIDERS.some((p) => !p.disabled && !loginInfos[p.id]?.logged_in) && (
              <Tooltip label="添加其他平台账号">
                <IconButton
                  aria-label="Add platform"
                  icon={<Plus size={16} />}
                  size="sm"
                  variant="ghost"
                  onClick={() => setIsSelecting(true)}
                />
              </Tooltip>
            )}
        </HStack>

        <Tooltip label="退出登录">
          <IconButton
            aria-label="Logout"
            icon={<LogOut size={16} />}
            size="sm"
            variant="ghost"
            onClick={() => logout()}
          />
        </Tooltip>
      </HStack>
      {platformModal}
      {qishuiQrModal}
      {conceptLoginModal}
    </>
  );
}

/** 酷狗概念版登录弹窗：手机号验证码 / 账号密码 / 扫码 */
function KugouConceptLoginModal({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const cm = useColorValue();
  const toast = useDynamicIsland("music");
  const { getActiveColor, getContrastTextColor } = useThemeColor();
  const activeColor = getActiveColor();
  const contrastText = getContrastTextColor();
  const textColor = cm("gray.800", "#ffffff");
  const subTextColor = cm("gray.500", "#ffffff");
  const modalBg = cm("white", "#1a1a1a");
  const modalBorder = cm("gray.200", "#333333");

  const [tab, setTab] = useState<"phone" | "password" | "qr">("phone");
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);

  const [mobile, setMobile] = useState("");
  const [code, setCode] = useState("");
  const [sending, setSending] = useState(false);
  const [countdown, setCountdown] = useState(0);
  const [accounts, setAccounts] = useState<{ userid: string; nickname: string; pic: string; p_grade: string }[]>([]);

  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");

  const [qrLoading, setQrLoading] = useState(false);
  const [qrUrl, setQrUrl] = useState("");
  const [qrStatus, setQrStatus] = useState("");
  const [qrNonce, setQrNonce] = useState(0);
  const [riskInfo, setRiskInfo] = useState<{
    eventid: string;
    v_type: number;
    txappid: string;
    sms: string;
    loading: boolean;
    message: string;
  } | null>(null);
  const retryRef = useRef<() => void>(() => {});

  useEffect(() => {
    if (countdown <= 0) return;
    const timer = setTimeout(() => setCountdown((c) => Math.max(0, c - 1)), 1000);
    return () => clearTimeout(timer);
  }, [countdown]);

  const finishLogin = (info?: LoginInfo | null) => {
    if (!info?.logged_in) return;
    setRiskInfo(null);
    const store = useMusicStore.getState();
    const existing = store.loginInfos.kugou_concept;
    if (!existing?.logged_in || existing.user_id !== info.user_id) {
      store.applyKugouConceptLogin(info);
    }
    toast({ title: "登录成功", description: info.nickname || "", status: "success", duration: 2000, isClosable: true });
    setError("");
    onClose();
  };

  useEffect(() => {
    if (!isOpen || tab !== "qr") return;
    let cancelled = false;
    let timer: ReturnType<typeof setInterval> | null = null;
    setQrLoading(true);
    setQrUrl("");
    setQrStatus("正在获取二维码...");
    setError("");
    void (async () => {
      try {
        const r = await invoke<{ key: string; url: string }>("kugou_concept_qr_get");
        if (cancelled) return;
        setQrUrl(r.url);
        setQrLoading(false);
        setQrStatus("请用酷狗概念版 / 酷狗 App 扫码");
        timer = setInterval(async () => {
          try {
            const c = await invoke<{ status: string; nickname?: string; login?: LoginInfo }>("kugou_concept_qr_check", { key: r.key });
            if (cancelled) return;
            if (c.status === "success" && c.login) {
              if (timer) clearInterval(timer);
              timer = null;
              finishLogin(c.login);
            } else if (c.status === "scanned") {
              setQrStatus(`已扫码${c.nickname ? `（${c.nickname}）` : ""}，请在手机上确认`);
            } else if (c.status === "expired") {
              setQrStatus("二维码已过期，请点击重新获取");
              if (timer) clearInterval(timer);
              timer = null;
            } else {
              setQrStatus("请用酷狗概念版 / 酷狗 App 扫码");
            }
          } catch {
            // 单次轮询失败忽略
          }
        }, 1000);
      } catch (e) {
        if (cancelled) return;
        setQrLoading(false);
        setQrStatus(`二维码获取失败：${String(e)}`);
      }
    })();
    return () => {
      cancelled = true;
      if (timer) clearInterval(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isOpen, tab, qrNonce]);

  const submitVerifyCode = async (eventid: string, vType: number, verifycode: string) => {
    await useMusicStore.getState().kugouConceptSubmitVerify(eventid, vType, verifycode);
    setRiskInfo(null);
    toast({ title: "安全验证通过", status: "success", duration: 1500, isClosable: true });
    retryRef.current();
  };

  const runTencentVerify = async (eventid: string, txappid: string) => {
    try {
      await new Promise<void>((resolve, reject) => {
        const w = window as unknown as { TencentCaptcha?: unknown };
        if (w.TencentCaptcha) {
          resolve();
          return;
        }
        const existing = document.querySelector<HTMLScriptElement>("script[data-kugou-tcaptcha]");
        if (existing) {
          existing.addEventListener("load", () => resolve(), { once: true });
          existing.addEventListener("error", () => reject(new Error("加载腾讯验证码失败")), { once: true });
          return;
        }
        const s = document.createElement("script");
        s.src = "https://turing.captcha.qcloud.com/TCaptcha.js";
        s.async = true;
        s.dataset.kugouTcaptcha = "1";
        s.onload = () => resolve();
        s.onerror = () => reject(new Error("加载腾讯验证码失败"));
        document.head.appendChild(s);
      });
      const TC = (window as unknown as {
        TencentCaptcha?: new (
          appId: string,
          cb: (res: { ret?: number; ticket?: string; randstr?: string }) => void,
          opts?: { type?: string; showHeader?: boolean }
        ) => { show: () => void }
      }).TencentCaptcha;
      if (!TC) throw new Error("腾讯验证码组件不可用");
      const captcha = new TC(
        txappid,
        (res) => {
          if (res && res.ret === 0) {
            const verifycode = `KGCodeTX|${JSON.stringify({
              ticket: res.ticket || "",
              randstr: res.randstr || "",
              txappid,
            })}`;
            void submitVerifyCode(eventid, 23, verifycode).catch((e) => {
              setRiskInfo(null);
              setError(String(e));
            });
          } else {
            setRiskInfo(null);
            setError("安全验证已取消");
          }
        },
        { type: "", showHeader: false }
      );
      captcha.show();
    } catch (e) {
      setRiskInfo(null);
      setError(String(e));
    }
  };

  const beginRiskVerify = async (eventid: string, retry: () => void) => {
    retryRef.current = retry;
    setError("");
    setRiskInfo({ eventid, v_type: 0, txappid: "", sms: "", loading: true, message: "正在获取安全验证..." });
    try {
      const info = await useMusicStore.getState().kugouConceptVerifyInfo(eventid);
      const vType = info.v_type || 32;
      setRiskInfo({
        eventid,
        v_type: vType,
        txappid: info.txappid || "",
        sms: "",
        loading: false,
        message: vType === 23 ? "正在打开腾讯安全验证..." : "请输入短信验证码",
      });
      if (vType === 23) void runTencentVerify(eventid, info.txappid || "");
    } catch (e) {
      setRiskInfo(null);
      setError(String(e));
    }
  };

  const handleSendCaptcha = async () => {
    const m = mobile.trim();
    if (!/^1\d{10}$/.test(m)) {
      setError("请输入正确的 11 位手机号");
      return;
    }
    if (countdown > 0 || sending) return;
    setSending(true);
    setError("");
    try {
      await useMusicStore.getState().kugouConceptSendCaptcha(m);
      setCountdown(60);
      toast({ title: "验证码已发送", status: "success", duration: 2000, isClosable: true });
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  };

  const handlePhoneLogin = async (userid?: string) => {
    if (!mobile.trim() || !code.trim()) {
      setError("请输入手机号和验证码");
      return;
    }
    setLoading(true);
    setError("");
    try {
      const r = await useMusicStore.getState().kugouConceptPhoneLogin(mobile.trim(), code.trim(), userid);
      if (r.needAccount && r.accounts?.length) {
        setAccounts(r.accounts);
        return;
      }
      if (r.risk && r.eventid) {
        void beginRiskVerify(r.eventid, () => void handlePhoneLogin(userid));
        return;
      }
      if (r.ok && r.login) {
        finishLogin(r.login);
      } else {
        setError("登录失败，请检查验证码");
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handlePasswordLogin = async () => {
    if (!username.trim() || !password) {
      setError("请输入账号和密码");
      return;
    }
    setLoading(true);
    setError("");
    try {
      const r = await useMusicStore.getState().kugouConceptPasswordLogin(username.trim(), password);
      if (r.risk && r.eventid) {
        void beginRiskVerify(r.eventid, () => void handlePasswordLogin());
        return;
      }
      if (r.ok && r.login) {
        finishLogin(r.login);
      } else if (r.needAccount) {
        setError("该账号关联多个账号，请改用手机号验证码登录并选择账号");
      } else {
        setError("登录失败，请检查账号或密码");
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const inputSx = {
    bg: "transparent",
    borderColor: modalBorder,
    color: textColor,
    _placeholder: { color: subTextColor },
    _focus: { borderColor: activeColor, boxShadow: `0 0 0 1px ${activeColor}` },
  } as const;

  const tabBtn = (key: "phone" | "password" | "qr", label: string) => (
    <Button
      key={key}
      size="sm"
      flex={1}
      data-corner="round"
      variant="ghost"
      onClick={() => {
        setTab(key);
        setError("");
        setAccounts([]);
      }}
      sx={
        tab === key
          ? { bg: activeColor, color: contrastText, _hover: { bg: activeColor, filter: "brightness(0.95)" } }
          : { color: subTextColor, _hover: { bg: cm("gray.100", "#252525") } }
      }
    >
      {label}
    </Button>
  );

  return (
    <Modal isOpen={isOpen} onClose={onClose} isCentered>
      <BlurredModalOverlay />
      <ModalContent bg={modalBg} border="1px solid" borderColor={modalBorder} maxW="380px" mx={4}>
        <ModalHeader fontSize="md" pb={2}>
          酷狗概念版登录
        </ModalHeader>
        <ModalCloseButton />
        <ModalBody pb={5}>
          <VStack spacing={3} align="stretch">
            <HStack spacing={1}>
              {tabBtn("phone", "手机号登录")}
              {tabBtn("password", "账号密码")}
              {tabBtn("qr", "扫码登录")}
            </HStack>

            {tab === "phone" && (
              <>
                <Input
                  size="sm"
                  type="tel"
                  maxLength={11}
                  placeholder="手机号"
                  value={mobile}
                  onChange={(e) => setMobile(e.target.value.replace(/\D/g, ""))}
                  sx={inputSx}
                />
                <HStack spacing={2}>
                  <Input
                    size="sm"
                    placeholder="验证码"
                    value={code}
                    onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))}
                    sx={inputSx}
                  />
                  <Button
                    size="sm"
                    variant="outline"
                    minW="108px"
                    borderColor={modalBorder}
                    color={countdown > 0 ? subTextColor : activeColor}
                    isDisabled={countdown > 0 || sending}
                    onClick={handleSendCaptcha}
                  >
                    {sending ? "发送中..." : countdown > 0 ? `${countdown}s` : "发送验证码"}
                  </Button>
                </HStack>
                {accounts.length > 0 ? (
                  <VStack spacing={2} align="stretch">
                    <Text fontSize="xs" color={subTextColor}>
                      该手机号绑定了多个账号，请选择要登录的账号：
                    </Text>
                    {accounts.map((a) => (
                      <Button
                        key={a.userid}
                        variant="outline"
                        h="auto"
                        py={2}
                        borderColor={modalBorder}
                        justifyContent="flex-start"
                        onClick={() => handlePhoneLogin(a.userid)}
                      >
                        <HStack spacing={2}>
                          <Avatar size="xs" src={a.pic} />
                          <VStack spacing={0} align="start">
                            <Text fontSize="sm" color={textColor}>{a.nickname || a.userid}</Text>
                            {a.p_grade && (
                              <Text fontSize="10px" color={subTextColor}>ID: {a.userid} · {a.p_grade}</Text>
                            )}
                          </VStack>
                        </HStack>
                      </Button>
                    ))}
                  </VStack>
                ) : (
                  <Button
                    size="sm"
                    data-corner="round"
                    isLoading={loading}
                    onClick={() => handlePhoneLogin()}
                    sx={{ bg: activeColor, color: contrastText, _hover: { bg: activeColor, filter: "brightness(0.9)" } }}
                  >
                    登录
                  </Button>
                )}
              </>
            )}

            {tab === "password" && (
              <>
                <Input
                  size="sm"
                  placeholder="手机号 / 邮箱 / 酷狗账号"
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  sx={inputSx}
                />
                <Input
                  size="sm"
                  type="password"
                  placeholder="密码"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void handlePasswordLogin();
                  }}
                  sx={inputSx}
                />
                <Button
                  size="sm"
                  data-corner="round"
                  isLoading={loading}
                  onClick={handlePasswordLogin}
                  sx={{ bg: activeColor, color: contrastText, _hover: { bg: activeColor, filter: "brightness(0.9)" } }}
                >
                  登录
                </Button>
              </>
            )}

            {tab === "qr" && (
              <VStack spacing={3}>
                <Box
                  p={3}
                  borderRadius="lg"
                  bg="white"
                  border="1px solid"
                  borderColor={modalBorder}
                  display="flex"
                  alignItems="center"
                  justifyContent="center"
                  minW="220px"
                  minH="220px"
                >
                  {qrLoading ? (
                    <Spinner color={activeColor} />
                  ) : qrUrl ? (
                    <QRCodeSVG value={qrUrl} size={200} />
                  ) : (
                    <Text color={subTextColor} fontSize="sm">二维码加载中...</Text>
                  )}
                </Box>
                <Text fontSize="sm" color={subTextColor} textAlign="center">
                  {qrStatus || "正在获取二维码..."}
                </Text>
                {!qrLoading && (
                  <Button size="sm" variant="ghost" color={activeColor} onClick={() => setQrNonce((n) => n + 1)}>
                    重新获取二维码
                  </Button>
                )}
              </VStack>
            )}

            {riskInfo && (
              <Box
                p={3}
                borderRadius="md"
                border="1px dashed"
                borderColor={modalBorder}
                bg={cm("gray.50", "rgba(255,255,255,0.04)")}
              >
                {riskInfo.v_type === 32 ? (
                  <VStack spacing={2} align="stretch">
                    <Text fontSize="xs" color={subTextColor}>
                      触发安全风控，请输入发送到手机的短信验证码：
                    </Text>
                    <HStack spacing={2}>
                      <Input
                        size="sm"
                        placeholder="短信验证码"
                        value={riskInfo.sms}
                        onChange={(e) =>
                          setRiskInfo({ ...riskInfo, sms: e.target.value.replace(/\D/g, "") })
                        }
                        sx={inputSx}
                      />
                      <Button
                        size="sm"
                        isLoading={riskInfo.loading}
                        onClick={async () => {
                          if (!riskInfo.sms.trim()) {
                            setError("请输入短信验证码");
                            return;
                          }
                          setRiskInfo({ ...riskInfo, loading: true });
                          try {
                            await submitVerifyCode(riskInfo.eventid, 32, riskInfo.sms.trim());
                          } catch (e) {
                            setRiskInfo({ ...riskInfo, loading: false });
                            setError(String(e));
                          }
                        }}
                        sx={{ bg: activeColor, color: contrastText, _hover: { bg: activeColor, filter: "brightness(0.9)" } }}
                      >
                        验证
                      </Button>
                    </HStack>
                  </VStack>
                ) : (
                  <Text fontSize="xs" color={subTextColor}>
                    {riskInfo.message || "正在安全验证..."}
                  </Text>
                )}
              </Box>
            )}

            {error && (
              <Text fontSize="xs" color="red.400" wordBreak="break-word">
                {error}
              </Text>
            )}
          </VStack>
        </ModalBody>
      </ModalContent>
    </Modal>
  );
}
