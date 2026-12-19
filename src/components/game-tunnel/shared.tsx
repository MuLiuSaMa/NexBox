import type { ReactNode } from "react";
import { useState } from "react";
import {
  Box,
  Button,
  HStack,
  Modal,
  ModalBody,
  ModalCloseButton,
  ModalContent,
  ModalFooter,
  ModalHeader,
  Spinner,
  Text,
  VStack,
  useColorModeValue,
} from "@chakra-ui/react";
import type { TFunction } from "i18next";
import { Check, Circle, Copy } from "lucide-react";
import { useTranslation } from "react-i18next";
import { GlassModalOverlay } from "@/components/special/glass-modal";
import { useBackground } from "@/contexts/background-context";
import { LiquidGlassCard } from "@/components/special/liquid-glass-card";
import { useThemeColor } from "@/contexts/theme-color-context";
import type { GameTunnelState, NatKind, TunnelPeer, TunnelProtocol, TunnelStep } from "@/config/game-tunnel";

/** 统一区块卡片容器（与其他工具页一致：全宽大卡 p={6}，玻璃开关双形态） */
export function BlockCard({ children }: { children: ReactNode }) {
  const { liquidGlassEnabled } = useBackground();
  const cardBg = useColorModeValue("white", "#111111");
  const borderColor = useColorModeValue("gray.200", "#333333");
  const inner = (
    <VStack align="stretch" spacing={4}>
      {children}
    </VStack>
  );
  if (liquidGlassEnabled) {
    return (
      <LiquidGlassCard w="full" p={6}>
        {inner}
      </LiquidGlassCard>
    );
  }
  return (
    <Box bg={cardBg} borderRadius="3xl" border="1px solid" borderColor={borderColor} w="full" p={6}>
      {inner}
    </Box>
  );
}

export function SectionTitle({ title, desc }: { title: string; desc?: string }) {
  const titleColor = useColorModeValue("gray.800", "#ffffff");
  const subColor = useColorModeValue("gray.500", "gray.400");
  return (
    <Box>
      <Text fontWeight="semibold" fontSize="sm" color={titleColor}>
        {title}
      </Text>
      {desc ? (
        <Text fontSize="xs" color={subColor} mt={0.5}>
          {desc}
        </Text>
      ) : null}
    </Box>
  );
}

export function CopyButton({
  text,
  label,
  size = "xs",
  variant = "outline",
}: {
  text: string;
  label?: string;
  size?: "xs" | "sm" | "md";
  variant?: "outline" | "ghost" | "solid";
}) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  const handleCopy = () => {
    navigator.clipboard
      ?.writeText(text)
      .then(() => {
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1500);
      })
      .catch(() => {});
  };
  return (
    <Button
      size={size}
      variant={variant}
      leftIcon={copied ? <Check size={12} /> : <Copy size={12} />}
      onClick={handleCopy}
      flexShrink={0}
    >
      {copied ? t("gameTunnel.copied") : label ?? t("gameTunnel.copy")}
    </Button>
  );
}

export function protocolLabel(t: TFunction, protocol: TunnelProtocol): string {
  return t(`gameTunnel.protocol.${protocol}`);
}

export function natLabel(t: TFunction, nat: NatKind): string {
  return t(`gameTunnel.nat.${nat}`);
}

export function StepList({ steps }: { steps: TunnelStep[] }) {
  const { t } = useTranslation();
  const activeColor = useThemeColor().getActiveColor();
  const pendingColor = useColorModeValue("gray.400", "gray.500");
  const textColor = useColorModeValue("gray.700", "gray.200");
  return (
    <VStack align="stretch" spacing={2}>
      {steps.map((step) => (
        <HStack key={step.key} spacing={2.5}>
          {step.state === "done" ? (
            <Check size={14} color="#22C55E" />
          ) : step.state === "active" ? (
            <Spinner size="xs" color={activeColor} thickness="2px" speed="0.8s" />
          ) : (
            <Circle size={14} color={pendingColor} />
          )}
          <Text
            fontSize="sm"
            color={step.state === "pending" ? pendingColor : textColor}
            fontWeight={step.state === "active" ? "semibold" : "normal"}
          >
            {t(`gameTunnel.steps.${step.key}`)}
          </Text>
        </HStack>
      ))}
    </VStack>
  );
}

/** 输入框聚焦时的主题色描边（覆盖 Chakra 默认蓝色） */
export function themeFocusStyle(color: string) {
  return { borderColor: color, boxShadow: `0 0 0 1px ${color}` };
}

/** 弹窗外壳：统一玻璃遮罩、圆角、配色与页脚按钮对齐 */
export function DialogShell({
  isOpen,
  onClose,
  title,
  size = "lg",
  children,
  footer,
}: {
  isOpen: boolean;
  onClose: () => void;
  title: ReactNode;
  size?: "sm" | "md" | "lg" | "xl";
  children: ReactNode;
  footer?: ReactNode;
}) {
  const contentColor = useColorModeValue("gray.900", "#ffffff");
  const modalBg = useColorModeValue("white", "#111111");
  const modalBorderColor = useColorModeValue("gray.200", "#333333");
  return (
    <Modal isOpen={isOpen} onClose={onClose} isCentered size={size} scrollBehavior="inside">
      <GlassModalOverlay />
      <ModalContent
        bg={modalBg}
        color={contentColor}
        border="1px solid"
        borderColor={modalBorderColor}
        borderRadius="3xl"
      >
        <ModalHeader fontSize="lg">{title}</ModalHeader>
        <ModalCloseButton />
        <ModalBody>{children}</ModalBody>
        {footer ? (
          <ModalFooter gap={2}>
            {footer}
          </ModalFooter>
        ) : null}
      </ModalContent>
    </Modal>
  );
}

/** 虚拟网络成员列表（含本机、房主、访客、发现节点） */
export function PeerRows({ peers }: { peers: TunnelPeer[] }) {
  const { t } = useTranslation();
  const subColor = useColorModeValue("gray.500", "gray.400");
  const rowBg = useColorModeValue("gray.50", "rgba(255,255,255,0.04)");
  if (peers.length === 0) {
    return (
      <Text fontSize="xs" color={subColor}>
        {t("gameTunnel.peer.empty")}
      </Text>
    );
  }
  return (
    <VStack align="stretch" spacing={1.5}>
      {peers.map((peer, idx) => {
        const kind = peer.isLocal
          ? t("gameTunnel.peer.local")
          : !peer.ipv4
            ? t("gameTunnel.peer.node")
            : peer.isDirect
              ? t("gameTunnel.peer.direct")
              : t("gameTunnel.peer.relay");
        const latency = peer.latencyMs != null ? ` · ${Math.max(0, peer.latencyMs).toFixed(0)} ms` : "";
        return (
          <HStack
            key={`${peer.hostname}-${idx}`}
            justify="space-between"
            px={3}
            py={1.5}
            borderRadius="lg"
            bg={rowBg}
            spacing={3}
          >
            <Text fontSize="xs" noOfLines={1} title={peer.hostname}>
              {peer.hostname}
              {peer.ipv4 ? (
                <Text as="span" color={subColor}>
                  {" "}
                  · {peer.ipv4}
                </Text>
              ) : null}
            </Text>
            <Text fontSize="xs" color={subColor} flexShrink={0}>
              {kind}
              {latency}
            </Text>
          </HStack>
        );
      })}
    </VStack>
  );
}

/** 组装可直接粘贴到聊天软件的整段邀请文案 */
export function buildInviteText(t: TFunction, state: GameTunnelState): string {
  const address = `${state.hostAddress || "10.144.144.1"}:${state.port}`;
  const lines: string[] = [
    t("gameTunnel.invite.header"),
    ...(state.game ? [t("gameTunnel.invite.game", { game: state.game })] : []),
    t("gameTunnel.invite.room", { code: state.roomCode ?? "" }),
    t("gameTunnel.invite.address", { address }),
    "",
  ];
  if (state.inviteCode) {
    lines.push(t("gameTunnel.invite.joinStep"));
    lines.push(state.inviteCode);
    lines.push(t("gameTunnel.invite.joinNote"));
    lines.push("");
    lines.push(t("gameTunnel.invite.tubatoolStep"));
    lines.push("");
  }
  if (state.usesLanDiscovery) {
    lines.push(t("gameTunnel.invite.enterLan", { address }));
  } else {
    lines.push(t("gameTunnel.invite.enterDirect", { address }));
    lines.push(t("gameTunnel.invite.enterDelay"));
  }
  lines.push(t("gameTunnel.invite.stopNote"));
  return lines.join("\n");
}
