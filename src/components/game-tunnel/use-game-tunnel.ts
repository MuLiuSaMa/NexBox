import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { GameTunnelState } from "@/config/game-tunnel";

/** 订阅后端联机会话快照（离开页面不会停止房间，页面从不主动 stop） */
export function useGameTunnelState(): GameTunnelState | null {
  const [state, setState] = useState<GameTunnelState | null>(null);

  useEffect(() => {
    let disposed = false;
    invoke<GameTunnelState>("game_tunnel_get_state")
      .then((snapshot) => {
        if (!disposed) setState(snapshot);
      })
      .catch(() => {});
    const unlisten = listen<GameTunnelState>("game-tunnel-state", (event) => {
      if (!disposed) setState(event.payload);
    });
    return () => {
      disposed = true;
      void unlisten.then((fn) => fn());
    };
  }, []);

  return state;
}
