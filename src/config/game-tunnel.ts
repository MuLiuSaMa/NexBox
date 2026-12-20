import minecraftLogo from "@/assets/game-tunnel/minecraft.svg";
import terrariaLogo from "@/assets/game-tunnel/terraria.png";
import tmodloaderLogo from "@/assets/game-tunnel/tmodloader.png";
import stardewLogo from "@/assets/game-tunnel/stardew.png";
import dstLogo from "@/assets/game-tunnel/dst.png";
import valheimLogo from "@/assets/game-tunnel/valheim.png";
import palworldLogo from "@/assets/game-tunnel/palworld.png";
import starboundLogo from "@/assets/game-tunnel/starbound.png";
import factorioLogo from "@/assets/game-tunnel/factorio.png";
import arkSeLogo from "@/assets/game-tunnel/ark-se.png";
import arkAsaLogo from "@/assets/game-tunnel/ark-asa.png";
import l4d2Logo from "@/assets/game-tunnel/l4d2.png";
import sevenDaysLogo from "@/assets/game-tunnel/7dtd.png";
import unturnedLogo from "@/assets/game-tunnel/unturned.png";
import gmodLogo from "@/assets/game-tunnel/gmod.png";
import pzLogo from "@/assets/game-tunnel/pz.png";
import satisfactoryLogo from "@/assets/game-tunnel/satisfactory.png";
import enshroudedLogo from "@/assets/game-tunnel/enshrouded.png";
import vrisingLogo from "@/assets/game-tunnel/vrising.png";
import sotfLogo from "@/assets/game-tunnel/sotf.png";
import corekeeperLogo from "@/assets/game-tunnel/corekeeper.png";

export type TunnelProtocol = "tcp" | "udp" | "both";

export type NatKind =
  | "unknown"
  | "open"
  | "fullcone"
  | "restricted"
  | "portrestricted"
  | "symmetric";

export type TunnelStepState = "pending" | "active" | "done";

export interface TunnelStep {
  key: string;
  state: TunnelStepState;
}

export interface TunnelPeer {
  hostname: string;
  ipv4: string;
  isLocal: boolean;
  isDirect: boolean;
  latencyMs: number | null;
  tunnel: string;
  nat: NatKind;
}

/** 与 Rust 侧 `GameTunnelState` 对应 */
export interface GameTunnelState {
  role: "none" | "host" | "guest";
  stage: "idle" | "working" | "ready" | "failed";
  steps: TunnelStep[];
  roomCode: string | null;
  inviteCode: string | null;
  game: string;
  port: number;
  protocol: TunnelProtocol;
  usesLanDiscovery: boolean;
  localPort: number;
  hostAddress: string;
  localNat: NatKind;
  peers: TunnelPeer[];
  directPeers: number;
  relayedPeers: number;
  connectedNodes: number | null;
  searchSeconds: number;
  componentReady: boolean;
  downloadPercent: number | null;
  downloadText: string | null;
  firewallMessage: string | null;
  warning: string | null;
  error: string | null;
}

export interface GameTunnelSettings {
  lastPresetId: string | null;
  lastPort: number;
  allowRelay: boolean;
  hideAddress: boolean;
  usePublicNodes: boolean;
  customNodes: string | null;
  shareWithLan: boolean;
  localPort: number;
  searchTimeoutSeconds: number;
  autoFirewall: boolean;
}

export interface CustomGame {
  id: string;
  name: string;
  port: number;
  protocol: TunnelProtocol;
  note: string;
}

export interface ConfigView {
  settings: GameTunnelSettings;
  customGames: CustomGame[];
}

export interface ComponentInfo {
  ready: boolean;
  version: string;
  arch: string;
  installDir: string;
}

export interface DiagnosticsView {
  component: ComponentInfo;
  firewallRulePresent: boolean;
  session: GameTunnelState;
  recentLog: string[];
}

export interface PortProbe {
  port: number;
  tcpListening: boolean;
  udpListening: boolean;
  tcpConnectable: boolean;
}

export type LogoInk = "dark" | "light" | "mixed";

export interface GamePreset {
  id: string;
  port: number;
  protocol: TunnelProtocol;
  usesLanDiscovery: boolean;
  color: string;
  /** 官方 Logo（与 tubatools 相同的素材来源，已内置到本地资源） */
  logo: string;
  /** Logo 主体墨色：在相反主题下垫一块对比底板，避免看不清 */
  logoInk: LogoInk;
}

/** 内置游戏预设：端口 / 协议 / Logo 与图吧工具箱 CE 保持一致，文案在 i18n `gameTunnel.presets.<id>` */
export const GAME_TUNNEL_PRESETS: GamePreset[] = [
  { id: "minecraft-java", port: 25565, protocol: "tcp", usesLanDiscovery: true, color: "#4CAF50", logo: minecraftLogo, logoInk: "mixed" },
  { id: "minecraft-bedrock", port: 19132, protocol: "udp", usesLanDiscovery: false, color: "#8BC34A", logo: minecraftLogo, logoInk: "mixed" },
  { id: "terraria", port: 7777, protocol: "tcp", usesLanDiscovery: false, color: "#7CB342", logo: terrariaLogo, logoInk: "mixed" },
  { id: "tmodloader", port: 7777, protocol: "tcp", usesLanDiscovery: false, color: "#9CCC65", logo: tmodloaderLogo, logoInk: "mixed" },
  { id: "stardew", port: 24642, protocol: "udp", usesLanDiscovery: false, color: "#FFB74D", logo: stardewLogo, logoInk: "mixed" },
  { id: "dst", port: 10999, protocol: "udp", usesLanDiscovery: false, color: "#E57373", logo: dstLogo, logoInk: "dark" },
  { id: "valheim", port: 2456, protocol: "udp", usesLanDiscovery: false, color: "#A1887F", logo: valheimLogo, logoInk: "dark" },
  { id: "palworld", port: 8211, protocol: "udp", usesLanDiscovery: false, color: "#64B5F6", logo: palworldLogo, logoInk: "light" },
  { id: "starbound", port: 21025, protocol: "tcp", usesLanDiscovery: false, color: "#9575CD", logo: starboundLogo, logoInk: "light" },
  { id: "factorio", port: 34197, protocol: "udp", usesLanDiscovery: false, color: "#FF8A65", logo: factorioLogo, logoInk: "mixed" },
  { id: "ark-se", port: 7777, protocol: "udp", usesLanDiscovery: false, color: "#3B82F6", logo: arkSeLogo, logoInk: "mixed" },
  { id: "ark-asa", port: 7777, protocol: "udp", usesLanDiscovery: false, color: "#06B6D4", logo: arkAsaLogo, logoInk: "mixed" },
  { id: "l4d2", port: 27015, protocol: "both", usesLanDiscovery: false, color: "#DC2626", logo: l4d2Logo, logoInk: "mixed" },
  { id: "7dtd", port: 26900, protocol: "both", usesLanDiscovery: false, color: "#E11D48", logo: sevenDaysLogo, logoInk: "mixed" },
  { id: "unturned", port: 27015, protocol: "udp", usesLanDiscovery: false, color: "#84CC16", logo: unturnedLogo, logoInk: "light" },
  { id: "gmod", port: 27015, protocol: "both", usesLanDiscovery: false, color: "#60A5FA", logo: gmodLogo, logoInk: "light" },
  { id: "pz", port: 16261, protocol: "udp", usesLanDiscovery: false, color: "#94A3B8", logo: pzLogo, logoInk: "light" },
  { id: "satisfactory", port: 7777, protocol: "both", usesLanDiscovery: false, color: "#F59E0B", logo: satisfactoryLogo, logoInk: "mixed" },
  { id: "enshrouded", port: 15636, protocol: "udp", usesLanDiscovery: false, color: "#38BDF8", logo: enshroudedLogo, logoInk: "light" },
  { id: "vrising", port: 9876, protocol: "udp", usesLanDiscovery: false, color: "#818CF8", logo: vrisingLogo, logoInk: "light" },
  { id: "sotf", port: 8766, protocol: "udp", usesLanDiscovery: false, color: "#F43F5E", logo: sotfLogo, logoInk: "mixed" },
  { id: "corekeeper", port: 27015, protocol: "udp", usesLanDiscovery: false, color: "#22D3EE", logo: corekeeperLogo, logoInk: "mixed" },
];

export function getPreset(id: string): GamePreset | undefined {
  return GAME_TUNNEL_PRESETS.find((p) => p.id === id);
}

/** 对话/卡片里描述一个可选游戏 */
export interface GameChoice {
  id: string;
  name: string;
  port: number;
  protocol: TunnelProtocol;
  usesLanDiscovery: boolean;
  presetId?: string;
  isCustom?: boolean;
}
