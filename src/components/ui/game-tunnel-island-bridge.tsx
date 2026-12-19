import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { useDynamicIsland, type IslandTunnelInfo } from "@/components/ui/dynamic-island";
import type { GameTunnelState } from "@/config/game-tunnel";

const ISLAND_ID = "game-tunnel";

/**
 * 游戏联机助手 → 灵动岛桥接。
 *
 * 联机进行中（working / ready）时挂一个**最低优先级**的持久岛基线：
 * 折叠态显示「联机中 … N 人」，悬停展开（与音乐岛同样的展开动画）显示房间 IP 与已连接玩家数；
 * 状态/地址/游戏变化走 replace 动画，玩家数变化静默刷新；联机结束或失败后关闭。
 * 任何普通提示、音乐岛、更新/加速下载岛出现时联机岛自动让位，它们全部消失后自动回到前台。
 */
export function GameTunnelIslandBridge() {
  const toast = useDynamicIsland("gamepad");
  const activeRef = useRef(false);
  const majorRef = useRef("");
  const playersRef = useRef(-1);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    const applyState = (state: GameTunnelState | null) => {
      const active = !!state && (state.stage === "working" || state.stage === "ready");
      if (!state || !active) {
        if (activeRef.current) {
          activeRef.current = false;
          majorRef.current = "";
          playersRef.current = -1;
          toast.closePersistent(ISLAND_ID);
        }
        return;
      }

      const players = state.peers.filter(
        (peer) => !peer.isLocal && peer.ipv4.trim() !== ""
      ).length;
      const tunnel: IslandTunnelInfo = {
        ip:
          state.port > 0
            ? `${state.hostAddress || "10.144.144.1"}:${state.port}`
            : "正在建立虚拟网络…",
        players,
        role: state.role === "guest" ? "guest" : "host",
        stage: state.stage === "ready" ? "ready" : "working",
        game: state.game,
      };
      const major = `${tunnel.role}|${tunnel.stage}|${tunnel.ip}|${tunnel.game}`;
      const options = {
        id: ISLAND_ID,
        kind: "gameTunnel" as const,
        persistent: true,
        // 最低优先级：普通提示 / 音乐 / 更新下载 / 加速下载等岛都在时才显示联机岛
        priority: "low" as const,
        duration: null,
        iconKey: "gamepad" as const,
        title: tunnel.role === "host" ? "联机房间" : "已加入联机",
        tunnel,
      };

      if (!activeRef.current) {
        activeRef.current = true;
        majorRef.current = major;
        playersRef.current = players;
        toast.showPersistent(options);
      } else if (major !== majorRef.current) {
        majorRef.current = major;
        playersRef.current = players;
        // 同 id 基线 → 走 replace 动画（如 创建中 → 房间已开启）
        toast.showPersistent(options);
      } else if (players !== playersRef.current) {
        playersRef.current = players;
        toast.updatePersistent(ISLAND_ID, options, false);
      }
    };

    invoke<GameTunnelState>("game_tunnel_get_state")
      .then((state) => {
        if (!disposed) applyState(state);
      })
      .catch(() => {});
    listen<GameTunnelState>("game-tunnel-state", (event) => {
      if (!disposed) applyState(event.payload);
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      unlisten?.();
      if (activeRef.current) {
        activeRef.current = false;
        toast.closePersistent(ISLAND_ID);
      }
    };
  }, [toast]);

  return null;
}
