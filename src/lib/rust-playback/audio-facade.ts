import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * Rust 播放内核的「假 audio 元素」。
 *
 * 前端已经没有任何真实音频播放能力：解码、输出、缓冲、seek 全在 Rust 线程里。
 * 这里只做两件事：
 *  1. 把 Rust 的 `music:position` / `music:state` / `music:ended` 翻译成
 *     `timeupdate` / `play` / `pause` / `ended`，让进度条、歌词、灵动岛等
 *     直读 `audioRef.currentTime` 的既有代码一行都不用改；
 *  2. 把 `play()/pause()/currentTime=` 翻译成 IPC 命令。
 *
 * `currentTime` 必须是 **getter**：逐字歌词用 RAF 每帧读，4Hz 的字段会一顿一顿。
 */
type PositionPayload = {
  positionMs: number;
  durationMs: number;
  playing: boolean;
  at: number;
  songId?: string;
};

type StatePayload = {
  playing: boolean;
  positionMs: number;
  durationMs: number;
  volume: number;
  songId: string;
};

export class RustAudioFacade extends EventTarget {
  private basePosMs = 0;
  private baseAt = 0;
  private playing = false;
  private knownDuration = 0;

  private ticker: ReturnType<typeof setInterval> | null = null;
  private unlisten: UnlistenFn[] = [];
  private disposed = false;
  private seekTimer: ReturnType<typeof setTimeout> | null = null;
  private expectedSongId: string | null = null;

  /** 兼容 HTMLAudioElement 的普通属性（Rust 模式下没有实际意义） */
  volume = 1;
  muted = false;
  src = "";
  crossOrigin: string | null = "anonymous";
  preload = "metadata";

  constructor() {
    super();
    void this.init();
  }

  get currentTime(): number {
    const elapsed = this.playing ? performance.now() - this.baseAt : 0;
    const seconds = (this.basePosMs + elapsed) / 1000;
    return this.knownDuration > 0 ? Math.min(seconds, this.knownDuration) : seconds;
  }

  set currentTime(v: number) {
    this.basePosMs = Math.max(0, v * 1000);
    this.baseAt = performance.now();
  }

  get duration(): number {
    return this.knownDuration;
  }

  get paused(): boolean {
    return !this.playing;
  }

  /** 切歌时登记目标曲目：只接受该曲的进度/状态事件，旧曲在途事件全部丢弃 */
  expectTrack(songId: string): void {
    this.expectedSongId = songId;
    this.basePosMs = 0;
    this.baseAt = performance.now();
    this.knownDuration = 0;
    this.setPlaying(false);
  }

  play(): Promise<void> {
    return invoke("music_resume")
      .then(() => undefined)
      .catch(() => undefined);
  }

  pause(): void {
    void invoke("music_pause").catch(() => undefined);
  }

  load(): void {
    // no-op：加载由 Rust 侧负责
  }

  /** 外部（进度条拖动）改位置时，防抖下发 seek */
  seek(seconds: number): void {
    this.currentTime = seconds;
    if (this.seekTimer) clearTimeout(this.seekTimer);
    this.seekTimer = setTimeout(() => {
      this.seekTimer = null;
      void invoke("music_seek", {
        positionMs: Math.max(0, Math.round(seconds * 1000)),
      }).catch(() => undefined);
    }, 80);
  }

  private async init(): Promise<void> {
    try {
      this.unlisten.push(
        await listen<PositionPayload>("music:position", (e) => this.onPosition(e.payload))
      );
      this.unlisten.push(
        await listen<StatePayload>("music:state", (e) => this.onState(e.payload))
      );
      this.unlisten.push(
        await listen("music:ended", () => {
          this.setPlaying(false);
          this.dispatchEvent(new Event("ended"));
        })
      );
      this.unlisten.push(
        await listen<{ message: string }>("music:error", (e) => {
          // 先派发 error 再翻暂停：页面的自愈逻辑会检查 isPlaying，
          // 顺序反了会被判成「用户已暂停」而放弃重试
          this.dispatchEvent(new CustomEvent("error", { detail: e.payload }));
          this.setPlaying(false);
        })
      );
    } catch {
      // 非 Tauri 环境（纯浏览器调试）静默降级
    }

    // 事件到达前的空窗期：主动拉一次快照
    try {
      const snap = await invoke<StatePayload>("music_state");
      this.onState(snap);
    } catch {
      // ignore
    }

    if (this.disposed) return;
    this.ticker = setInterval(() => this.tick(), 250);
  }

  private onPosition(p: PositionPayload): void {
    if (this.expectedSongId && (p.songId || "") !== this.expectedSongId) return;
    const prevDuration = this.knownDuration;
    this.basePosMs = p.positionMs;
    this.baseAt = performance.now();
    if (p.durationMs > 0) this.knownDuration = p.durationMs / 1000;
    this.setPlaying(p.playing);
    // 时长常常先随 position 到达；此前只静默更新会导致 loadedmetadata 不再触发、进度条时长一直为空
    if (Math.abs(this.knownDuration - prevDuration) > 0.5) {
      this.dispatchEvent(new Event("loadedmetadata"));
    }
    this.dispatchEvent(new Event("timeupdate"));
  }

  private onState(s: StatePayload): void {
    if (this.expectedSongId && s.songId && s.songId !== this.expectedSongId) return;
    const prevDuration = this.knownDuration;
    if (s.durationMs > 0) this.knownDuration = s.durationMs / 1000;
    if (!s.playing) {
      this.basePosMs = s.positionMs;
      this.baseAt = performance.now();
    }
    this.setPlaying(s.playing);
    if (Math.abs(this.knownDuration - prevDuration) > 0.5) {
      this.dispatchEvent(new Event("loadedmetadata"));
    }
  }

  private setPlaying(next: boolean): void {
    if (this.playing === next) return;
    this.playing = next;
    this.dispatchEvent(new Event(next ? "play" : "pause"));
  }

  private tick(): void {
    if (!this.playing) return;
    // currentTime 是插值 getter，这里只负责驱动 UI 重算
    this.dispatchEvent(new Event("timeupdate"));
  }

  dispose(): void {
    this.disposed = true;
    if (this.ticker) {
      clearInterval(this.ticker);
      this.ticker = null;
    }
    if (this.seekTimer) {
      clearTimeout(this.seekTimer);
      this.seekTimer = null;
    }
    this.unlisten.forEach((fn) => {
      try {
        fn();
      } catch {
        // ignore
      }
    });
    this.unlisten = [];
  }
}
