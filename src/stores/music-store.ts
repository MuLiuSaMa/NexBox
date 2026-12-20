import { create } from "zustand";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen, emit } from "@tauri-apps/api/event";
import { Store } from "@tauri-apps/plugin-store";
import type {
  Song,
  Artist,
  Playlist,
  LoginInfo,
  Lyrics,
  PlayMode,
  PlaybackQuality,
  SongUrlResult,
  MusicProvider,
  CommentPage,
  Album,
  Mv,
  ArtistDetail,
  ExternalPlayback,
  SmtcState,
  PlayHistoryEntry,
} from "@/types/music";
import { buildKaraokeLines } from "@/lib/karaoke-lyrics";
import { store } from "@/lib/store";
import { volumeToGain, clampVolume } from "@/lib/volume";

/** 汽水签名依赖探测/下载接口（对应 Rust 端 QishuiDepsStatus） */
interface QishuiDepsStatusPayload {
  ready: boolean;
  node_ready: boolean;
  bdms_ready: boolean;
  node_source: string;
  bdms_source: string;
  downloading: boolean;
}

// 模块级：无版权自动跳过控制
let isAutoSkipping = false;
let unplayableSkipCount = 0;
// 汽水扫码登录轮询进行中标记
let qishuiQrPolling = false;

/**
 * 汽水签名依赖缺失（后端 QISHUI_DEPS_MISSING 标记）的统一处理：
 * 取不到 Node 包时 qishui_song_url 会直接抛错，若只写控制台就成了「点了没反应」，
 * 这里把它转成可见提示并把 qishuiDeps 标成未就绪，让界面出现「下载 Node 包」引导。
 * 返回是否命中该错误，调用方据此决定是否再发通用失败提示。
 */
function notifyQishuiDepsMissing(e: unknown): boolean {
  if (!String(e).includes("QISHUI_DEPS_MISSING")) return false;
  useMusicStore.setState((s) => ({
    qishuiDeps: { ...s.qishuiDeps, checked: true, ready: false, downloading: false },
    musicToast: { type: "warning", message: "汽水音乐需下载 Node 包后才能播放「听歌模式」与 VIP 全曲" },
  }));
  void useMusicStore.getState().checkQishuiDeps(true);
  return true;
}

/**
 * 各平台返回的音质 token 命名不统一（汽水 hi_res / highest，酷狗 exhigh，QQ master…），
 * 直接显示会在界面上露出英文。这里归一成中文档位名，认不出的原样显示，不猜。
 */
const QUALITY_LABELS: Record<string, string> = {
  jymaster: "超清母带",
  master: "超清母带",
  hi_res: "高清臻音",
  hires: "高清臻音",
  lossless: "无损",
  flac: "无损",
  exhigh: "极高",
  highest: "极高",
  higher: "较高",
  high: "较高",
  hq: "较高",
  standard: "标准",
  normal: "标准",
  medium: "标准",
};

function qualityLabel(raw: string): string {
  if (!raw) return "";
  return QUALITY_LABELS[raw.trim().toLowerCase()] ?? raw;
}

interface MusicState {
  // 播放状态
  currentSong: Song | null;
  isPlaying: boolean;
  currentTime: number;
  duration: number;
  volume: number;
  prevVolume: number;
  playMode: PlayMode;
  playQueue: Song[];
  currentIndex: number;
  // 心动模式：基于当前歌曲的相似歌曲动态队列（仅网易云源）
  heartbeatQueue: Song[];
  heartbeatLoading: boolean;
  // 心动模式已播放过的歌曲 ID（用于去重，避免相似歌曲重复播放）
  heartbeatPlayedIds: Set<string>;
  // 实际成功播放的历史栈（末尾为最近一首）：「上一首」按此回溯真实播放顺序，会话级不持久化
  playHistory: Song[];
  /** 持久化播放历史（最近在前）：跨所有平台的完整播放时间线，供左侧「播放历史」列表 */
  playHistoryList: PlayHistoryEntry[];
  // 播放队列右侧抽屉是否展开（会话级）
  queuePanelOpen: boolean;

  // 本地导入歌曲
  localSongs: Song[];
  // 本地导入进行中（文件夹/多文件导入耗时长，用于 UI 反馈避免误以为卡死）
  importingLocal: boolean;

  // 登录状态 (多平台)
  loginInfo: LoginInfo | null; // 当前播放源的登录信息 (向后兼容)
  loginInfos: Record<MusicProvider, LoginInfo | null>; // 所有平台登录信息
  playbackSource: MusicProvider; // 当前播放源
  // 搜索平台（独立于播放源，供搜索结果页切换不同平台：歌曲/歌单/歌手）
  searchProvider: MusicProvider;

  // 外部客户端播放（SMTC 接管系统媒体会话，供灵动岛显示）
  externalTrack: ExternalPlayback["track"];
  externalPlaying: boolean;
  externalPositionMs: number;
  externalDurationMs: number;

  // 数据
  searchResults: Song[];
  userPlaylists: Playlist[];
  userPlaylistsError: string;
  // 左侧「我的歌单」面板的曲目
  leftPlaylistTracks: Song[];
  leftPlaylistMeta: Playlist | null;
  // 右侧「推荐歌单」面板的曲目
  rightPlaylistTracks: Song[];
  rightPlaylistMeta: Playlist | null;
  // 歌单分页
  leftPlaylistTotalTrackIds: string[];
  rightPlaylistTotalTrackIds: string[];
  leftPlaylistLoadingMore: boolean;
  // 歌单内搜索时「先加载全部曲目」的进行中标记
  leftPlaylistLoadingAll: boolean;
  rightPlaylistLoadingMore: boolean;
  likedSongIds: Set<string>;
  currentLyrics: Lyrics | null;
  /// currentLyrics 所属的歌曲 id（运行时判定本地歌曲是否有歌词的兜底依据）
  currentLyricsSongId: string | null;
  recommendations: Playlist[];
  recommendSongs: Song[];
  dailyRecommendPlaylists: Playlist[];

  // 歌手搜索
  artistSearchResults: Artist[];
  artistSongs: Song[];
  selectedArtist: Artist | null;
  searchingArtists: boolean;
  loadingArtistSongs: boolean;
  artistDetail: ArtistDetail | null;
  artistAlbums: Album[];
  artistMvs: Mv[];
  albumDetailSongs: Song[];
  albumDetailMeta: Album | null;
  loadingArtistDetail: boolean;
  loadingArtistAlbums: boolean;
  loadingArtistMvs: boolean;
  loadingAlbumDetail: boolean;

  // 歌单搜索
  playlistSearchResults: Playlist[];
  searchingPlaylists: boolean;

  // 官方榜单
  officialCharts: Playlist[];

  // 音质
  playbackQuality: PlaybackQuality;
  currentQuality: string;
  currentBitrate: number;

  // 代理端口
  proxyPort: number;

  // 歌词字体大小
  lyricsFontSize: number;
  // 歌词高亮颜色
  lyricsHighlightColor: string;

  // 透明彩胶样式：胶片颜色模式（auto=跟随封面主色 / custom=手动固定色）与手动颜色
  vinylColorMode: "auto" | "custom";
  vinylCustomColor: string;

  // 桌面歌词设置
  desktopLyricsVisible: boolean;
  desktopLyricsFontSize: number;
  desktopLyricsFontFamily: string;
  desktopLyricsHighlightColor: string;
  desktopLyricsBaseColor: string;
  desktopLyricsLineCount: 1 | 2;
  desktopLyricsLocked: boolean;
  desktopLyricsShowTranslation: boolean;
  desktopLyricsHideUnlockBtn: boolean;

  // UI 状态
  searching: boolean;
  loadingPlaylists: boolean;
  loadingLeftTracks: boolean;
  loadingRightTracks: boolean;
  loadingLyrics: boolean;
  expandedStyle: "glass" | "modern" | "immersive" | "spectrum" | "vinyl" | "cover";
  dynamicEnabled: boolean;
  coverFilmEffect: boolean;
  // 键盘媒体键控制内置播放器（设置 → 高级 → 媒体键控制）
  mediaKeysEnabled: boolean;

  // Toast 通知
  musicToast: { type: "warning" | "success"; message: string } | null;

  // 汽水「听歌模式」会话：用于播完一批后自动拉取下一批
  qishuiFeedSession: {
    sceneModeId: number | null;
    subQueueType: string | null;
    playedIds: string[];
  } | null;

  // 音频元素引用
  audioRef: HTMLAudioElement | null;

  // Actions
  init: () => Promise<void>;
  setAudioRef: (audio: HTMLAudioElement | null) => void;

  // 本地导入歌曲 Actions
  loadLocalSongs: () => Promise<void>;
  importLocalSongs: (paths: string[]) => Promise<{ count: number; noCoverCount: number }>;
  importLocalFolder: (folder: string) => Promise<{ count: number; noCoverCount: number }>;
  setImportingLocal: (importing: boolean) => void;
  removeLocalSong: (id: string) => Promise<void>;
  clearLocalSongs: () => Promise<void>;

  // 播放历史（持久化，跨平台）
  loadPlayHistoryList: () => Promise<void>;
  /** 删除一条历史：按平台 + 歌曲 id 定位，避开列表实时重排后下标错位删错条目 */
  removePlayHistoryEntry: (provider: string, id: string) => void;
  clearPlayHistoryList: () => Promise<void>;

  search: (keywords: string) => Promise<void>;
  searchArtists: (keywords: string) => Promise<void>;
  loadArtistSongs: (artistId: string, offset?: number) => Promise<void>;
  loadArtistDetail: (artistId: string) => Promise<void>;
  loadArtistAlbums: (artistId: string, offset?: number) => Promise<void>;
  loadArtistMvs: (artistId: string, offset?: number) => Promise<void>;
  loadAlbumDetail: (albumId: string) => Promise<void>;
  clearArtistState: () => void;
  searchPlaylists: (keywords: string) => Promise<void>;
  playSong: (song: Song, queue?: Song[], opts?: { fromHistory?: boolean }) => Promise<void>;
  /** 追加歌曲到播放队列尾部（去重，上限 2000），返回实际新增数量 */
  appendToQueue: (songs: Song[]) => number;
  /** 从播放队列移除指定位置歌曲；移除当前播放歌曲时自动续播下一首，队列空则暂停 */
  removeFromQueue: (index: number) => void;
  /** 拖拽调整播放顺序：把 from 位置的歌曲移动到 to 位置，当前歌曲跟随 */
  reorderQueue: (from: number, to: number) => void;
  /** 清空播放队列（保留当前播放歌曲，不打断播放） */
  clearQueue: () => void;
  setQueuePanelOpen: (open: boolean) => void;
  togglePlay: () => void;
  /** 重新取址并从指定位置续播（暂停过久直链过期 / 播放中断时自愈用），成功返回 true */
  resumeWithFreshUrl: (song: Song, positionSec: number) => Promise<boolean>;
  /** 关闭播放：停止音频并清空当前歌曲/队列，底部播放条随之收起 */
  closePlayback: () => void;
  nextTrack: () => void;
  prevTrack: () => void;
  seekTo: (time: number) => void;
  setVolume: (v: number) => void;
  togglePlayMode: () => void;
  /** 外部客户端控制命令（SMTC）：play-pause | prev | next | seek */
  externalControl: (action: "play-pause" | "prev" | "next" | "seek", valueMs?: number) => void;
  loadHeartbeatSongs: (baseSong: Song | null) => Promise<void>;
  setPlaybackQuality: (quality: PlaybackQuality) => Promise<void>;
  setLyricsFontSize: (size: number) => Promise<void>;
  setLyricsHighlightColor: (color: string) => Promise<void>;
  setVinylColorMode: (mode: "auto" | "custom") => Promise<void>;
  setVinylCustomColor: (color: string) => Promise<void>;
  setExpandedStyle: (style: "glass" | "modern" | "immersive" | "spectrum" | "vinyl" | "cover") => Promise<void>;
  setDynamicEnabled: (enabled: boolean) => Promise<void>;
  setCoverFilmEffect: (enabled: boolean) => Promise<void>;
  // 键盘媒体键控制（仅更新内存态）
  setMediaKeysEnabled: (enabled: boolean) => void;
  // 立即重推一次 SMTC 播放状态（重新开启媒体键后马上恢复系统媒体会话）
  refreshSmtc: () => void;
  setCurrentTime: (t: number) => void;
  setDuration: (d: number) => void;

  // 桌面歌词 Actions
  toggleDesktopLyrics: () => Promise<void>;
  setDesktopLyricsVisible: (visible: boolean) => Promise<void>;
  setDesktopLyricsFontSize: (size: number) => Promise<void>;
  setDesktopLyricsFontFamily: (family: string) => Promise<void>;
  setDesktopLyricsHighlightColor: (color: string) => Promise<void>;
  setDesktopLyricsBaseColor: (color: string) => Promise<void>;
  setDesktopLyricsLineCount: (count: 1 | 2) => Promise<void>;
  setDesktopLyricsLocked: (locked: boolean) => Promise<void>;
  setDesktopLyricsShowTranslation: (show: boolean) => Promise<void>;
  setDesktopLyricsHideUnlockBtn: (hide: boolean) => Promise<void>;
  toggleDesktopLyricsHideUnlockBtn: () => Promise<void>;
  emitDesktopLyricsSettings: () => void;
  emitDesktopLyricsData: () => void;

  loginStatus: () => Promise<void>;
  loginStatusFor: (provider: MusicProvider) => Promise<void>;
  loginWithCookie: (cookie: string) => Promise<boolean>;
  logout: () => Promise<void>;
  logoutFor: (provider: MusicProvider) => Promise<void>;
  openLoginWindow: (provider?: MusicProvider) => Promise<void>;
  switchPlaybackSource: (provider: MusicProvider) => Promise<void>;
  setSearchProvider: (provider: MusicProvider) => void;
  loadAllLoginStatuses: () => Promise<void>;

  // 汽水音乐扫码登录（全局弹窗状态）
  qishuiQrOpen: boolean;
  qishuiQrUrl: string;
  qishuiQrKey: string;
  qishuiQrLoading: boolean;
  qishuiQrStatus: string;
  openQishuiQr: () => Promise<void>;
  closeQishuiQr: () => void;
  // 汽水签名依赖（node.exe + bdms.node + metasecml.dll）状态：缺失时前端引导手动下载
  qishuiDeps: {
    checked: boolean;
    ready: boolean;
    nodeReady: boolean;
    bdmsReady: boolean;
    nodeSource: string;
    bdmsSource: string;
    downloading: boolean;
    progress: number;
    error: string;
  };
  checkQishuiDeps: (force?: boolean) => Promise<void>;
  downloadQishuiDeps: () => Promise<void>;

  // 酷狗概念版登录 / 签到 / 领VIP
  kugouConceptSendCaptcha: (mobile: string) => Promise<{ ok: boolean }>;
  kugouConceptPhoneLogin: (
    mobile: string,
    code: string,
    userid?: string
  ) => Promise<{
    ok: boolean;
    needAccount?: boolean;
    accounts?: { userid: string; nickname: string; pic: string; p_grade: string }[];
    login?: LoginInfo;
    risk?: boolean;
    eventid?: string;
  }>;
  kugouConceptPasswordLogin: (
    username: string,
    password: string
  ) => Promise<{
    ok: boolean;
    needAccount?: boolean;
    accounts?: { userid: string; nickname: string; pic: string; p_grade: string }[];
    login?: LoginInfo;
    risk?: boolean;
    eventid?: string;
  }>;
  kugouConceptVerifyInfo: (eventid: string) => Promise<{ v_type: number; txappid: string }>;
  kugouConceptSubmitVerify: (eventid: string, vType: number, verifycode: string) => Promise<{ ok: boolean }>;
  kugouConceptSign: () => Promise<{ ok: boolean; message: string; award_vip_hour?: number }>;
  kugouConceptClaimVip: () => Promise<{
    day: { ok: boolean; message: string; already?: boolean; risk?: boolean };
    upgrade: { ok: boolean; message: string; already?: boolean; risk?: boolean };
  }>;
  applyKugouConceptLogin: (info: LoginInfo) => void;

  loadUserPlaylists: () => Promise<void>;
  loadUserPlaylistsFor: (provider: MusicProvider) => Promise<void>;
  playQishuiFeed: (sceneModeId?: number, subQueueType?: string) => Promise<void>;
  loadMoreQishuiFeed: () => Promise<Song | null>;
  loadLeftPlaylistTracks: (id: string) => Promise<void>;
  loadMoreLeftPlaylistTracks: () => Promise<void>;
  // 歌单内搜索：一次性把当前歌单全部剩余曲目拉齐到 leftPlaylistTracks
  loadAllLeftPlaylistTracks: () => Promise<void>;
  loadRightPlaylistTracks: (id: string) => Promise<void>;
  loadRightRankTracks: (rankId: string) => Promise<void>;
  loadMoreRightPlaylistTracks: () => Promise<void>;
  loadLikedList: (opts?: { forceSongId?: string; forceLiked?: boolean }) => Promise<void>;
  toggleLike: (songId: string) => Promise<void>;
  loadLyrics: (songId: string) => Promise<void>;
  loadLyricsForSong: (song: Song) => Promise<void>;
  loadRecommendations: () => Promise<void>;
  loadOfficialCharts: () => Promise<void>;
  togglePlaylistSubscribe: (playlistId: string, currentSubscribed: boolean) => Promise<void>;

  // 评论系统
  currentComments: CommentPage | null;
  loadingComments: boolean;
  sendingComment: boolean;
  commentError: string;
  loadComments: (songId: string, page?: number) => Promise<void>;
  sendComment: (songId: string, content: string) => Promise<boolean>;
  clearComments: () => void;
}

let storeInstance: Store | null = null;
const getStore = async (): Promise<Store> => {
  if (!storeInstance) {
    storeInstance = await Store.load("music-player-settings.json");
  }
  return storeInstance;
};

// 序列化本地歌曲对象用于持久化，确保字段完整
function serializeLocalSong(song: Song): Record<string, unknown> {
  return {
    provider: "local",
    id: song.id,
    name: song.name,
    artist: song.artist,
    artists: song.artists || [],
    album: song.album,
    cover: song.cover || "",
    duration: song.duration,
    fee: song.fee ?? 0,
    playable: song.playable ?? true,
    language: song.language ?? 0,
    hash: song.hash,
    _localPath: song._localPath,
    _localCoverPath: song._localCoverPath,
    _localHasLyric: song._localHasLyric,
  };
}

// ============================================================
//  持久化播放历史（跨平台：网易云/酷狗/QQ/咪咕/汽水/本地导入）
//  区别于会话级 playHistory（「上一首」回溯栈），这里存的是完整时间线
// ============================================================

/** 持久化播放历史上限：每条含完整 Song，300 条约 100KB JSON */
const MAX_PERSIST_HISTORY = 300;

/**
 * 序列化历史条目里的歌曲：白名单输出所有播放必需字段（跨平台 mid/hash/content_id 等），
 * 封面为 data URI 时不写入（单张封面就能上几百 KB，会把 store 文件撑爆），
 * 本地歌曲重启后靠 _localCoverPath 还原。
 */
function serializeHistorySong(song: Song): Record<string, unknown> {
  return {
    provider: song.provider,
    id: song.id,
    mid: song.mid,
    media_mid: song.media_mid,
    name: song.name,
    artist: song.artist,
    artists: song.artists || [],
    album: song.album,
    cover: (song.cover || "").startsWith("data:") ? "" : song.cover || "",
    duration: song.duration,
    fee: song.fee ?? 0,
    playable: song.playable ?? true,
    language: song.language ?? 0,
    hash: song.hash,
    album_id: song.album_id,
    album_audio_id: song.album_audio_id,
    hq_hash: song.hq_hash,
    sq_hash: song.sq_hash,
    res_hash: song.res_hash,
    qq_song_id: song.qq_song_id,
    content_id: song.content_id,
    _localPath: song._localPath,
    _localCoverPath: song._localCoverPath,
    _localHasLyric: song._localHasLyric,
  };
}

// 防抖落盘：每首歌播放时写一次文件太重，合并到 1.2s 窗口
let historySaveTimer: ReturnType<typeof setTimeout> | null = null;

async function writeHistoryList(): Promise<void> {
  try {
    const s = await getStore();
    await s.set(
      "playHistoryList",
      useMusicStore.getState().playHistoryList.map((e) => ({
        song: serializeHistorySong(e.song),
        playedAt: e.playedAt,
      })),
    );
    await s.save();
  } catch (e) {
    console.error("[Music] persist play history failed:", e);
  }
}

/** 防抖写入播放历史 */
function schedulePersistHistory(): void {
  if (historySaveTimer) clearTimeout(historySaveTimer);
  historySaveTimer = setTimeout(() => {
    historySaveTimer = null;
    void writeHistoryList();
  }, 1200);
}

/** 立即落盘（清空、页面卸载时用），同时取消未到期的防抖任务 */
function flushPersistHistory(): void {
  if (historySaveTimer) {
    clearTimeout(historySaveTimer);
    historySaveTimer = null;
  }
  void writeHistoryList();
}

/**
 * 播放成功后记一条历史：同一平台同一首歌去重（旧条目删掉、新的置顶），
 * 保证列表内不重复且播完立即反映到最新位置；不同平台的同名歌各留一条（不去重）。
 */
function appendPersistedHistory(song: Song): void {
  const now = Date.now();
  useMusicStore.setState((state) => {
    // 仅按 provider+id 去掉本平台已有的旧记录，跨平台不受影响
    const deduped = state.playHistoryList.filter(
      (e) => !(e.song.provider === song.provider && e.song.id === song.id)
    );
    const next = [{ song, playedAt: now }, ...deduped];
    return {
      playHistoryList: next.length > MAX_PERSIST_HISTORY ? next.slice(0, MAX_PERSIST_HISTORY) : next,
    };
  });
  schedulePersistHistory();
}

/// 后端 import_local_music / import_local_music_folder 返回的单首歌曲元信息
interface LocalSongInfoPayload {
  id: string;
  name: string;
  path: string;
  size: number;
  extension: string;
  title: string;
  artist: string;
  album: string;
  duration_ms: number;
  cover_path: string;
  cover_source: string;
  /// 是否存在同目录的同名歌词文件
  has_lyric: boolean;
}

/// 把后端返回的本地歌曲元信息合并进 localSongs 并持久化（供单文件/文件夹导入复用）
async function mergeLocalSongInfos(
  infos: LocalSongInfoPayload[],
  set: (partial: (state: unknown) => unknown) => void,
  get: () => { localSongs: Song[] }
): Promise<{ count: number; noCoverCount: number }> {
  if (infos.length === 0) return { count: 0, noCoverCount: 0 };

  const newSongs: Song[] = infos.map((info) => ({
    provider: "local",
    id: info.id,
    // 优先使用音频标签中的标题，回退到文件名
    name: info.title || info.name,
    artist: info.artist || "本地音乐",
    artists: info.artist ? [{ name: info.artist }] : [],
    album: info.album,
    // 封面：后端返回缓存文件路径，转换为 asset 协议 URL 供 <img> 加载
    cover: info.cover_path ? convertFileSrc(info.cover_path) : "",
    duration: info.duration_ms,
    fee: 0,
    playable: true,
    language: 0,
    // 本地歌曲专用：文件绝对路径，用于 convertFileSrc 播放
    // 复用 hash 字段存放绝对路径，避免修改 Song 结构
    hash: info.path,
    _localPath: info.path,
    // 封面缓存文件绝对路径，用于持久化与重启后恢复封面
    _localCoverPath: info.cover_path || undefined,
    // 是否存在同目录歌词文件，播放器据此决定是否显示歌词面板
    _localHasLyric: info.has_lyric,
  }));

  set((state) => {
    const st = state as { localSongs: Song[] };
    // 用 Map 以 id 为键做去重合并，O(n) 而非 O(n²)，避免大列表导入时卡顿
    const merged = new Map<string, Song>();
    for (const song of st.localSongs) {
      merged.set(song.id, song);
    }
    for (const song of newSongs) {
      merged.set(song.id, song);
    }
    return { localSongs: Array.from(merged.values()) };
  });

  // 持久化完整 Song 对象，确保重启后 provider 等字段不丢失
  const s = await getStore();
  const finalList = get().localSongs.map(serializeLocalSong);
  await s.set("localSongs", finalList);
  await s.save();

  return { count: newSongs.length, noCoverCount: infos.filter((info) => !info.cover_path).length };
}

// 桌面歌词时间同步定时器
let timeSyncTimer: ReturnType<typeof setInterval> | null = null;
// 防止 React Strict Mode 双重调用 init 导致重复注册 listener
let listenersRegistered = false;
// 页面关闭时仅注册一次 unload 清理，避免重复绑定
let unloadCleanupBound = false;
// 当前已绑定 SMTC 事件的 <audio> 元素，用于替换/卸载时解绑，防止监听残留
let smtcBoundAudio: HTMLAudioElement | null = null;
// SMTC 事件具名回调：绑定/解绑需引用同一函数
function onSmtcTimeUpdate() {
  pushSmtc();
}
// 最近一次进入暂停态的时刻（0 表示当前不在暂停态）。暂停很久后各平台的带签名直链可能已过期，
// 恢复播放时据此判断是否需要重新取址，避免引擎拿旧链接 seek/读取失败导致「按播放没反应」。
let pausedAtMs = 0;
// 防止连按播放键/错误自愈并发触发多次重新取址
let resumeRefreshInFlight = false;
// playSong 正在取址/切歌中：此时按播放键不能去恢复引擎里上一首的旧解码器
let playSongInFlight = false;
// 无版权/无法播放时的延迟自动跳过定时器：新一次 playSong 必须让它失效，否则会把新歌再跳掉
let autoSkipTimer: ReturnType<typeof setTimeout> | null = null;
/** 推送播放/暂停态到桌面歌词窗口；暂停时附带精确停顿位置，停止副窗口的插值漂移 */
function emitDesktopLyricsPlayback(isPlaying: boolean) {
  const s = useMusicStore.getState();
  if (!s.desktopLyricsVisible) return;
  if (!isPlaying) {
    emit("desktop-lyrics:time", {
      currentTime: s.audioRef?.currentTime ?? 0,
      isPlaying: false,
    });
  }
  emit("desktop-lyrics:state", { isPlaying, playMode: s.playMode, volume: s.volume });
}
function onSmtcPlay() {
  pausedAtMs = 0;
  useMusicStore.setState({ isPlaying: true });
  pushSmtc(true);
  emitDesktopLyricsPlayback(true);
}
function onSmtcPause() {
  pausedAtMs = Date.now();
  useMusicStore.setState({ isPlaying: false });
  pushSmtc(true);
  emitDesktopLyricsPlayback(false);
}
function onSmtcLoadedMetadata() {
  pushSmtc(true);
}
function onSmtcEnded() {
  pushSmtc(true);
}
function bindSmtcHandlers(audio: HTMLAudioElement) {
  audio.addEventListener("timeupdate", onSmtcTimeUpdate);
  audio.addEventListener("play", onSmtcPlay);
  audio.addEventListener("pause", onSmtcPause);
  audio.addEventListener("loadedmetadata", onSmtcLoadedMetadata);
  audio.addEventListener("ended", onSmtcEnded);
}
function unbindSmtcHandlers(audio: HTMLAudioElement | null) {
  if (!audio) return;
  audio.removeEventListener("timeupdate", onSmtcTimeUpdate);
  audio.removeEventListener("play", onSmtcPlay);
  audio.removeEventListener("pause", onSmtcPause);
  audio.removeEventListener("loadedmetadata", onSmtcLoadedMetadata);
  audio.removeEventListener("ended", onSmtcEnded);
}
// 存储 Tauri 事件监听器的取消函数，防止内存泄漏
const unlistenFns: (() => void)[] = [];

function startTimeSync() {
  if (timeSyncTimer) return;
  timeSyncTimer = setInterval(() => {
    const state = useMusicStore.getState();
    // 仅桌面歌词可见且音频实际出声时同步（含暂停缓出期间，桌面歌词需跟随渐弱的音乐）
    if (state.audioRef && state.desktopLyricsVisible && !state.audioRef.paused) {
      emit("desktop-lyrics:time", {
        currentTime: state.audioRef.currentTime,
        isPlaying: true,
      });
    }
  }, 200);
}
export function stopTimeSync() {
  if (timeSyncTimer) {
    clearInterval(timeSyncTimer);
    timeSyncTimer = null;
  }
}

/** 清理所有 Tauri 事件监听器，防止内存泄漏 */
export function cleanupMusicListeners() {
  unlistenFns.forEach((fn) => fn());
  unlistenFns.length = 0;
  listenersRegistered = false;
  unbindSmtcHandlers(smtcBoundAudio);
  smtcBoundAudio = null;
  stopTimeSync();
  // 退出前把防抖窗口内的播放历史落盘，避免丢失最近一条
  flushPersistHistory();
}

/** 绑定页面卸载时的统一清理（只注册一次），避免 Tauri listener/音频监听残留在整个会话 */
function bindUnloadCleanup() {
  if (unloadCleanupBound) return;
  unloadCleanupBound = true;
  window.addEventListener("beforeunload", cleanupMusicListeners);
}

/** 暂停超过该时长后恢复播放：各平台返回的音频直链带时效签名，旧链大概率已过期 */
const RESUME_REFRESH_AFTER_MS = 5 * 60 * 1000;

/** 酷狗概念版复用酷狗核心能力，仅 cookie/登录态独立 */
function isKugouProvider(provider: string): boolean {
  return provider === "kugou" || provider === "kugou_concept";
}
function kugouProviderArg(provider: string): { provider?: "kugou_concept" } {
  return provider === "kugou_concept" ? { provider: "kugou_concept" } : {};
}

/** 按歌曲所属平台取播放地址（每次调用都会拿到一条新的带时效直链） */
async function fetchSongSource(song: Song, quality: PlaybackQuality): Promise<SongUrlResult> {
  if (isKugouProvider(song.provider)) {
    return invoke<SongUrlResult>("kugou_song_url", {
      hash: song.hash || song.id,
      albumId: song.album_id,
      albumAudioId: song.album_audio_id,
      quality,
      hqHash: song.hq_hash,
      sqHash: song.sq_hash,
      resHash: song.res_hash,
      ...kugouProviderArg(song.provider),
    });
  }
  if (song.provider === "qqmusic") {
    return invoke<SongUrlResult>("qq_song_url", {
      mid: song.mid || song.id,
      mediaMid: song.media_mid,
      quality,
    });
  }
  if (song.provider === "migu") {
    return invoke<SongUrlResult>("migu_song_url", {
      contentId: song.content_id || song.id,
      copyrightId: song.id,
      quality,
    });
  }
  if (song.provider === "qishui") {
    return invoke<SongUrlResult>("qishui_song_url", { id: song.id, quality });
  }
  return invoke<SongUrlResult>("music_song_url", { id: song.id, quality });
}

// ── 下一首取址预取：切歌时免去网络/解密等待，让旧歌淡出与新歌淡入自然衔接 ──
const SOURCE_PREFETCH_TTL_MS = 4 * 60 * 1000;
type SourcePrefetchEntry = {
  at: number;
  promise: Promise<SongUrlResult>;
  result?: SongUrlResult;
};
const sourcePrefetch = new Map<string, SourcePrefetchEntry>();
function sourceCacheKey(song: Song, quality: PlaybackQuality): string {
  return `${song.provider}:${song.id}:${quality}`;
}
/** 未过期且已完成的预取结果（同步可判）：有值时可跳过提前停旧歌，让引擎做交叉淡化 */
function peekPrefetchedSource(song: Song, quality: PlaybackQuality): SongUrlResult | null {
  const key = sourceCacheKey(song, quality);
  const hit = sourcePrefetch.get(key);
  if (!hit) return null;
  if (Date.now() - hit.at >= SOURCE_PREFETCH_TTL_MS) {
    sourcePrefetch.delete(key);
    return null;
  }
  return hit.result ?? null;
}
function getPrefetchEntry(song: Song, quality: PlaybackQuality): SourcePrefetchEntry | null {
  const key = sourceCacheKey(song, quality);
  const hit = sourcePrefetch.get(key);
  if (!hit) return null;
  if (Date.now() - hit.at >= SOURCE_PREFETCH_TTL_MS) {
    sourcePrefetch.delete(key);
    return null;
  }
  return hit;
}
async function fetchSongSourceCached(song: Song, quality: PlaybackQuality): Promise<SongUrlResult> {
  const key = sourceCacheKey(song, quality);
  const hit = sourcePrefetch.get(key);
  if (hit) {
    if (Date.now() - hit.at < SOURCE_PREFETCH_TTL_MS) {
      try {
        return await hit.promise;
      } catch {
        sourcePrefetch.delete(key);
      }
    } else {
      sourcePrefetch.delete(key);
    }
  }
  return fetchSongSource(song, quality);
}

// 汽水「听歌模式」下一批预取状态
let qishuiFeedPrefetchInFlight = false;
let qishuiFeedPrefetchCooldownUntil = 0;

function prefetchNextSong(): void {
  const st = useMusicStore.getState();
  if (!st.currentSong) return;
  let nextSong: Song | null = null;
  if (st.playMode === "list") {
    const nextIdx = st.currentIndex + 1;
    if (nextIdx < st.playQueue.length) nextSong = st.playQueue[nextIdx];
  } else if (st.playMode === "heartbeat") {
    nextSong = st.heartbeatQueue[0] ?? null;
  }
  if (!nextSong || nextSong.provider === "local") return;
  if (
    nextSong.provider === st.currentSong.provider &&
    nextSong.id === st.currentSong.id
  ) {
    return;
  }
  const key = sourceCacheKey(nextSong, st.playbackQuality);
  const hit = sourcePrefetch.get(key);
  if (hit && Date.now() - hit.at < SOURCE_PREFETCH_TTL_MS) return;
  if (sourcePrefetch.size > 6) sourcePrefetch.clear();
  const p = fetchSongSource(nextSong, st.playbackQuality);
  const entry: SourcePrefetchEntry = { at: Date.now(), promise: p };
  p.then((res) => {
    if (sourcePrefetch.get(key) === entry) entry.result = res;
  }).catch(() => {
    if (sourcePrefetch.get(key) === entry) sourcePrefetch.delete(key);
  });
  sourcePrefetch.set(key, entry);
}

/** 汽水听歌模式：剩最后一首时提前拉下一批追加进队列，播完不卡顿 */
function maybePrefetchQishuiFeed(): void {
  const st = useMusicStore.getState();
  const session = st.qishuiFeedSession;
  if (!session || st.playbackSource !== "qishui" || st.playMode !== "list") return;
  const remaining = st.playQueue.length - 1 - st.currentIndex;
  if (remaining > 1) return;
  if (qishuiFeedPrefetchInFlight || Date.now() < qishuiFeedPrefetchCooldownUntil) return;
  qishuiFeedPrefetchInFlight = true;
  invoke<Song[]>("qishui_feed", {
    limit: 40,
    sceneModeId: session.sceneModeId,
    subQueueType: session.subQueueType,
    playedIds: session.playedIds,
  })
    .then((songs) => {
      const cur = useMusicStore.getState();
      const curSession = cur.qishuiFeedSession;
      if (!curSession || curSession.sceneModeId !== session.sceneModeId) return;
      const existing = new Set(cur.playQueue.map((s) => s.id));
      const fresh = (songs || []).filter((s) => !existing.has(s.id));
      if (!fresh.length) {
        qishuiFeedPrefetchCooldownUntil = Date.now() + 5000;
        return;
      }
      const playedIds = Array.from(
        new Set([...curSession.playedIds, ...(songs || []).map((s) => s.id)])
      );
      useMusicStore.setState({
        playQueue: [...cur.playQueue, ...fresh],
        qishuiFeedSession: { ...curSession, playedIds },
      });
    })
    .catch((e) => {
      console.error("prefetch qishui feed failed:", e);
      qishuiFeedPrefetchCooldownUntil = Date.now() + 5000;
    })
    .finally(() => {
      qishuiFeedPrefetchInFlight = false;
    });
}

function scheduleNextPrefetch(): void {
  const cur = useMusicStore.getState().currentSong;
  // 汽水当前歌的流式解密可能还在下首块数据，稍等再预取下一首；300ms 足够错开首块
  if (cur?.provider === "qishui") {
    setTimeout(() => {
      prefetchNextSong();
      maybePrefetchQishuiFeed();
    }, 300);
  } else {
    prefetchNextSong();
    maybePrefetchQishuiFeed();
  }
}

async function getProxyAudioUrl(rawUrl: string, proxyPort: number): Promise<string> {
  // 汽水解密的音频落在本机临时目录，后端给的是 file:// 直链。
  // 音频代理只接受 http(s)（file:// 会被 400 拒掉，表现为 audio error 后反复重播同一首），
  // 本地文件改走 asset 协议，与导入的本地歌曲同一条路。
  if (rawUrl.startsWith("file://")) {
    let p = rawUrl.slice("file://".length);
    // file:///C:/... 形式：去掉 asset 协议不认的前导斜杠
    if (p.startsWith("/")) p = p.slice(1);
    return convertFileSrc(p);
  }
  if (!proxyPort) {
    proxyPort = await invoke<number>("cmd_get_proxy_port");
  }
  return `http://127.0.0.1:${proxyPort}/audio?url=${encodeURIComponent(rawUrl)}`;
}

/** 传给 Rust 播放内核的曲目元信息（只用于 UI 快照） */
function songMeta(song: Song) {
  return {
    id: song.id,
    name: song.name,
    artist: song.artist,
    cover: song.cover || "",
    provider: song.provider,
    durationMs: song.duration || 0,
  };
}

/** file:///C:/xx/yy.flac → C://xx//yy.flac（汽水解密产物走文件源，不经过 asset 协议） */
function fileUrlToPath(raw: string): string {
  let p = raw.slice("file://".length);
  try {
    p = decodeURIComponent(p);
  } catch {
    // 保留原样
  }
  if (p.startsWith("/")) p = p.slice(1);
  return p.replace(/\//g, "\\");
}

export function coverProxyUrl(url: string, proxyPort: number): string {
  if (!url) return "";
  if (url.startsWith("data:") || url.startsWith("blob:")) return url;
  // asset 协议 URL（convertFileSrc 生成的本地文件直链）仅在 WebView 内可访问，
  // 无法被后端代理解析，原样返回即可
  if (url.startsWith("http://asset.localhost/") || url.startsWith("https://asset.localhost/")) return url;
  if (!proxyPort) return url;
  return `http://127.0.0.1:${proxyPort}/cover?url=${encodeURIComponent(url)}`;
}

/// 后端 verify_local_covers 返回的单条封面修复结果
interface CoverRepairPayload {
  id: string;
  cover_path: string;
  cover_source: string;
}

/**
 * 封面缓存自愈：把持有封面路径的本地歌曲交给后端校验，
 * 缓存文件已被清理（清除缓存/存储感知/磁盘清理工具）的歌曲从音频重新提取封面。
 * 启动后后台执行，不阻塞歌库加载；缓存完好时后端返回空数组，无任何写入。
 */
async function repairLocalCovers(
  set: (partial: (state: unknown) => unknown) => void,
  get: () => { localSongs: Song[] }
): Promise<void> {
  try {
    const candidates = get().localSongs.filter((song) => song._localCoverPath);
    if (candidates.length === 0) return;
    const repairs = await invoke<CoverRepairPayload[]>("verify_local_covers", {
      songs: candidates.map((song) => ({
        id: song.id,
        path: song._localPath ?? "",
        cover_path: song._localCoverPath ?? "",
      })),
    });
    if (repairs.length === 0) return;

    // 回填修复结果：重提取成功换新路径，彻底失败（音频也没了等）则清掉失效路径
    const repaired = new Map(repairs.map((r) => [r.id, r]));
    set((state) => {
      const st = state as { localSongs: Song[] };
      return {
        localSongs: st.localSongs.map((song) => {
          const fix = repaired.get(song.id);
          if (!fix) return song;
          return {
            ...song,
            cover: fix.cover_path ? convertFileSrc(fix.cover_path) : "",
            _localCoverPath: fix.cover_path || undefined,
          };
        }),
      };
    });

    // 持久化修复结果
    const s = await getStore();
    await s.set("localSongs", get().localSongs.map(serializeLocalSong));
    await s.save();
    console.info(
      `[Music] 封面自愈：修复 ${repairs.filter((r) => r.cover_path).length} 首`
    );
  } catch (e) {
    console.warn("[Music] 封面自愈失败:", e);
  }
}

// ── 内部播放器 SMTC（系统媒体传输控制）推送 ──────────────────────────
// 把当前播放状态推给后端注册的「新境盒」媒体会话，供音量浮层/锁屏显示、
// 系统媒体键（播放/暂停/上一曲/下一曲）与浮层拖动进度控制内部播放器。
let lastSmtcPush = 0;
let smtcCleared = true;

// SMTC 控制事件去重：物理媒体键同时触发「低层键盘钩子」和 SMTC ButtonPressed
// 两条链路，毫秒级内对同一动作各 emit 一次；窗口期内忽略相同动作的重复事件。
let lastSmtcAction: string | null = null;
let lastSmtcActionTime = 0;
function shouldHandleSmtc(action: string): boolean {
  if (action === "seek") return true; // seek 来自浮层拖动，不会重复
  const now = Date.now();
  if (action === lastSmtcAction && now - lastSmtcActionTime < 150) return false;
  lastSmtcAction = action;
  lastSmtcActionTime = now;
  return true;
}

/**
 * 计算 SMTC 封面来源，交给后端下载（后端 reqwest 带防盗链 Referer，无 CORS 限制）：
 * - data URI：后端直接解码
 * - 本地歌曲：传封面缓存文件绝对路径（file:// 前缀，后端读文件）
 * - 在线歌曲：传原始封面 URL，后端带 Referer 下载（绕过防盗链）；网易云封面追加
 *   ?param=1024y1024 尺寸参数让 CDN 直接返回缩图（高清原图可达 5MB+，SMTC 只需 ~1024px）
 */
function smtcCoverSource(song: Song): string {
  if (!song.cover) return "";
  if (song.cover.startsWith("data:")) return song.cover;
  if (song._localCoverPath) return `file://${song._localCoverPath}`;
  if (/music\.126\.net\//.test(song.cover) && !song.cover.includes("?")) {
    return `${song.cover}?param=1024y1024`;
  }
  return song.cover;
}

/**
 * 推送一次 SMTC 状态。
 * force=true 忽略 1s 节流（元数据/播放状态变化时使用）；无歌时调 smtc_clear 让会话从浮层消失。
 */
async function pushSmtc(force = false) {
  const s = useMusicStore.getState();
  if (!s.currentSong || !s.audioRef) {
    if (!smtcCleared) {
      smtcCleared = true;
      invoke("smtc_clear").catch(() => {});
    }
    return;
  }
  smtcCleared = false;

  const now = Date.now();
  if (!force && now - lastSmtcPush < 1000) return; // 进度节流 1s
  lastSmtcPush = now;

  const posMs = Math.round((s.audioRef.currentTime || 0) * 1000);
  const durMs = Math.round((s.duration || s.audioRef.duration || s.currentSong.duration || 0) * 1000);
  const artist = s.currentSong.artist || s.currentSong.artists?.map((a) => a.name).join(" / ") || "";
  const payload: SmtcState = {
    title: s.currentSong.name,
    artist,
    album: s.currentSong.album || "",
    cover: smtcCoverSource(s.currentSong),
    playing: s.isPlaying,
    positionMs: posMs,
    durationMs: durMs,
    // 软件内歌词原文随状态顺路推给 Rust：手机远程端的歌词优先走这份精确数据
    lyricLrc: s.currentLyrics?.lyric || null,
  };
  invoke("smtc_update_state", { state: payload }).catch(() => {});
}

// 播放队列上限：防止内存无限增长
const MAX_PLAY_QUEUE = 2000;

let playSongSeq = 0;

// seek 会重建输出流（~30ms），拖动进度条时不能每个事件都发一次
let seekTimer: ReturnType<typeof setTimeout> | null = null;

// ── 音量持久化防抖 ──
// 拖动音量条时每次 input 都会触发 setVolume，直接 set+save 等于每帧写一次盘；
// 这里只延迟落盘，界面与 audio 音量仍然实时生效。
const VOLUME_PERSIST_DEBOUNCE_MS = 200;
let volumePersistTimer: ReturnType<typeof setTimeout> | null = null;

function persistVolume(level: number) {
  if (volumePersistTimer) clearTimeout(volumePersistTimer);
  volumePersistTimer = setTimeout(() => {
    volumePersistTimer = null;
    getStore().then((s) => s.set("volume", level).then(() => s.save()));
  }, VOLUME_PERSIST_DEBOUNCE_MS);
}

// 播放历史上限：防止长期运行内存无限增长
const MAX_PLAY_HISTORY = 100;

// 最后一次真正成功播放的歌曲（模块级）：无版权跳过的中间曲不会更新此值，
// 确保历史栈记录的是用户实际听过的播放顺序
let lastPlayedSong: Song | null = null;

/** 播放成功后记录历史：把上一次实际播放的歌入栈；历史回溯与同曲重播不入栈 */
function recordPlayHistory(newSong: Song, fromHistory: boolean) {
  const prev = lastPlayedSong;
  lastPlayedSong = newSong;
  // 持久化时间线独立记账：「上一首」回溯也算一次播放，所以必须在下方 early return 之前
  appendPersistedHistory(newSong);
  if (fromHistory || !prev || prev.id === newSong.id) return;
  useMusicStore.setState((st) => {
    const next = [...st.playHistory, prev];
    return next.length > MAX_PLAY_HISTORY
      ? { playHistory: next.slice(next.length - MAX_PLAY_HISTORY) }
      : { playHistory: next };
  });
}

export const useMusicStore = create<MusicState>((set, get) => ({
  currentSong: null,
  isPlaying: false,
  currentTime: 0,
  duration: 0,
  volume: 0.7,
  prevVolume: 0.7,
  playMode: "list",
  playQueue: [],
  currentIndex: -1,
  heartbeatQueue: [],
  heartbeatLoading: false,
  heartbeatPlayedIds: new Set(),
  playHistory: [],
  playHistoryList: [],
  queuePanelOpen: false,

  localSongs: [],
  importingLocal: false,

  loginInfo: null,
  loginInfos: { netease: null, kugou: null, kugou_concept: null, qqmusic: null, migu: null, qishui: null },
  playbackSource: "netease",
  searchProvider: "netease",

  qishuiFeedSession: null,

  externalTrack: null,
  externalPlaying: false,
  externalPositionMs: 0,
  externalDurationMs: 0,

  searchResults: [],
  userPlaylists: [],
  userPlaylistsError: "",
  leftPlaylistTracks: [],
  leftPlaylistMeta: null,
  rightPlaylistTracks: [],
  rightPlaylistMeta: null,
  leftPlaylistTotalTrackIds: [],
  rightPlaylistTotalTrackIds: [],
  leftPlaylistLoadingMore: false,
  leftPlaylistLoadingAll: false,
  rightPlaylistLoadingMore: false,
  likedSongIds: new Set(),
  currentLyrics: null,
  currentLyricsSongId: null,
  recommendations: [],
  recommendSongs: [],
  dailyRecommendPlaylists: [],

  artistSearchResults: [],
  artistSongs: [],
  selectedArtist: null,
  searchingArtists: false,
  loadingArtistSongs: false,
  artistDetail: null,
  artistAlbums: [],
  artistMvs: [],
  albumDetailSongs: [],
  albumDetailMeta: null,
  loadingArtistDetail: false,
  loadingArtistAlbums: false,
  loadingArtistMvs: false,
  loadingAlbumDetail: false,

  playlistSearchResults: [],
  searchingPlaylists: false,

  officialCharts: [],

  playbackQuality: "hires",
  currentQuality: "",
  currentBitrate: 0,
  lyricsFontSize: 18,
  lyricsHighlightColor: "#fff0b8",
  vinylColorMode: "auto",
  vinylCustomColor: "#E8B04B",
  expandedStyle: "modern",
  musicToast: null,
  dynamicEnabled: false,
  coverFilmEffect: false,
  mediaKeysEnabled: true,
  proxyPort: 0,

  qishuiQrOpen: false,
  qishuiQrUrl: "",
  qishuiQrKey: "",
  qishuiQrLoading: false,
  qishuiQrStatus: "",

  qishuiDeps: {
    checked: false,
    ready: false,
    nodeReady: false,
    bdmsReady: false,
    nodeSource: "",
    bdmsSource: "",
    downloading: false,
    progress: 0,
    error: "",
  },

  // 评论系统
  currentComments: null,
  loadingComments: false,
  sendingComment: false,
  commentError: "",

  desktopLyricsVisible: false,
  desktopLyricsFontSize: 36,
  desktopLyricsFontFamily: "",
  desktopLyricsHighlightColor: "#FFD700",
  desktopLyricsBaseColor: "rgba(255,255,255,0.35)",
  desktopLyricsLineCount: 2,
  desktopLyricsLocked: false,
  desktopLyricsShowTranslation: true,
  desktopLyricsHideUnlockBtn: false,

  searching: false,
  loadingPlaylists: false,
  loadingLeftTracks: false,
  loadingRightTracks: false,
  loadingLyrics: false,

  audioRef: null,

  // ── 本地导入歌曲 Actions ──
  loadLocalSongs: async () => {
    try {
      const s = await getStore();
      const stored = await s.get<Song[]>("localSongs");
      // 恢复封面：有缓存文件路径时用 asset 协议 URL，否则保留原 cover（兼容历史 data URI）
      const restored = (Array.isArray(stored) ? stored : []).map((song) =>
        song._localCoverPath
          ? { ...song, cover: convertFileSrc(song._localCoverPath) }
          : song
      );
      set({ localSongs: restored });
      // 后台自愈：封面缓存文件可能已被清理，失效时从音频重新提取（不阻塞启动）
      void repairLocalCovers(set, get);
    } catch {
      set({ localSongs: [] });
    }
  },

  importLocalSongs: async (paths) => {
    set({ importingLocal: true });
    try {
      const infos = await invoke<LocalSongInfoPayload[]>("import_local_music", { paths });
      return await mergeLocalSongInfos(infos, set, get);
    } catch (e) {
      console.error("Import local songs failed:", e);
      return { count: 0, noCoverCount: 0 };
    } finally {
      set({ importingLocal: false });
    }
  },

  importLocalFolder: async (folder) => {
    set({ importingLocal: true });
    try {
      const infos = await invoke<LocalSongInfoPayload[]>("import_local_music_folder", { folder });
      return await mergeLocalSongInfos(infos, set, get);
    } catch (e) {
      console.error("Import local music folder failed:", e);
      return { count: 0, noCoverCount: 0 };
    } finally {
      set({ importingLocal: false });
    }
  },

  setImportingLocal: (importing) => set({ importingLocal: importing }),

  removeLocalSong: async (id) => {
    const victim = get().localSongs.find((s) => s.id === id);
    set((state) => ({ localSongs: state.localSongs.filter((s) => s.id !== id) }));
    try {
      const s = await getStore();
      const list = get().localSongs.map(serializeLocalSong);
      await s.set("localSongs", list);
      await s.save();
      // 清理孤儿封面缓存：仅当没有其他歌曲共用同一封面文件（同目录歌曲会共享）
      const orphan = victim?._localCoverPath;
      if (orphan && !get().localSongs.some((song) => song._localCoverPath === orphan)) {
        await invoke("delete_cover_cache_files", { paths: [orphan] }).catch(() => {});
      }
    } catch (e) {
      console.error("Remove local song persist failed:", e);
    }
  },

  clearLocalSongs: async () => {
    // 清空前收集全部封面缓存路径（去重），清空后同步删除，避免缓存目录无限膨胀
    const coverPaths = Array.from(
      new Set(
        get()
          .localSongs.map((s) => s._localCoverPath)
          .filter(Boolean)
      )
    ) as string[];
    set({ localSongs: [] });
    try {
      const s = await getStore();
      await s.set("localSongs", []);
      await s.save();
      if (coverPaths.length > 0) {
        await invoke("delete_cover_cache_files", { paths: coverPaths }).catch(() => {});
      }
    } catch (e) {
      console.error("Clear local songs persist failed:", e);
    }
  },

  // ── 播放历史 Actions（跨平台持久化）──
  loadPlayHistoryList: async () => {
    try {
      const s = await getStore();
      const stored = await s.get<PlayHistoryEntry[]>("playHistoryList");
      const diskList = (Array.isArray(stored) ? stored : []).filter((e) => e?.song?.name && e.playedAt);
      const diskHeadAt = diskList[0]?.playedAt ?? 0;
      // 读盘是异步的（Store.load 要等 IPC）：期间可能又播了歌，内存里已是新列表。
      // 直接拿磁盘快照覆盖会把刚播的那条抹掉（表现为「在列表里播了不更新，重进页面才更新」），
      // 所以这里做并集：同平台同曲只留 playedAt 更新的一条（同时自愈旧重复数据），跨平台互不影响
      const merged = new Map<string, PlayHistoryEntry>();
      for (const e of [...diskList, ...get().playHistoryList]) {
        const key = `${e.song.provider}-${e.song.id}`;
        const prev = merged.get(key);
        if (prev && prev.playedAt >= e.playedAt) continue;
        // 本地歌曲封面：存的是缓存文件路径，重新转 asset 协议 URL（与 loadLocalSongs 一致）
        merged.set(
          key,
          e.song._localCoverPath
            ? { ...e, song: { ...e.song, cover: convertFileSrc(e.song._localCoverPath) } }
            : e
        );
      }
      const list = Array.from(merged.values())
        .sort((a, b) => b.playedAt - a.playedAt)
        .slice(0, MAX_PERSIST_HISTORY);
      set({ playHistoryList: list });
      // 内存里有比磁盘更新的记录（上面的竞态）：回写一次，避免下次启动又读到旧快照
      const memHeadAt = list[0]?.playedAt ?? 0;
      if (memHeadAt > diskHeadAt) schedulePersistHistory();
    } catch {
      set({ playHistoryList: [] });
    }
  },

  removePlayHistoryEntry: (provider, id) => {
    set((state) => ({
      playHistoryList: state.playHistoryList.filter(
        (e) => !(e.song.provider === provider && e.song.id === id)
      ),
    }));
    schedulePersistHistory();
  },

  clearPlayHistoryList: async () => {
    // 只清记录，不动本地封面缓存文件：同一文件可能正被 localSongs 共享
    set({ playHistoryList: [] });
    flushPersistHistory();
  },

  init: async () => {
    // 加载本地导入的歌曲（不阻塞其余初始化）
    get().loadLocalSongs();
    // 加载持久化播放历史（不阻塞，完成后左侧「播放历史」直接可用）
    void get().loadPlayHistoryList();

    try {
      const port = await invoke<number>("cmd_get_proxy_port");
      set({ proxyPort: port });
    } catch {
      console.warn("Failed to get proxy port");
    }

    // 加载设置
    try {
      const store = await getStore();
      const vol = await store.get<number>("volume");
      const mode = await store.get<PlayMode>("playMode");
      const quality = await store.get<PlaybackQuality>("quality");
      const fontSize = await store.get<number>("lyricsFontSize");
      const highlightColor = await store.get<string>("lyricsHighlightColor");
      const dlFontSize = await store.get<number>("desktopLyricsFontSize");
      const dlHighlightColor = await store.get<string>("desktopLyricsHighlightColor");
      const dlBaseColor = await store.get<string>("desktopLyricsBaseColor");
      const dlLineCount = await store.get<1 | 2>("desktopLyricsLineCount");
      const dlLocked = await store.get<boolean>("desktopLyricsLocked");
      const dlFontFamily = await store.get<string>("desktopLyricsFontFamily");
      const dlShowTranslation = await store.get<boolean>("desktopLyricsShowTranslation");
      const dlHideUnlockBtn = await store.get<boolean>("desktopLyricsHideUnlockBtn");
      if (vol != null) set({ volume: vol, prevVolume: vol > 0 ? vol : 0.7 });
      if (mode) set({ playMode: mode });
      if (quality) set({ playbackQuality: quality });
      if (fontSize != null) set({ lyricsFontSize: fontSize });
      const expStyle = await store.get<string>("expandedStyle");
      if (highlightColor) set({ lyricsHighlightColor: highlightColor });
      const vinylMode = await store.get<"auto" | "custom">("vinylColorMode");
      const vinylColor = await store.get<string>("vinylCustomColor");
      if (vinylMode === "auto" || vinylMode === "custom") set({ vinylColorMode: vinylMode });
      if (vinylColor) set({ vinylCustomColor: vinylColor });
      // 恢复播放器样式（modern/glass/immersive/spectrum/vinyl 都需还原，否则切换后重启会退回默认 modern）
      if (expStyle === "modern" || expStyle === "glass" || expStyle === "immersive" || expStyle === "spectrum" || expStyle === "vinyl" || expStyle === "cover") set({ expandedStyle: expStyle });
      const dynamic = await store.get<boolean>("dynamicEnabled");
      if (dynamic) set({ dynamicEnabled: true });
      const filmEffect = await store.get<boolean>("coverFilmEffect");
      if (filmEffect) set({ coverFilmEffect: true });
      if (dlFontSize != null) set({ desktopLyricsFontSize: dlFontSize });
      if (dlFontFamily != null) set({ desktopLyricsFontFamily: dlFontFamily });
      if (dlHighlightColor) set({ desktopLyricsHighlightColor: dlHighlightColor });
      if (dlBaseColor) set({ desktopLyricsBaseColor: dlBaseColor });
      if (dlLineCount) set({ desktopLyricsLineCount: dlLineCount });
      if (dlShowTranslation != null) set({ desktopLyricsShowTranslation: dlShowTranslation });
      if (dlHideUnlockBtn != null) set({ desktopLyricsHideUnlockBtn: dlHideUnlockBtn });
      if (dlLocked != null) {
        // 锁定状态仅在当前会话有效，启动时始终重置为 false
        // 防止跨会话残留导致桌面歌词未开但解锁按钮仍在的问题
        if (dlLocked) {
          await store.set("desktopLyricsLocked", false);
          await store.save();
        }
      }

      // 确保内存状态与持久化一致
      set({ desktopLyricsLocked: false });
    } catch {
      // ignore
    }

    // 键盘媒体键控制开关（设置 → 高级 → 媒体键控制，存于 settings.json）
    try {
      const mediaKeys = await store.get<boolean>("nexbox_media_keys_enabled");
      if (mediaKeys != null) set({ mediaKeysEnabled: mediaKeys });
    } catch {
      // ignore
    }

    // 加载缓存的官方榜单（优先显示缓存；封面全空的旧缓存直接弃用，
    // 避免启动时闪现无封面榜单，等 loadOfficialCharts 拉到新数据）
    try {
      const s = await getStore();
      const cached = await s.get<Playlist[]>("officialCharts");
      if (cached && cached.length > 0 && cached.some((c) => c.cover)) {
        set({ officialCharts: cached });
      }
    } catch {}

    // 加载播放源 (重启后恢复上次使用的平台)
    try {
      const source = await invoke<MusicProvider>("music_get_playback_source");
      if (source) set({ playbackSource: source, searchProvider: source });
    } catch {}

    // 防止 React Strict Mode 双重调用导致重复注册
    if (listenersRegistered) {
      // 无论是否首次注册，确保绑定了页面卸载清理（唯一一次真实注册时绑定）
      bindUnloadCleanup();
      return;
    }
    listenersRegistered = true;
    bindUnloadCleanup();

    // 桌面歌词控制事件监听
    unlistenFns.push(
      await listen<{ action: string; value?: number }>("desktop-lyrics:control", (event) => {
        const { action, value } = event.payload;
        switch (action) {
          case "play-pause":
            get().togglePlay();
            break;
          case "prev":
            get().prevTrack();
            break;
          case "next":
            get().nextTrack();
            break;
          case "toggle-shuffle":
            get().togglePlayMode();
            break;
          case "volume":
            if (typeof value === "number") {
              get().setVolume(value);
            }
            break;
          case "lock":
            get().setDesktopLyricsLocked(true);
            break;
          case "unlock":
            get().setDesktopLyricsLocked(false);
            break;
          case "close":
            get().setDesktopLyricsVisible(false);
            break;
        }
      })
    );

    // 全局音乐控制热键事件监听（上一曲/下一曲/播放暂停）
    unlistenFns.push(
      await listen<{ action: string }>("music-hotkey", (event) => {
        const { action } = event.payload;
        switch (action) {
          case "play-pause":
            get().togglePlay();
            break;
          case "prev":
            get().prevTrack();
            break;
          case "next":
            get().nextTrack();
            break;
        }
      })
    );

    // 系统媒体键 / 音量浮层控制事件（后端 SMTC 转发）→ 控制内部播放器
    // 注意：物理媒体键会同时触发「低层键盘钩子」与系统的 SMTC ButtonPressed 两条链路，
    // 毫秒级内会对同一动作各 emit 一次；这里在窗口期内忽略相同动作的重复事件，避免按一次跳两首/切换两次。
    unlistenFns.push(
      await listen<{ action: string; positionMs?: number }>("smtc:control", (event) => {
        const { action, positionMs } = event.payload;
        if (!shouldHandleSmtc(action)) return;
        // 设置 → 高级 → 键盘媒体键控制 关闭时不响应任何系统媒体控制事件
        if (!get().mediaKeysEnabled) return;
        switch (action) {
          case "play-pause":
            get().togglePlay();
            break;
          case "prev":
            get().prevTrack();
            break;
          case "next":
            get().nextTrack();
            break;
          case "stop":
            get().audioRef?.pause();
            // 直接暂停不经过缓出，需立即推送桌面歌词暂停态，否则副窗口会持续插值漂移
            if (get().desktopLyricsVisible) {
              emit("desktop-lyrics:state", { isPlaying: false, playMode: get().playMode, volume: get().volume });
            }
            break;
          case "seek":
            if (typeof positionMs === "number") {
              get().seekTo(positionMs / 1000);
            }
            break;
        }
      })
    );

    // 手机远程控制（远程接入网关下发）→ 控制软件内播放器。
    // 刻意不复用 smtc:control：那条被 mediaKeysEnabled 门禁 + shouldHandleSmtc 去重挡住，
    // 手机指令不受「键盘媒体键控制」开关影响，也不该被 150ms 去重窗口吞掉。
    unlistenFns.push(
      await listen<{ action: string; positionMs?: number }>("remote-music:control", (event) => {
        // 只有真正持有播放器的窗口才响应（其它窗口的 store 只是镜像快照，没有 audioRef）
        if (!get().audioRef) return;
        const { action, positionMs } = event.payload;
        switch (action) {
          case "play-pause":
            get().togglePlay();
            break;
          case "prev":
            get().prevTrack();
            break;
          case "next":
            get().nextTrack();
            break;
          case "seek":
            if (typeof positionMs === "number") {
              get().seekTo(positionMs / 1000);
            }
            break;
        }
      })
    );

    // 外部客户端播放状态监听已移至 DynamicIslandHost（全局常驻组件）注册，
    // 避免仅在音乐页打开时才生效导致灵动岛不显示。

    // 桌面歌词窗口就绪后请求数据
    // 解决窗口首次打开时 emit 早于 listen 注册的时序问题
    unlistenFns.push(
      await listen("desktop-lyrics:request-data", () => {
        setTimeout(() => {
          get().emitDesktopLyricsData();
          get().emitDesktopLyricsSettings();
          emit("desktop-lyrics:state", {
            isPlaying: get().isPlaying,
            playMode: get().playMode,
            volume: get().volume,
          });
        }, 50);
      })
    );

    // 监听解锁按钮显示/隐藏热键事件（Rust 端触发，切换 hideUnlockBtn 开关）
    unlistenFns.push(
      await listen("lyrics:toggle-hide-unlock-btn", () => {
        get().toggleDesktopLyricsHideUnlockBtn();
      })
    );

    // 监听网易云登录成功事件
    unlistenFns.push(
      await listen<LoginInfo>("netease-login-success", async (event) => {
        console.log("[Music] Netease login success", event.payload);
        const info = event.payload;
        if (info && info.logged_in) {
          // 如果当前播放源未登录, 自动切换到网易云
          set((s) => ({
            playbackSource: "netease",
            loginInfo: info,
            loginInfos: { ...s.loginInfos, netease: info },
          }));
          try { await invoke("music_switch_provider", { provider: "netease" }); } catch {}
          get().loadUserPlaylists();
          get().loadLikedList();
          get().loadOfficialCharts();
          get().loadRecommendations();
        }
      })
    );

    // 监听酷狗登录成功事件
    unlistenFns.push(
      await listen<LoginInfo>("kugou-login-success", async (event) => {
        console.log("[Music] Kugou login success", event.payload);
        const info = event.payload;
        if (info && info.logged_in) {
          // 如果当前播放源未登录, 自动切换到酷狗
          set((s) => ({
            playbackSource: "kugou",
            loginInfo: info,
            loginInfos: { ...s.loginInfos, kugou: info },
          }));
          try { await invoke("music_switch_provider", { provider: "kugou" }); } catch {}
          // 加载歌单等数据
          get().loadUserPlaylists();
          get().loadLikedList();
          get().loadRecommendations();
          get().loadOfficialCharts();
        }
      })
    );

    // 监听登录失败事件
    unlistenFns.push(
      await listen<string>("netease-login-failed", (event) => {
        console.error("[Music] Netease login failed:", event.payload);
      })
    );
    unlistenFns.push(
      await listen<string>("kugou-login-failed", (event) => {
        console.error("[Music] Kugou login failed:", event.payload);
      })
    );

    // 监听酷狗概念版登录成功事件
    unlistenFns.push(
      await listen<LoginInfo>("kugou-concept-login-success", async (event) => {
        console.log("[Music] Kugou concept login success", event.payload);
        get().applyKugouConceptLogin(event.payload);
      })
    );

    // 监听 QQ 音乐登录成功事件
    unlistenFns.push(
      await listen<LoginInfo>("qqmusic-login-success", async (event) => {
        console.log("[Music] QQ music login success", event.payload);
        const info = event.payload;
        if (info && info.logged_in) {
          set((s) => ({
            playbackSource: "qqmusic",
            loginInfo: info,
            loginInfos: { ...s.loginInfos, qqmusic: info },
          }));
          try { await invoke("music_switch_provider", { provider: "qqmusic" }); } catch {}
          get().loadUserPlaylists();
          get().loadLikedList();
          get().loadOfficialCharts();
        }
      })
    );
    unlistenFns.push(
      await listen<string>("qqmusic-login-failed", (event) => {
        console.error("[Music] QQ music login failed:", event.payload);
      })
    );

    // 监听咪咕登录成功事件
    unlistenFns.push(
      await listen<LoginInfo>("migu-login-success", async (event) => {
        console.log("[Music] Migu login success", event.payload);
        const info = event.payload;
        if (info && info.logged_in) {
          set((s) => ({
            playbackSource: "migu",
            loginInfo: info,
            loginInfos: { ...s.loginInfos, migu: info },
          }));
          try { await invoke("music_switch_provider", { provider: "migu" }); } catch {}
          get().loadUserPlaylists();
          get().loadOfficialCharts();
        }
      })
    );
    unlistenFns.push(
      await listen<string>("migu-login-failed", (event) => {
        console.error("[Music] Migu login failed:", event.payload);
      })
    );

    // 监听汽水音乐登录成功事件
    unlistenFns.push(
      await listen<LoginInfo>("qishui-login-success", async (event) => {
        console.log("[Music] Qishui login success", event.payload);
        const info = event.payload;
        if (info && info.logged_in) {
          set((s) => ({
            playbackSource: "qishui",
            loginInfo: info,
            loginInfos: { ...s.loginInfos, qishui: info },
          }));
          try { await invoke("music_switch_provider", { provider: "qishui" }); } catch {}
          get().loadUserPlaylists();
          // 红心集合与其他平台登录回调对齐：不加载的话收藏列表/播放器红心全空
          get().loadLikedList();
          // 事件里的 info 可能只有 cookie 判定，再拉一次带个人信息的登录态
          void get().loginStatusFor("qishui");
          // 登录后探测签名依赖（缺失时前端提示手动下载 Node 包）
          void get().checkQishuiDeps(true);
        }
      })
    );
    unlistenFns.push(
      await listen<string>("qishui-login-failed", (event) => {
        console.error("[Music] Qishui login failed:", event.payload);
      })
    );

    // 加载所有平台登录状态
    await get().loadAllLoginStatuses();
    // 加载当前播放源的歌单
    if (get().loginInfo?.logged_in) {
      get().loadUserPlaylists();
      if (get().playbackSource === "netease") {
        await get().loadLikedList();
        get().loadOfficialCharts();
        get().loadRecommendations();
      } else if (isKugouProvider(get().playbackSource)) {
        await get().loadLikedList();
        get().loadOfficialCharts();
        get().loadRecommendations();
      } else if (get().playbackSource === "qqmusic") {
        await get().loadLikedList();
        get().loadOfficialCharts();
      } else if (get().playbackSource === "migu") {
        get().loadOfficialCharts();
        get().loadRecommendations();
      } else if (get().playbackSource === "qishui") {
        // 汽水：红心集合此前漏加载，导致收藏列表进入时全部无红心，
        // 直到手动点亮一首触发 toggleLike 内的回读才补齐
        await get().loadLikedList();
      }
    }
  },

  setAudioRef: (audio) => {
    if (smtcBoundAudio === audio) {
      set({ audioRef: audio });
      return;
    }
    // 若已有绑定元素且被替换，先解绑旧元素监听，避免监听残留
    unbindSmtcHandlers(smtcBoundAudio);
    smtcBoundAudio = audio;
    if (audio) {
      // 绑定 SMTC 推送与播放状态同步：无论音频被前端/系统媒体键/外部路径暂停或恢复，
      // isPlaying 都跟随 <audio> 真实状态，保证灵动岛/播放器按钮图标始终同步。
      bindSmtcHandlers(audio);
    }
    set({ audioRef: audio });
  },

  search: async (keywords) => {
    if (!keywords.trim()) return;
    set({ searching: true });
    try {
      const provider = get().searchProvider;
      const cmd = isKugouProvider(provider) ? "kugou_search"
        : provider === "qqmusic" ? "qq_search"
        : provider === "migu" ? "migu_search"
        : provider === "qishui" ? "qishui_search"
        : "music_search";
      const rawResults = await invoke<Song[]>(cmd, {
        keywords,
        limit: 30,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      const results = provider === "kugou_concept"
        ? rawResults.map((s) => ({ ...s, provider: "kugou_concept" as MusicProvider }))
        : rawResults;
      // 仅当仍处于同一搜索平台时应用结果，避免切换平台后旧结果覆盖新结果
      if (get().searchProvider !== provider) return;
      set({ searchResults: results });
    } catch (e) {
      console.error("Search failed:", e);
    } finally {
      set({ searching: false });
    }
  },

  searchArtists: async (keywords) => {
    if (!keywords.trim()) return;
    set({ searchingArtists: true, artistSearchResults: [], selectedArtist: null, artistSongs: [] });
    try {
            const provider = get().searchProvider;
      if (provider === "qishui") {
        // 汽水歌手搜索：/luna/pc/search/artist
        const results = await invoke<Artist[]>("qishui_search_artists", { keywords, limit: 30 });
        // 仅当仍处于同一搜索平台时应用结果，避免切换平台后旧结果覆盖新结果
        if (get().searchProvider !== provider) return;
        // 回填搜索来源，供点击歌手后按来源加载歌曲
        set({ artistSearchResults: results.map((a) => ({ ...a, provider })) });
        return;
      }
      if (provider === "migu") {
        // 咪咕歌手搜索 (search_all.do singerResultData，无头像)
        const results = await invoke<Artist[]>("migu_artist_search", { keywords, limit: 30 });
        // 仅当仍处于同一搜索平台时应用结果，避免切换平台后旧结果覆盖新结果
        if (get().searchProvider !== provider) return;
        // 回填搜索来源，供点击歌手后按来源加载歌曲
        set({ artistSearchResults: results.map((a) => ({ ...a, provider })) });
        return;
      }
      const cmd = isKugouProvider(provider) ? "kugou_artist_search"
        : provider === "qqmusic" ? "qq_artist_search"
        : "music_artist_search";
      const results = await invoke<Artist[]>(cmd, {
        keywords,
        limit: 30,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      // 仅当仍处于同一搜索平台时应用结果，避免切换平台后旧结果覆盖新结果
      if (get().searchProvider !== provider) return;
      // 回填搜索来源，供点击歌手后按来源加载歌曲
      set({ artistSearchResults: results.map((a) => ({ ...a, provider })) });
    } catch (e) {
      console.error("Artist search failed:", e);
      set({ artistSearchResults: [] });
    } finally {
      set({ searchingArtists: false });
    }
  },

  loadArtistSongs: async (artistId, offset = 0) => {
    set({ loadingArtistSongs: true });
    try {
      // 优先按歌手来源加载，跨平台搜索时保证点击歌手歌曲来自同一平台
      const provider = (get().selectedArtist?.provider as MusicProvider) || get().searchProvider;
      if (provider === "qishui") {
        // 汽水没有「歌手名下歌曲」接口（/luna/pc/artist/* 实测全部 404），
        // 与咪咕一样退化成按歌手名搜索再过滤，只做第一页
        if (offset > 0) return;
        const name = get().selectedArtist?.name || "";
        if (!name) return;
        const songs = await invoke<Song[]>("qishui_search", { keywords: name, limit: 50 });
        const key = name.toLowerCase();
        const mine = songs.filter((s) => (s.artist || "").toLowerCase().includes(key) || s.name.toLowerCase().includes(key));
        set({ artistSongs: mine });
        return;
      }
      if (provider === "migu") {
        // 咪咕歌手歌曲接口已失效：按歌手名搜索并精确匹配过滤
        const name = get().selectedArtist?.name || "";
        const songs = await invoke<Song[]>("migu_artist_songs", { artistName: name, limit: 50, offset });
        set((state) => ({
          artistSongs: offset === 0 ? songs : [...state.artistSongs, ...songs],
        }));
        return;
      }
      const cmd = isKugouProvider(provider) ? "kugou_artist_songs"
        : provider === "qqmusic" ? "qq_artist_songs"
        : "music_artist_songs";
      const songs = await invoke<Song[]>(cmd, {
        artistId,
        limit: 50,
        offset,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      const mappedSongs = provider === "kugou_concept"
        ? songs.map((s) => ({ ...s, provider: "kugou_concept" as MusicProvider }))
        : songs;
      set((state) => ({
        artistSongs: offset === 0 ? mappedSongs : [...state.artistSongs, ...mappedSongs],
      }));
    } catch (e) {
      console.error("Load artist songs failed:", e);
    } finally {
      set({ loadingArtistSongs: false });
    }
  },

  loadArtistDetail: async (artistId) => {
    set({ loadingArtistDetail: true });
    try {
      const detail = await invoke<ArtistDetail>("music_artist_detail", { artistId });
      set({ artistDetail: detail });
    } catch (e) {
      console.error("Load artist detail failed:", e);
      set({ artistDetail: null });
    } finally {
      set({ loadingArtistDetail: false });
    }
  },

  loadArtistAlbums: async (artistId, offset = 0) => {
    set({ loadingArtistAlbums: true });
    try {
      const albums = await invoke<Album[]>("music_artist_albums", { artistId, limit: 50, offset });
      set((state) => ({ artistAlbums: offset === 0 ? albums : [...state.artistAlbums, ...albums] }));
    } catch (e) {
      console.error("Load artist albums failed:", e);
      set({ artistAlbums: [] });
    } finally {
      set({ loadingArtistAlbums: false });
    }
  },

  loadArtistMvs: async (artistId, offset = 0) => {
    set({ loadingArtistMvs: true });
    try {
      const mvs = await invoke<Mv[]>("music_artist_mvs", { artistId, limit: 50, offset });
      set((state) => ({ artistMvs: offset === 0 ? mvs : [...state.artistMvs, ...mvs] }));
    } catch (e) {
      console.error("Load artist mvs failed:", e);
      set({ artistMvs: [] });
    } finally {
      set({ loadingArtistMvs: false });
    }
  },

  loadAlbumDetail: async (albumId) => {
    set({ loadingAlbumDetail: true });
    try {
      const [meta, songs] = await invoke<[Album, Song[]]>("music_album_detail", { albumId });
      set({ albumDetailMeta: meta, albumDetailSongs: songs });
    } catch (e) {
      console.error("Load album detail failed:", e);
      set({ albumDetailMeta: null, albumDetailSongs: [] });
    } finally {
      set({ loadingAlbumDetail: false });
    }
  },

  clearArtistState: () => {
    set({
      artistSearchResults: [],
      artistSongs: [],
      selectedArtist: null,
      artistDetail: null,
      artistAlbums: [],
      artistMvs: [],
      albumDetailSongs: [],
      albumDetailMeta: null,
    });
  },

  searchPlaylists: async (keywords) => {
    if (!keywords.trim()) return;
    set({ searchingPlaylists: true, playlistSearchResults: [] });
    try {
            const provider = get().searchProvider;
      if (provider === "qishui") {
        // 汽水歌单搜索：/luna/pc/search/playlist
        const results = await invoke<Playlist[]>("qishui_search_playlists", { keywords, limit: 30 });
        // 仅当仍处于同一搜索平台时应用结果，避免切换平台后旧结果覆盖新结果
        if (get().searchProvider !== provider) return;
        // 同步已收藏状态（汽水的 userPlaylists 已含收藏歌单）
        const subscribedIds = new Set(get().userPlaylists.filter((pl) => pl.subscribed).map((pl) => pl.id));
        set({
          playlistSearchResults: results.map((pl) =>
            ({ ...pl, subscribed: subscribedIds.has(pl.id) })
          ),
        });
        return;
      }
      const cmd = isKugouProvider(provider) ? "kugou_playlist_search"
        : provider === "qqmusic" ? "qq_playlist_search"
        : provider === "migu" ? "migu_playlist_search"
        : "music_playlist_search";
      const rawPlaylists = await invoke<Playlist[]>(cmd, {
        keywords,
        limit: 30,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      const results = provider === "kugou_concept"
        ? rawPlaylists.map((pl) => ({ ...pl, provider: "kugou_concept" as MusicProvider }))
        : rawPlaylists;
      // 仅当仍处于同一搜索平台时应用结果，避免切换平台后旧结果覆盖新结果
      if (get().searchProvider !== provider) return;
      // 同步已收藏状态
      const subscribedIds = new Set(get().userPlaylists.filter((pl) => pl.subscribed).map((pl) => pl.id));
      set({
        playlistSearchResults: results.map((pl) =>
          ({ ...pl, subscribed: subscribedIds.has(pl.id) })
        ),
      });
    } catch (e) {
      console.error("Playlist search failed:", e);
      set({ playlistSearchResults: [] });
    } finally {
      set({ searchingPlaylists: false });
    }
  },

  playSong: async (song, queue, opts) => {
    const state = get();
    const audio = state.audioRef;
    if (!audio) return;

    // 立即让引擎渐隐停止旧歌：取址期间不能让旧歌继续出声/推进进度，
    // 否则界面已是新歌但声音和进度条还停在上一首。引擎侧会做短渐隐避免硬切爆音。
    // 序列号仍立即递增，使任何正在飞行中的 playSong 调用被忽略。
    const mySeq = ++playSongSeq;
    playSongInFlight = true;
    if (autoSkipTimer) {
      clearTimeout(autoSkipTimer);
      autoSkipTimer = null;
    }
    const settle = () => {
      if (mySeq === playSongSeq) playSongInFlight = false;
    };
    // 有预取（进行中或已完成）：不提前停旧歌，直接下发新歌，由引擎在解码就绪后做
    // 旧出新入的交叉淡化，期间旧曲进度事件由 facade.expectTrack 屏蔽；
    // 没有预取时先渐隐停掉旧歌，避免取址/加载期间旧声音和进度一直滞留。
    const preEntry = getPrefetchEntry(song, state.playbackQuality);
    if (!preEntry) {
      void invoke("music_stop").catch(() => {});
    }
    // 登记目标曲目：旧曲在途的 progress/state 事件会被丢弃，进度条立即归零
    (audio as unknown as { expectTrack?: (id: string) => void }).expectTrack?.(song.id);
    // 进度归零：否则新歌首帧事件到达前 audio.currentTime 还是上一首的位置，
    // 失败自愈时会拿错位置去续播
    audio.currentTime = 0;

    // 设置播放队列
    if (queue) {
      const idx = queue.findIndex((s) => s.id === song.id);
      set({ playQueue: queue, currentIndex: idx >= 0 ? idx : 0 });
    } else {
      // 手动切歌/上下首：在已有队列中找到对应位置
      const idx = state.playQueue.findIndex((s) => s.id === song.id);
      if (idx >= 0) set({ currentIndex: idx });
    }

    // 参考 Mineradio: 在 URL 获取之前就 dispatch 歌词加载（与 URL 获取并行）
    // 不立即清空 currentLyrics，保留旧歌词避免闪烁，新歌词加载完成后自动替换
    // 用户手动点击时重置跳过计数
    if (!isAutoSkipping) {
      unplayableSkipCount = 0;
    }
    set({ currentSong: song, currentTime: 0, duration: 0, isPlaying: false });
    get().loadLyricsForSong(song);
    // 心动模式：仅对"我喜欢"歌单生效。
    // 用户手动播放（传入 queue）且队列非"我喜欢"歌单时自动降级为随机播放；
    // 心动模式自动续播（不传 queue）不触发降级，保证相似歌曲连续播放
    if (get().playMode === "heartbeat") {
      if (queue && queue.length > 0 && !queue.every((s) => get().likedSongIds.has(s.id))) {
        // 非"我喜欢"歌单：降级为随机播放（保留已播放记录，重新回到心动时不重复）
        set({ playMode: "shuffle", heartbeatQueue: [] });
        getStore().then((s) => s.set("playMode", "shuffle").then(() => s.save()));
        if (get().desktopLyricsVisible) {
          emit("desktop-lyrics:state", { isPlaying: get().isPlaying, playMode: "shuffle", volume: get().volume });
        }
      } else if (song.provider === "netease") {
        // 记录已播放，用于去重（带上限，防止长期挂机集合无限增长）
        set((st) => {
          const next = new Set(st.heartbeatPlayedIds);
          next.add(song.id);
          if (next.size > 2000) {
            return { heartbeatPlayedIds: new Set([song.id]) };
          }
          return { heartbeatPlayedIds: next };
        });
        // 以当前播放歌曲为基准预拉相似歌曲，保证连续播放
        get().loadHeartbeatSongs(song);
      }
    }

    try {
      // ── 本地歌曲：Rust 原生播放 ──
      if (song.provider === "local") {
        const localPath = song._localPath || song.hash;
        if (!localPath) {
          void invoke("music_stop").catch(() => {});
          set({ isPlaying: false });
          return;
        }
        if (mySeq !== playSongSeq) return;
        try {
          // 引擎音量独立于 store，开播前对齐
          await invoke("music_set_volume", { level: state.volume }).catch(() => {});
          await invoke("music_play_file", { path: localPath, meta: songMeta(song) });
          if (mySeq !== playSongSeq) return;
          set({ isPlaying: true, currentQuality: "本地", currentBitrate: 0 });
          recordPlayHistory(song, !!opts?.fromHistory);
          scheduleNextPrefetch();
        } catch (err) {
          console.error("Rust playback failed:", err);
          set({
            isPlaying: false,
            musicToast: {
              type: "warning",
              message: "无法播放该本地音频文件，请检查格式是否受支持",
            },
          });
        }
        return;
      }

      // 根据歌曲 provider 取播放地址。
      // 汽水暂存的预取路径可能因后续清理失效：已落盘完成的结果不缓存，走 Rust 端校验
      // （Rust 会复用仍在流式解密的进程 / 命中完整缓存，避免重复解密）；预取进行中则直接等待它。
      let result: SongUrlResult;
      if (song.provider === "qishui") {
        if (preEntry && !preEntry.result) {
          try {
            result = await preEntry.promise;
          } catch {
            result = await fetchSongSource(song, state.playbackQuality);
          }
        } else {
          result = await fetchSongSource(song, state.playbackQuality);
        }
      } else {
        result = await fetchSongSourceCached(song, state.playbackQuality);
      }

      // 检查是否有更新的 playSong 调用覆盖了本次请求
      if (mySeq !== playSongSeq) return;

      if (!result.playable || !result.url) {
        console.warn("Cannot play:", result.message);
        // 取址失败时旧歌仍在后台播放（见开头说明），这里补一次停止，避免界面已切到
        // 新歌却还响着上一首
        void invoke("music_stop").catch(() => {});
        set({ isPlaying: false });

        // 检查是否因版权/会员限制无法播放，自动跳过
        if (unplayableSkipCount < 10) {
          unplayableSkipCount++;
          isAutoSkipping = true;
          // 判断是否版权相关
          const msg = result.message || "";
          const isCopyright = msg.includes("版权") || msg.includes("会员") || msg.includes("copyright") || result.reason === "QQ_URL_UNAVAILABLE";
          set({
            musicToast: {
              type: "warning",
              message: isCopyright ? "无版权" : (result.message || "无法播放"),
            },
          });
          // 延迟跳转，让 toast 可见；切歌/再次播放时该定时器在 playSong 开头失效，
          // 且这里再校一次序列号，避免把用户刚切到的新歌再跳掉
          autoSkipTimer = setTimeout(() => {
            autoSkipTimer = null;
            if (mySeq !== playSongSeq) return;
            if (get().playQueue.length > 1) {
              get().nextTrack();
            }
          }, 800);
        } else {
          // 连续跳过太多，停下
          isAutoSkipping = false;
          unplayableSkipCount = 0;
          set({
            musicToast: {
              type: "warning",
              message: "当前队列中多首歌曲无法播放，已停止自动切换",
            },
          });
        }
        return;
      }

      if (result.trial) {
        set({ musicToast: { type: "warning", message: result.message || "该歌曲仅支持试听片段" } });
      }

      // 汽水解密产物落在本地临时目录，直接走文件源；其余走代理 URL 流式播放
      if (result.url.startsWith("file://")) {
        await invoke("music_play_file", {
          path: fileUrlToPath(result.url),
          meta: songMeta(song),
        });
      } else {
        const audioUrl = await getProxyAudioUrl(result.url, state.proxyPort);
        if (mySeq !== playSongSeq) return;
        await invoke("music_play_url", { url: audioUrl, meta: songMeta(song) });
      }

      if (mySeq !== playSongSeq) return;

      set({ isPlaying: true, proxyPort: state.proxyPort || get().proxyPort, currentQuality: qualityLabel(result.quality), currentBitrate: result.br });
      pushSmtc(true);
      recordPlayHistory(song, !!opts?.fromHistory);
      scheduleNextPrefetch();
      // 推送桌面歌词状态
      // 歌词数据已由 loadLyricsForSong 并行加载完成后自动 emit，此处不再重复 emitDesktopLyricsData
      // 避免 loadLyricsForSong 未完成时推送旧歌词
      if (get().desktopLyricsVisible) {
        emit("desktop-lyrics:state", { isPlaying: true, playMode: get().playMode, volume: get().volume });
      }
      // 歌词已在 playSong 开始时并行加载，此处不再重复调用
    } catch (e) {
      if (mySeq !== playSongSeq) return;
      console.error("Play failed:", e);
      void invoke("music_stop").catch(() => {});
      notifyQishuiDepsMissing(e);
    } finally {
      settle();
    }
  },

  appendToQueue: (songs) => {
    if (songs.length === 0) return 0;
    const state = get();
    const remaining = MAX_PLAY_QUEUE - state.playQueue.length;
    if (remaining <= 0) return 0;
    // 按 provider+id 去重（同一首歌可能来自不同平台，允许共存）
    const queueIds = new Set(state.playQueue.map((q) => `${q.provider}-${q.id}`));
    const unique = songs.filter((s) => !queueIds.has(`${s.provider}-${s.id}`));
    if (unique.length === 0) return 0;
    const toAdd = unique.slice(0, remaining);
    set({ playQueue: [...state.playQueue, ...toAdd] });
    return toAdd.length;
  },

  removeFromQueue: (index) => {
    const state = get();
    const queue = state.playQueue;
    if (index < 0 || index >= queue.length) return;
    const newQueue = queue.filter((_, i) => i !== index);
    if (index < state.currentIndex) {
      set({ playQueue: newQueue, currentIndex: state.currentIndex - 1 });
      return;
    }
    if (index > state.currentIndex) {
      set({ playQueue: newQueue });
      return;
    }
    // 移除的是当前播放歌曲
    if (newQueue.length === 0) {
      // 队列清空：停止播放，保留 currentSong 供界面显示
      state.audioRef?.pause();
      set({ playQueue: [], currentIndex: 0, isPlaying: false });
      pushSmtc(true);
      return;
    }
    // 自动续播该位置的新歌（业界惯例）
    const nextIdx = Math.min(index, newQueue.length - 1);
    const nextSong = newQueue[nextIdx];
    set({ playQueue: newQueue, currentIndex: nextIdx });
    if (nextSong) void get().playSong(nextSong, newQueue);
  },

  reorderQueue: (from, to) => {
    const state = get();
    const len = state.playQueue.length;
    if (from === to || from < 0 || from >= len || to < 0 || to >= len) return;
    const queue = [...state.playQueue];
    const [moved] = queue.splice(from, 1);
    queue.splice(to, 0, moved);
    // currentIndex 跟随当前歌曲的位置变化
    let cur = state.currentIndex;
    if (from === cur) cur = to;
    else if (from < cur && to >= cur) cur -= 1;
    else if (from > cur && to <= cur) cur += 1;
    set({ playQueue: queue, currentIndex: cur });
  },

  clearQueue: () => {
    const state = get();
    // 保留当前播放歌曲：清空其余，不打断播放
    if (state.currentSong) {
      set({ playQueue: [state.currentSong], currentIndex: 0 });
      return;
    }
    state.audioRef?.pause();
    set({ playQueue: [], currentIndex: 0, isPlaying: false });
    pushSmtc(true);
  },

  setQueuePanelOpen: (open) => set({ queuePanelOpen: open }),

  togglePlay: async () => {
    const state = get();
    const { audioRef, currentSong } = state;
    if (!audioRef) return;
    // 按界面显示的状态表达意图（暂停/播放），不再让引擎自己 toggle：
    // 引擎状态与界面短暂不同步时（切歌取址中、事件还没回填），toggle 会反向执行，
    // 表现为按暂停却继续放、或按播放却把歌暂停。
    if (state.isPlaying) {
      // 乐观翻转图标；若引擎其实已经停了不会回发 pause 事件，也不会把界面卡在「播放中」
      set({ isPlaying: false });
      pushSmtc(true);
      // 引擎可能已停而不回发 pause 事件：直接同步一次桌面歌词，避免副窗口停留在播放态
      emitDesktopLyricsPlayback(false);
      await invoke("music_pause").catch(() => {});
      return;
    }
    if (!currentSong) return;
    // 新歌取址中：等 playSong 自己开播，此时绝不能去恢复引擎里上一首的旧解码器
    if (playSongInFlight) return;
    // 暂停很久后再按播放：各平台直链带时效签名，旧链大概率已过期；直接让引擎恢复会在
    // seek/读取时失败，表现为按热键/播放键没反应、只能换首歌重新取址。超过阈值就先
    // 重新取址，从暂停位置接着播；短时间暂停与本地文件仍走原来的即时恢复。
    const pausedLongEnough = pausedAtMs > 0 && Date.now() - pausedAtMs >= RESUME_REFRESH_AFTER_MS;
    if (currentSong.provider !== "local" && pausedLongEnough) {
      // 失败时已提示并保留暂停态，不再下发必然失败的 resume
      await get().resumeWithFreshUrl(currentSong, audioRef.currentTime);
      return;
    }
    // 引擎里解码器对应的不是当前歌（切歌取址失败/无版权停在暂停态，旧歌已被 stop 清掉）：
    // 直接 resume 什么都不会发生，改为重新取当前歌的地址从头播
    try {
      const snap = await invoke<{ songId?: string }>("music_state");
      if ((snap?.songId || "") !== currentSong.id) {
        await get().resumeWithFreshUrl(currentSong, 0);
        return;
      }
    } catch {}
    await invoke("music_resume").catch(() => {});
  },

  resumeWithFreshUrl: async (song, positionSec) => {
    const state = get();
    const audio = state.audioRef;
    if (!audio || resumeRefreshInFlight) return false;
    resumeRefreshInFlight = true;
    const startSec = Math.max(0, positionSec || 0);
    const startMs = Math.round(startSec * 1000);
    // 期间若用户切了别的歌（playSong 自增序列号），放弃本次续播的结果
    const seq = playSongSeq;
    try {
      if (song.provider === "local") {
        const localPath = song._localPath || song.hash;
        if (!localPath) return false;
        await invoke("music_set_volume", { level: state.volume }).catch(() => {});
        if (seq !== playSongSeq) return false;
        await invoke("music_play_file", { path: localPath, meta: songMeta(song), startMs });
      } else {
        const result = await fetchSongSource(song, state.playbackQuality);
        if (seq !== playSongSeq) return false;
        if (!result.playable || !result.url) {
          console.warn("Cannot resume:", result.message);
          set({ musicToast: { type: "warning", message: result.message || "无法播放" } });
          return false;
        }
        if (result.trial) {
          set({ musicToast: { type: "warning", message: result.message || "该歌曲仅支持试听片段" } });
        }
        if (result.url.startsWith("file://")) {
          await invoke("music_play_file", {
            path: fileUrlToPath(result.url),
            meta: songMeta(song),
            startMs,
          });
        } else {
          const audioUrl = await getProxyAudioUrl(result.url, get().proxyPort || state.proxyPort);
          if (seq !== playSongSeq) return false;
          await invoke("music_play_url", { url: audioUrl, meta: songMeta(song), startMs });
        }
        if (seq !== playSongSeq) return false;
        set({ currentQuality: qualityLabel(result.quality), currentBitrate: result.br });
      }
      // 先对齐前端时间基准，避免首帧 position 事件到达前进度条闪回 0
      audio.currentTime = startSec;
      set({ currentTime: startSec, isPlaying: true });
      if (get().desktopLyricsVisible) {
        emit("desktop-lyrics:state", { isPlaying: true, playMode: get().playMode, volume: get().volume });
      }
      return true;
    } catch (e) {
      console.error("Resume with fresh url failed:", e);
      if (!notifyQishuiDepsMissing(e)) {
        set({ musicToast: { type: "warning", message: "播放地址已失效，重新获取失败，请稍后重试" } });
      }
      return false;
    } finally {
      resumeRefreshInFlight = false;
    }
  },

  closePlayback: () => {
    const state = get();
    void invoke("music_stop").catch(() => {});
    if (state.audioRef) {
      state.audioRef.pause();
      state.audioRef.currentTime = 0;
    }
    lastPlayedSong = null;
    set({
      currentSong: null,
      isPlaying: false,
      currentTime: 0,
      duration: 0,
      playQueue: [],
      currentIndex: -1,
      playHistory: [],
      heartbeatQueue: [],
      heartbeatPlayedIds: new Set(),
      currentLyrics: null,
      currentLyricsSongId: null,
      loadingLyrics: false,
    });
    // 无歌后 SMTC 会话自动清除，灵动岛不再显示音乐卡片
    pushSmtc(true);
    // 桌面歌词同步清空（若可见）
    if (state.desktopLyricsVisible) {
      get().emitDesktopLyricsData();
      emit("desktop-lyrics:state", { isPlaying: false, playMode: get().playMode, volume: get().volume });
    }
  },

  nextTrack: () => {
    // 切歌取址期间旧歌还在播放，若恰好播完触发 ended，不能把队列再往后跳一首
    if (playSongInFlight) return;
    const { playQueue, currentIndex, playMode, audioRef, heartbeatQueue } = get();
    if (playQueue.length === 0) return;

    // 单曲循环：重新播放当前歌曲
    if (playMode === "one") {
      if (audioRef) {
        audioRef.currentTime = 0;
        void invoke("music_seek", { positionMs: 0 }).catch(() => {});
        void invoke("music_resume").catch(() => {});
      }
      return;
    }

    // 心动模式：从相似歌曲队列取下一首，队列空则回退随机（队列会由 playSong 自动补充）
    if (playMode === "heartbeat") {
      let heartbeatNext: Song | null = null;
      if (heartbeatQueue.length > 0) {
        const [first, ...rest] = heartbeatQueue;
        heartbeatNext = first;
        set({ heartbeatQueue: rest });
      } else {
        heartbeatNext = playQueue[Math.floor(Math.random() * playQueue.length)] || null;
      }
      if (heartbeatNext) {
        get().playSong(heartbeatNext);
      }
      return;
    }

    let next: number;
    if (playMode === "shuffle") {
      // 随机只作用于「下一首」：队列多于一首时排除当前曲目，避免随机到正在播放的同一首
      if (playQueue.length > 1 && currentIndex >= 0) {
        next = Math.floor(Math.random() * (playQueue.length - 1));
        if (next >= currentIndex) next += 1;
      } else {
        next = Math.floor(Math.random() * playQueue.length);
      }
    } else {
      next = currentIndex + 1;
      if (next >= playQueue.length) {
        // 汽水听歌模式：一批播完自动续下一批（把已播放曲目回传，避免循环同一批）
        if (get().qishuiFeedSession && get().playbackSource === "qishui") {
          void get()
            .loadMoreQishuiFeed()
            .then((song) => {
              if (song) {
                get().playSong(song);
              } else {
                const first = get().playQueue[0];
                if (first) get().playSong(first);
              }
            });
          return;
        }
        next = 0;
      }
    }

    const song = playQueue[next];
    if (song) {
      get().playSong(song);
    }
  },

  prevTrack: () => {
    // 「上一首」不受随机影响：优先回溯真实播放历史栈，连按可逐级回退
    const history = get().playHistory;
    if (history.length > 0) {
      const prevSong = history[history.length - 1];
      set({ playHistory: history.slice(0, -1) });
      get().playSong(prevSong, undefined, { fromHistory: true });
      return;
    }
    // 无历史（如刚启动）时回退队列顺序
    const { playQueue, currentIndex } = get();
    if (playQueue.length === 0) return;
    let prev = currentIndex - 1;
    if (prev < 0) prev = playQueue.length - 1;
    const song = playQueue[prev];
    if (song) {
      get().playSong(song);
    }
  },

  seekTo: (time) => {
    const { audioRef } = get();
    if (!audioRef) return;
    // 先把 UI 位置顶上去（facade 的 currentTime 是插值 getter，写它就是重设基准）
    audioRef.currentTime = time;
    set({ currentTime: time });
    // seek 会重建输出流（~30ms），拖动进度条时只发最后一次
    if (seekTimer) clearTimeout(seekTimer);
    seekTimer = setTimeout(() => {
      seekTimer = null;
      void invoke("music_seek", {
        positionMs: Math.max(0, Math.round(time * 1000)),
      }).catch(() => {});
    }, 80);
  },

  // 外部客户端控制（SMTC 会话，供灵动岛在接管外部播放时使用）
  externalControl: (action, valueMs) => {
    // 播放/暂停：先本地乐观翻转图标（外部平台有淡出/缓动，状态回调慢），
    // 避免按钮反馈延迟；后续每秒 SMTC 轮询会自动校正为平台真实状态。
    if (action === "play-pause") {
      set((s) => ({ externalPlaying: !s.externalPlaying }));
    }
    invoke("external_control", {
      action,
      valueMs: action === "seek" ? valueMs ?? 0 : undefined,
    }).catch(() => {});
  },

  setVolume: (v) => {
    const { audioRef, prevVolume } = get();
    const level = clampVolume(v);
    // 增益在 Rust 侧按同一条平方曲线换算，这里同步下发
    void invoke("music_set_volume", { level }).catch(() => {});
    if (audioRef) audioRef.volume = volumeToGain(level);
    set({ volume: level, prevVolume: level > 0 ? level : prevVolume });
    persistVolume(level);
    // 桌面歌词可见时回推音量，保持调节条状态同步
    if (get().desktopLyricsVisible) {
      emit("desktop-lyrics:state", { isPlaying: get().isPlaying, playMode: get().playMode, volume: level });
    }
  },

  // 心动模式：根据基准歌曲拉取相似歌曲并追加到心动队列（自动去重已播放/已排队歌曲）
  loadHeartbeatSongs: async (baseSong) => {
    if (!baseSong || baseSong.provider !== "netease") return;
    const state = get();
    // 一次只允许一个拉取任务，避免快速切歌时并发请求造成队列错乱
    if (state.heartbeatLoading) return;
    set({ heartbeatLoading: true });
    try {
      const songs = await invoke<Song[]>("music_simi_song", { id: baseSong.id, limit: 20 });
      // 去重：排除当前播放队列、心动队列、已播放过的相似歌曲
      const playedIds = new Set<string>([...state.playQueue.map((s) => s.id), ...state.heartbeatPlayedIds]);
      const queueIds = new Set(state.heartbeatQueue.map((s) => s.id));
      const currentId = get().currentSong?.id;
      const fresh = songs.filter(
        (s) => s.id && !playedIds.has(s.id) && !queueIds.has(s.id) && s.id !== currentId
      );
      if (fresh.length > 0) {
        set((st) => ({ heartbeatQueue: [...st.heartbeatQueue, ...fresh] }));
      }
    } catch (e) {
      console.error("[Music] loadHeartbeatSongs failed:", e);
    } finally {
      set({ heartbeatLoading: false });
    }
  },

  togglePlayMode: () => {
    const modes: PlayMode[] = ["list", "heartbeat", "shuffle", "one"];
    const current = modes.indexOf(get().playMode);
    const next = modes[(current + 1) % modes.length];
    // 心动模式：仅"我喜欢"歌单（网易云）可用，否则自动切换为随机播放
    if (next === "heartbeat") {
      const st = get();
      const usable = st.playbackSource === "netease"
        && st.playQueue.length > 0
        && st.playQueue.every((s) => st.likedSongIds.has(s.id));
      if (!usable) {
        set({ playMode: "shuffle", heartbeatQueue: [] });
        getStore().then((s) => s.set("playMode", "shuffle").then(() => s.save()));
        if (get().desktopLyricsVisible) {
          emit("desktop-lyrics:state", { isPlaying: get().isPlaying, playMode: "shuffle", volume: get().volume });
        }
        return;
      }
    }
    // 离开心动模式时清空相似歌曲队列，防止残留旧数据
    set({ playMode: next, heartbeatQueue: next === "heartbeat" ? get().heartbeatQueue : [] });
    getStore().then((s) => s.set("playMode", next).then(() => s.save()));
    // 进入心动模式：以当前歌曲为基准预拉相似歌曲
    if (next === "heartbeat") {
      get().loadHeartbeatSongs(get().currentSong);
    }
    if (get().desktopLyricsVisible) {
      emit("desktop-lyrics:state", { isPlaying: get().isPlaying, playMode: next, volume: get().volume });
    }
  },

  setCurrentTime: (t) => set({ currentTime: t }),
  setDuration: (d) => set({ duration: d }),

  setPlaybackQuality: async (quality) => {
    const state = get();
    set({ playbackQuality: quality });
    getStore().then((s) => s.set("quality", quality).then(() => s.save()));

    if (state.currentSong && state.audioRef) {
      try {
        const song = state.currentSong;
        const result = isKugouProvider(song.provider)
          ? await invoke<SongUrlResult>("kugou_song_url", {
              hash: song.hash || song.id,
              albumId: song.album_id,
              albumAudioId: song.album_audio_id,
              quality,
              hqHash: song.hq_hash,
              sqHash: song.sq_hash,
              resHash: song.res_hash,
              ...kugouProviderArg(song.provider),
            })
          : song.provider === "qqmusic"
          ? await invoke<SongUrlResult>("qq_song_url", {
              mid: song.mid || song.id,
              mediaMid: song.media_mid,
              quality,
            })
          : song.provider === "migu"
          ? await invoke<SongUrlResult>("migu_song_url", {
              contentId: song.content_id || song.id,
              copyrightId: song.id,
              quality,
            })
          : song.provider === "qishui"
          ? await invoke<SongUrlResult>("qishui_song_url", {
              id: song.id,
              quality,
            })
          : await invoke<SongUrlResult>("music_song_url", {
              id: song.id,
              quality,
            });
        if (result.playable && result.url) {
          if (result.trial) {
            set({ musicToast: { type: "warning", message: result.message || "该歌曲仅支持试听片段" } });
          }
          const resumeAt = state.audioRef.currentTime;
          const wasPlaying = state.isPlaying;
          if (result.url.startsWith("file://")) {
            await invoke("music_play_file", {
              path: fileUrlToPath(result.url),
              meta: songMeta(song),
            });
          } else {
            const audioUrl = await getProxyAudioUrl(result.url, state.proxyPort);
            await invoke("music_play_url", { url: audioUrl, meta: songMeta(song) });
          }
          // 换源后回到原来的位置；原来暂停就再暂停
          await invoke("music_seek", {
            positionMs: Math.max(0, Math.round(resumeAt * 1000)),
          }).catch(() => {});
          if (!wasPlaying) await invoke("music_pause").catch(() => {});
          set({ currentQuality: qualityLabel(result.quality), currentBitrate: result.br });
        }
      } catch (e) {
        console.error("Failed to switch quality:", e);
        notifyQishuiDepsMissing(e);
      }
    }
  },

  setLyricsFontSize: async (size) => {
    set({ lyricsFontSize: size });
    getStore().then((s) => s.set("lyricsFontSize", size).then(() => s.save()));
  },

  setLyricsHighlightColor: async (color) => {
    set({ lyricsHighlightColor: color });
    getStore().then((s) => s.set("lyricsHighlightColor", color).then(() => s.save()));
  },

  setExpandedStyle: async (style) => {
    set({ expandedStyle: style });
    getStore().then((s) => s.set("expandedStyle", style).then(() => s.save()));
  },

  setVinylColorMode: async (mode) => {
    set({ vinylColorMode: mode });
    getStore().then((s) => s.set("vinylColorMode", mode).then(() => s.save()));
  },

  setVinylCustomColor: async (color) => {
    set({ vinylCustomColor: color });
    getStore().then((s) => s.set("vinylCustomColor", color).then(() => s.save()));
  },

  setDynamicEnabled: async (enabled) => {
    set({ dynamicEnabled: enabled });
    getStore().then((s) => s.set("dynamicEnabled", enabled).then(() => s.save()));
  },

  setCoverFilmEffect: async (enabled) => {
    set({ coverFilmEffect: enabled });
    getStore().then((s) => s.set("coverFilmEffect", enabled).then(() => s.save()));
  },

  // 键盘媒体键控制（仅更新内存态；持久化由设置页「高级」开关负责）
  setMediaKeysEnabled: (enabled) => {
    set({ mediaKeysEnabled: enabled });
  },

  // 立即重推一次当前播放状态到系统媒体会话（无歌时清除会话）
  refreshSmtc: () => {
    pushSmtc(true);
  },

  // ══ 桌面歌词 Actions ══
  toggleDesktopLyrics: async () => {
    const visible = !get().desktopLyricsVisible;
    await get().setDesktopLyricsVisible(visible);
  },

  setDesktopLyricsVisible: async (visible) => {
    set({ desktopLyricsVisible: visible });
    try {
      const { WebviewWindow } = await import("@tauri-apps/api/webviewWindow");
      const win = await WebviewWindow.getByLabel("desktop-lyrics");
      if (win) {
        if (visible) {
          await win.show();
          await win.setFocus();
          // 显示时恢复 WebView 内存目标为 Normal（隐藏期间曾切 Low 换出缓存）
          invoke("set_lyrics_webview_memory_level", { low: false }).catch(() => {});
          startTimeSync();
          // 发送当前歌曲数据（此时新窗口可能还没挂载，listener 尚未注册）
          get().emitDesktopLyricsData();
          get().emitDesktopLyricsSettings();
          emit("desktop-lyrics:state", {
            isPlaying: get().isPlaying,
            playMode: get().playMode,
            volume: get().volume,
          });
          // 延迟重推：给桌面歌词窗口足够时间完成 React 挂载和 listener 注册
          [1500, 3000].forEach((ms) => {
            setTimeout(() => {
              if (get().desktopLyricsVisible) {
                get().emitDesktopLyricsData();
                get().emitDesktopLyricsSettings();
                emit("desktop-lyrics:state", {
                  isPlaying: get().isPlaying,
                  playMode: get().playMode,
                  volume: get().volume,
                });
              }
            }, ms);
          });
        } else {
          await win.hide();
          // 窗口常驻仅隐藏：切 MemoryUsageTargetLevel=Low 让 Chromium 丢弃缓存/换页
          invoke("set_lyrics_webview_memory_level", { low: true }).catch(() => {});
          stopTimeSync();
          // 关闭桌面歌词时同时重置锁定状态，防止重启后残留锁定状态
          await get().setDesktopLyricsLocked(false);
          // 通知桌面歌词页面解锁并停止轮询，防止在隐藏窗口后仍显示解锁按钮
          emit("desktop-lyrics:settings", {
            fontSize: get().desktopLyricsFontSize,
            highlightColor: get().desktopLyricsHighlightColor,
            baseColor: get().desktopLyricsBaseColor,
            lineCount: get().desktopLyricsLineCount,
            isLocked: false,
            showTranslation: get().desktopLyricsShowTranslation,
            hideUnlockBtn: get().desktopLyricsHideUnlockBtn,
          });
        }
      }
    } catch (e) {
      console.error("[DesktopLyrics] toggle failed:", e);
    }
  },

  setDesktopLyricsFontSize: async (size) => {
    set({ desktopLyricsFontSize: size });
    getStore().then((s) => s.set("desktopLyricsFontSize", size).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  setDesktopLyricsFontFamily: async (family) => {
    set({ desktopLyricsFontFamily: family });
    getStore().then((s) => s.set("desktopLyricsFontFamily", family).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  setDesktopLyricsHighlightColor: async (color) => {
    set({ desktopLyricsHighlightColor: color });
    getStore().then((s) => s.set("desktopLyricsHighlightColor", color).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  setDesktopLyricsBaseColor: async (color) => {
    set({ desktopLyricsBaseColor: color });
    getStore().then((s) => s.set("desktopLyricsBaseColor", color).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  setDesktopLyricsLineCount: async (count) => {
    set({ desktopLyricsLineCount: count });
    getStore().then((s) => s.set("desktopLyricsLineCount", count).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  setDesktopLyricsLocked: async (locked) => {
    set({ desktopLyricsLocked: locked });
    const s = await getStore();
    await s.set("desktopLyricsLocked", locked);
    await s.save();
  },

  setDesktopLyricsShowTranslation: async (show) => {
    set({ desktopLyricsShowTranslation: show });
    getStore().then((s) => s.set("desktopLyricsShowTranslation", show).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  setDesktopLyricsHideUnlockBtn: async (hide) => {
    set({ desktopLyricsHideUnlockBtn: hide });
    getStore().then((s) => s.set("desktopLyricsHideUnlockBtn", hide).then(() => s.save()));
    get().emitDesktopLyricsSettings();
  },

  toggleDesktopLyricsHideUnlockBtn: async () => {
    await get().setDesktopLyricsHideUnlockBtn(!get().desktopLyricsHideUnlockBtn);
  },

  emitDesktopLyricsSettings: () => {
    const s = get();
    emit("desktop-lyrics:settings", {
      fontSize: s.desktopLyricsFontSize,
      fontFamily: s.desktopLyricsFontFamily,
      highlightColor: s.desktopLyricsHighlightColor,
      baseColor: s.desktopLyricsBaseColor,
      lineCount: s.desktopLyricsLineCount,
      isLocked: s.desktopLyricsLocked,
      showTranslation: s.desktopLyricsShowTranslation,
      hideUnlockBtn: s.desktopLyricsHideUnlockBtn,
    });
  },

  emitDesktopLyricsData: () => {
    const s = get();
    const karaokeLines = buildKaraokeLines(s.currentLyrics);
    emit("desktop-lyrics:data", {
      song: s.currentSong,
      karaokeLines,
      currentTime: s.audioRef?.currentTime ?? 0,
      isPlaying: s.isPlaying,
    });
  },

  loginStatus: async () => {
    await get().loginStatusFor(get().playbackSource);
  },

  loginStatusFor: async (provider) => {
    try {
      const cmd = provider === "kugou" ? "kugou_login_status"
        : provider === "kugou_concept" ? "kugou_concept_login_status"
        : provider === "qqmusic" ? "qq_login_status"
        : provider === "migu" ? "migu_login_status"
        : provider === "qishui" ? "qishui_status"
        : "music_login_status";
      const info = await invoke<LoginInfo>(cmd);
      set((s) => ({
        loginInfos: { ...s.loginInfos, [provider]: info },
        loginInfo: s.playbackSource === provider ? info : s.loginInfo,
      }));
    } catch {
      set((s) => ({
        loginInfos: { ...s.loginInfos, [provider]: null },
        loginInfo: s.playbackSource === provider ? null : s.loginInfo,
      }));
    }
  },

  loadAllLoginStatuses: async () => {
    try {
      const statuses = await invoke<Record<string, LoginInfo>>("music_get_login_statuses");
      const currentSource = get().playbackSource;
      const loginInfos: Record<MusicProvider, LoginInfo | null> = {
        netease: statuses.netease || null,
        kugou: statuses.kugou || null,
        kugou_concept: statuses.kugou_concept || null,
        qqmusic: statuses.qqmusic || null,
        migu: statuses.migu || null,
        qishui: statuses.qishui || null,
      };
      set({
        loginInfos,
        loginInfo: loginInfos[currentSource],
      });
    } catch {
      // fallback to individual calls
      await get().loginStatusFor("netease");
      await get().loginStatusFor("kugou");
      await get().loginStatusFor("kugou_concept");
      await get().loginStatusFor("qishui");
    }
  },

  loginWithCookie: async (cookie) => {
    try {
      const info = await invoke<LoginInfo>("music_login_cookie", { cookie });
      set((s) => ({
        loginInfos: { ...s.loginInfos, netease: info },
        loginInfo: info.logged_in ? info : (s.playbackSource === "netease" ? info : s.loginInfo),
        playbackSource: info.logged_in ? "netease" : s.playbackSource,
      }));
      if (info.logged_in) {
        try { await invoke("music_switch_provider", { provider: "netease" }); } catch {}
        get().loadUserPlaylists();
        get().loadLikedList();
      }
      return info.logged_in;
    } catch {
      return false;
    }
  },

  logout: async () => {
    await get().logoutFor(get().playbackSource);
  },

  logoutFor: async (provider) => {
    try {
    const cmd = provider === "kugou" ? "kugou_logout"
      : provider === "kugou_concept" ? "kugou_concept_logout"
      : provider === "qqmusic" ? "qq_logout"
      : provider === "migu" ? "migu_logout"
      : provider === "qishui" ? "qishui_logout"
      : "music_logout";
    await invoke(cmd);
      set((s) => ({
        loginInfos: { ...s.loginInfos, [provider]: null },
        loginInfo: s.playbackSource === provider ? null : s.loginInfo,
        userPlaylists: s.playbackSource === provider ? [] : s.userPlaylists,
        likedSongIds: s.playbackSource === provider ? new Set() : s.likedSongIds,
      }));
    } catch {
      // ignore
    }
  },

  openLoginWindow: async (provider?) => {
    const target = provider || get().playbackSource;
    // 汽水音乐走扫码登录（无内嵌登录窗口）
    if (target === "qishui") {
      await get().openQishuiQr();
      return;
    }
    // 酷狗概念版由 MusicLoginSection 专用弹窗处理（手机号/账号密码/扫码），不打开 WebView
    if (target === "kugou_concept") {
      window.dispatchEvent(new Event("nexbox:open-kugou-concept-login"));
      return;
    }
    // 如果已登录该平台，先退出
    if (get().loginInfos[target]?.logged_in) {
      await get().logoutFor(target);
    }
    try {
      await invoke("music_open_login_window", { provider: target });
    } catch (e) {
      console.error(`Failed to open ${target} login window:`, e);
    }
  },

  // 酷狗概念版登录 / 福利（登录成功由 Rust 事件 kugou-concept-login-success 统一回填）
  kugouConceptSendCaptcha: async (mobile) => {
    return invoke<{ ok: boolean }>("kugou_concept_send_captcha", { mobile });
  },
  kugouConceptPhoneLogin: async (mobile, code, userid) => {
    return invoke("kugou_concept_phone_login", { mobile, code, userid: userid ?? null });
  },
  kugouConceptPasswordLogin: async (username, password) => {
    return invoke("kugou_concept_password_login", { username, password });
  },
  kugouConceptVerifyInfo: async (eventid) => {
    return invoke("kugou_concept_verify_info", { eventid });
  },
  kugouConceptSubmitVerify: async (eventid, vType, verifycode) => {
    return invoke("kugou_concept_submit_verify", { eventid, vType, verifycode });
  },
  applyKugouConceptLogin: (info) => {
    if (!info?.logged_in) return;
    const existing = get().loginInfos.kugou_concept;
    // 事件与 invoke 返回可能先后触发两次，同一账号只做一次完整刷新
    if (existing?.logged_in && existing.user_id === info.user_id) {
      set((s) => ({
        playbackSource: "kugou_concept",
        loginInfo: info,
        loginInfos: { ...s.loginInfos, kugou_concept: info },
      }));
      void invoke("music_switch_provider", { provider: "kugou_concept" }).catch(() => {});
      return;
    }
    set((s) => ({
      playbackSource: "kugou_concept",
      loginInfo: info,
      loginInfos: { ...s.loginInfos, kugou_concept: info },
    }));
    void invoke("music_switch_provider", { provider: "kugou_concept" }).catch(() => {});
    get().loadUserPlaylists();
    get().loadLikedList();
    get().loadOfficialCharts();
    get().loadRecommendations();
  },
  kugouConceptSign: async () => {
    return invoke("kugou_concept_sign");
  },
  kugouConceptClaimVip: async () => {
    const result = await invoke<{
      day: { ok: boolean; message: string; already?: boolean; risk?: boolean };
      upgrade: { ok: boolean; message: string; already?: boolean; risk?: boolean };
    }>("kugou_concept_claim_vip");
    // 刷新 VIP 徽标
    void get().loginStatusFor("kugou_concept");
    return result;
  },

  // ===== 汽水音乐扫码登录 + 签名依赖（全局弹窗状态） =====
  openQishuiQr: async () => {
    set({ qishuiQrOpen: true, qishuiQrLoading: true, qishuiQrStatus: "", qishuiQrKey: "", qishuiQrUrl: "" });
    try {
      const r = await invoke<{ token: string; qrcode_url: string; expire_time?: number }>("qishui_qr_get");
      set({ qishuiQrKey: r.token, qishuiQrUrl: r.qrcode_url, qishuiQrStatus: "请用 汽水音乐App 扫码并确认登录" });
    } catch (e) {
      console.error("qishui_qr_get failed:", e);
      // 保持弹窗并写明原因：直接收起弹窗会让「点汽水没反应」变成静默失败
      set({ qishuiQrLoading: false, qishuiQrStatus: `二维码获取失败：${String(e)}` });
      return;
    }
    set({ qishuiQrLoading: false });

    if (qishuiQrPolling) return;
    qishuiQrPolling = true;
    void (async () => {
      while (useMusicStore.getState().qishuiQrOpen) {
        const key = useMusicStore.getState().qishuiQrKey;
        if (!key) {
          await new Promise((res) => setTimeout(res, 1000));
          continue;
        }
        try {
          const r = await invoke<{ status: string; logged_in?: boolean; ok?: boolean; error_code?: number; message?: string; login_info?: LoginInfo }>("qishui_qr_check", { token: key });
          if (!useMusicStore.getState().qishuiQrOpen) break;
          if (r.ok || r.logged_in || r.status === "confirmed") {
            useMusicStore.setState({ qishuiQrStatus: "登录成功！" });
            try {
              const info = r.login_info || (await invoke<LoginInfo>("qishui_status"));
              if (info?.logged_in) {
                useMusicStore.setState((s) => ({
                  playbackSource: "qishui",
                  loginInfo: info,
                  loginInfos: { ...s.loginInfos, qishui: info },
                }));
                try { await invoke("music_switch_provider", { provider: "qishui" }); } catch {}
                useMusicStore.getState().loadUserPlaylists();
                void useMusicStore.getState().checkQishuiDeps(true);
              }
            } catch {}
            useMusicStore.setState({ qishuiQrOpen: false, qishuiQrKey: "" });
            break;
          }
          if (r.status === "scanned") {
            useMusicStore.setState({ qishuiQrStatus: "已扫码，请在手机上确认登录" });
          } else if (r.status === "expired") {
            useMusicStore.setState({ qishuiQrStatus: "二维码已过期，点击重新获取" });
          } else if (r.status === "rate_limited") {
            useMusicStore.setState({ qishuiQrStatus: "登录频率过高，请稍后再试" });
          } else if (r.status === "mfa" || r.status === "mfa_cancelled") {
            useMusicStore.setState({ qishuiQrStatus: "需要二次验证，请在弹出窗口完成验证" });
          } else {
            useMusicStore.setState({ qishuiQrStatus: "请用 汽水音乐App 扫码并确认登录" });
          }
        } catch {
          if (!useMusicStore.getState().qishuiQrOpen) break;
          useMusicStore.setState({ qishuiQrStatus: "二维码检测失败，重试中…" });
        }
        await new Promise((res) => setTimeout(res, 2500));
      }
      qishuiQrPolling = false;
    })();
  },

  closeQishuiQr: () => {
    set({ qishuiQrOpen: false, qishuiQrKey: "" });
  },

  // 汽水签名依赖：只读探测（不触发下载）
  checkQishuiDeps: async (force) => {
    const current = get().qishuiDeps;
    if (current.checked && !force) return;
    try {
      const r = await invoke<QishuiDepsStatusPayload>("qishui_deps_status");
      set({
        qishuiDeps: {
          ...get().qishuiDeps,
          checked: true,
          ready: r.ready,
          nodeReady: r.node_ready,
          bdmsReady: r.bdms_ready,
          nodeSource: r.node_source,
          bdmsSource: r.bdms_source,
        },
      });
    } catch (e) {
      console.error("qishui_deps_status failed:", e);
      set({ qishuiDeps: { ...get().qishuiDeps, checked: true } });
    }
  },

  // 汽水签名依赖：手动下载（带进度）
  downloadQishuiDeps: async () => {
    if (get().qishuiDeps.downloading) return;
    set({ qishuiDeps: { ...get().qishuiDeps, downloading: true, progress: 0, error: "" } });
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await listen<{ received: number; total: number }>("qishui-deps-progress", (event) => {
        const received = Number(event.payload?.received) || 0;
        const total = Number(event.payload?.total) || 0;
        const progress = total > 0 ? Math.min(100, Math.round((received / total) * 100)) : 0;
        set({ qishuiDeps: { ...get().qishuiDeps, progress } });
      });
    } catch {
      // 进度事件订阅失败不影响下载本身
    }
    try {
      const r = await invoke<QishuiDepsStatusPayload>("qishui_deps_download");
      set({
        qishuiDeps: {
          ...get().qishuiDeps,
          checked: true,
          downloading: false,
          progress: 100,
          error: "",
          ready: r.ready,
          nodeReady: r.node_ready,
          bdmsReady: r.bdms_ready,
          nodeSource: r.node_source,
          bdmsSource: r.bdms_source,
        },
        // 下载包里只有 node.exe；签名模块可能仍缺（专有二进制不入库），据实提示别说"已就绪"
        musicToast: r.ready
          ? { type: "success", message: "Node 包已就绪，可播放推荐流与 VIP 全曲" }
          : {
              type: "warning",
              message: r.node_ready
                ? "Node 已装好，但缺少签名模块 bdms.node（该文件应随安装包一起分发）"
                : "Node 包已下载但未生效，请重试",
            },
      });
    } catch (e) {
      console.error("qishui_deps_download failed:", e);
      set({
        qishuiDeps: { ...get().qishuiDeps, downloading: false, progress: 0, error: String(e) },
        musicToast: { type: "warning", message: "Node 包下载失败，请稍后重试" },
      });
    } finally {
      if (unlisten) unlisten();
    }
  },

  switchPlaybackSource: async (provider) => {
    set({ playbackSource: provider });
    try {
      await invoke("music_switch_provider", { provider });
    } catch {}
    // 心动模式仅支持网易云：切换到其他平台时自动降级为随机播放
    if (provider !== "netease" && get().playMode === "heartbeat") {
      set({ playMode: "shuffle", heartbeatQueue: [] });
      getStore().then((s) => s.set("playMode", "shuffle").then(() => s.save()));
    }
    // 更新 loginInfo 为当前平台的登录状态
    const info = get().loginInfos[provider];
    // 切换平台时立即清空榜单/推荐，避免旧平台数据残留闪烁
    set({ loginInfo: info, userPlaylists: [], userPlaylistsError: "", officialCharts: [], recommendations: [], recommendSongs: [], dailyRecommendPlaylists: [], qishuiFeedSession: null });
    // 重新加载当前平台的歌单
    if (info?.logged_in) {
      get().loadUserPlaylists();
      if (provider === "netease") {
        await get().loadLikedList();
        get().loadOfficialCharts();
        get().loadRecommendations();
      } else if (isKugouProvider(provider)) {
        await get().loadLikedList();
        get().loadRecommendations();
        get().loadOfficialCharts();
      } else if (provider === "qqmusic") {
        await get().loadLikedList();
        get().loadOfficialCharts();
      } else if (provider === "migu") {
        get().loadOfficialCharts();
        get().loadRecommendations();
      } else if (provider === "qishui") {
        // 汽水：切源时同样加载红心集合（此前漏掉，收藏列表进入时全空）
        await get().loadLikedList();
      }
    }
  },

  // 搜索平台切换：仅切换搜索结果来源，不影响播放源
  setSearchProvider: (provider) => {
    set({ searchProvider: provider });
  },

  loadUserPlaylists: async () => {
    await get().loadUserPlaylistsFor(get().playbackSource);
  },

  loadUserPlaylistsFor: async (provider) => {
    set({ loadingPlaylists: true, userPlaylistsError: "" });
    try {
      const cmd = isKugouProvider(provider) ? "kugou_user_playlists"
        : provider === "qqmusic" ? "qq_user_playlists"
        : provider === "migu" ? "migu_user_playlists"
        : provider === "qishui" ? "qishui_user_playlists"
        : "music_user_playlist";
      const playlists = await invoke<Playlist[]>(cmd, {
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      set({ userPlaylists: playlists, userPlaylistsError: "" });
    } catch (e) {
      const msg = typeof e === "string" && e ? e : "歌单获取失败，登录可能已过期";
      set({ userPlaylists: [], userPlaylistsError: msg });
      // 酷狗/QQ/咪咕/汽水 登录态失效时刷新登录状态，让界面提示重新登录
      if (isKugouProvider(provider) || provider === "qqmusic" || provider === "migu" || provider === "qishui") {
        get().loginStatusFor(provider);
      }
    } finally {
      set({ loadingPlaylists: false });
    }
  },

  // 汽水「听歌模式」：拉取指定模式推荐流并自动播放
  playQishuiFeed: async (sceneModeId, subQueueType) => {
    try {
      const songs = await invoke<Song[]>("qishui_feed", {
        limit: 40,
        sceneModeId: sceneModeId ?? null,
        subQueueType: subQueueType ?? null,
        playedIds: [],
      });
      if (!songs.length) {
        set({ musicToast: { type: "warning", message: "汽水听歌模式暂无歌曲" } });
        return;
      }
      if (get().playbackSource !== "qishui") {
        set({ playbackSource: "qishui" });
        try { await invoke("music_switch_provider", { provider: "qishui" }); } catch {}
      }
      // 听歌模式按推荐流顺序播放，避免随机打乱
      if (get().playMode !== "list") {
        set({ playMode: "list" });
        getStore().then((s) => s.set("playMode", "list").then(() => s.save()));
      }
      set({ playQueue: songs, currentIndex: 0 });
      await get().playSong(songs[0], songs);
      // playSong 传入 queue 会清空会话，播放开始后重新登记
      set({
        qishuiFeedSession: {
          sceneModeId: sceneModeId ?? null,
          subQueueType: subQueueType ?? null,
          playedIds: songs.map((s) => s.id),
        },
      });
    } catch (e) {
      console.error("playQishuiFeed failed:", e);
      if (!notifyQishuiDepsMissing(e)) {
        set({ musicToast: { type: "warning", message: "汽水听歌模式加载失败" } });
      }
    }
  },

  // 汽水听歌模式续播：回传已播放曲目拉取下一批
  loadMoreQishuiFeed: async () => {
    const session = get().qishuiFeedSession;
    if (!session) return null;
    try {
      const songs = await invoke<Song[]>("qishui_feed", {
        limit: 40,
        sceneModeId: session.sceneModeId,
        subQueueType: session.subQueueType,
        playedIds: session.playedIds,
      });
      const existing = new Set(get().playQueue.map((s) => s.id));
      const fresh = songs.filter((s) => !existing.has(s.id));
      if (!fresh.length) {
        return null;
      }
      const playedIds = Array.from(new Set([...session.playedIds, ...songs.map((s) => s.id)]));
      set({
        playQueue: [...get().playQueue, ...fresh],
        qishuiFeedSession: { ...session, playedIds },
      });
      return fresh[0];
    } catch (e) {
      console.error("loadMoreQishuiFeed failed:", e);
      return null;
    }
  },

  loadLeftPlaylistTracks: async (id) => {
    set({ loadingLeftTracks: true, leftPlaylistTracks: [], leftPlaylistMeta: null });
    try {
      const provider = get().playbackSource;
      const cmd = isKugouProvider(provider) ? "kugou_playlist_tracks"
        : provider === "qqmusic" ? "qq_playlist_tracks"
        : provider === "migu" ? "migu_playlist_tracks"
        : provider === "qishui" ? "qishui_playlist_tracks"
        : "music_playlist_tracks";
      const [meta, songs] = await invoke<[Playlist, Song[]]>(cmd, {
        id,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      set({ leftPlaylistMeta: meta, leftPlaylistTracks: songs });
    } catch {
      set({ leftPlaylistTracks: [] });
    } finally {
      set({ loadingLeftTracks: false });
    }
  },


  loadMoreLeftPlaylistTracks: async () => {
    const state = get();
    const id = state.leftPlaylistMeta?.id;
    const total = state.leftPlaylistMeta?.track_count ?? 0;
    if (!id || state.leftPlaylistLoadingMore) return;
    const start = state.leftPlaylistTracks.length;
    if (start >= total) return;
    set({ leftPlaylistLoadingMore: true });
    try {
      const provider = get().playbackSource;
      const cmd = isKugouProvider(provider) ? "kugou_playlist_tracks_range"
        : provider === "qqmusic" ? "qq_playlist_tracks_range"
        : provider === "migu" ? "migu_playlist_tracks_range"
        : "music_playlist_tracks_range";
      const songs = await invoke<Song[]>(cmd, {
        id,
        start,
        count: 50,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      set((s) => {
        // 如果当前播放队列是从左侧歌单播放的，同步追加（去重）
        const shouldSync = s.playQueue.length > 0
          && s.playQueue[s.currentIndex]?.id === s.currentSong?.id
          && s.leftPlaylistTracks.length > 0
          && s.leftPlaylistTracks[0]?.id === s.playQueue[0]?.id;
        if (shouldSync) {
          const queueIds = new Set(s.playQueue.map((q) => q.id));
          const unique = songs.filter((song) => !queueIds.has(song.id));
          return {
            leftPlaylistTracks: [...s.leftPlaylistTracks, ...songs],
            playQueue: unique.length > 0 ? [...s.playQueue, ...unique] : s.playQueue,
          };
        }
        return {
          leftPlaylistTracks: [...s.leftPlaylistTracks, ...songs],
        };
      });
    } catch (e) {
      console.error("loadMore left failed:", e);
    } finally {
      set({ leftPlaylistLoadingMore: false });
    }
  },

  // 歌单内搜索：一次性把当前歌单全部剩余曲目拉齐到 leftPlaylistTracks
  loadAllLeftPlaylistTracks: async () => {
    const state = get();
    const id = state.leftPlaylistMeta?.id;
    const total = state.leftPlaylistMeta?.track_count ?? 0;
    if (!id || total === 0) return;
    // 已加载完或已在加载中则直接返回
    if (state.leftPlaylistTracks.length >= total || state.leftPlaylistLoadingAll) return;
    set({ leftPlaylistLoadingAll: true });
    try {
      const provider = get().playbackSource;
      const cmd = isKugouProvider(provider) ? "kugou_playlist_tracks_range"
        : provider === "qqmusic" ? "qq_playlist_tracks_range"
        : provider === "migu" ? "migu_playlist_tracks_range"
        : "music_playlist_tracks_range";
      // 循环拉取剩余所有页；任一页返回空或报错即退出，避免死循环
      for (;;) {
        const s = get();
        const start = s.leftPlaylistTracks.length;
        if (s.leftPlaylistMeta?.id !== id || start >= total) break;
        let songs: Song[] = [];
        try {
          songs = await invoke<Song[]>(cmd, {
            id,
            start,
            count: 50,
            ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
          });
        } catch (e) {
          console.error("loadAll left page failed:", e);
          break;
        }
        if (songs.length === 0) break;
        set((s) => {
          // 「播放全部」后台续载：若当前队列正是该歌单播放的，新页曲目去重后同步追加进队列
          const shouldSync = s.playQueue.length > 0
            && s.playQueue[s.currentIndex]?.id === s.currentSong?.id
            && s.leftPlaylistTracks.length > 0
            && s.leftPlaylistTracks[0]?.id === s.playQueue[0]?.id;
          if (shouldSync) {
            const queueIds = new Set(s.playQueue.map((q) => q.id));
            const unique = songs.filter((song) => !queueIds.has(song.id));
            const remaining = MAX_PLAY_QUEUE - s.playQueue.length;
            const toAdd = unique.slice(0, Math.max(0, remaining));
            return {
              leftPlaylistTracks: [...s.leftPlaylistTracks, ...songs],
              playQueue: toAdd.length > 0 ? [...s.playQueue, ...toAdd] : s.playQueue,
            };
          }
          return {
            leftPlaylistTracks: [...s.leftPlaylistTracks, ...songs],
          };
        });
      }
    } finally {
      set({ leftPlaylistLoadingAll: false });
    }
  },

  loadRightPlaylistTracks: async (id) => {
    set({ loadingRightTracks: true, rightPlaylistTracks: [], rightPlaylistMeta: null });
    try {
      const provider = get().playbackSource;
      const cmd = isKugouProvider(provider) ? "kugou_playlist_tracks"
        : provider === "qqmusic" ? "qq_playlist_tracks"
        : provider === "migu" ? "migu_playlist_tracks"
        : provider === "qishui" ? "qishui_playlist_tracks"
        : "music_playlist_tracks";
      const [meta, songs] = await invoke<[Playlist, Song[]]>(cmd, {
        id,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      set({ rightPlaylistMeta: meta, rightPlaylistTracks: songs });
    } catch {
      set({ rightPlaylistTracks: [] });
    } finally {
      set({ loadingRightTracks: false });
    }
  },

  // QQ/咪咕榜单歌曲加载 (榜单不是普通歌单, 走各自榜单歌曲接口; meta 由前端提供)
  loadRightRankTracks: async (rankId) => {
    set({ loadingRightTracks: true, rightPlaylistTracks: [] });
    try {
      const provider = get().playbackSource;
      const songs = provider === "migu"
        ? await invoke<Song[]>("migu_rank_songs", { rankId, limit: 100 })
        : await invoke<Song[]>("qq_rank_songs", { rankId, limit: 99999 });
      set({ rightPlaylistTracks: songs });
    } catch {
      set({ rightPlaylistTracks: [] });
    } finally {
      set({ loadingRightTracks: false });
    }
  },

  loadMoreRightPlaylistTracks: async () => {
    const state = get();
    const id = state.rightPlaylistMeta?.id;
    const total = state.rightPlaylistMeta?.track_count ?? 0;
    if (!id || state.rightPlaylistLoadingMore) return;
    const start = state.rightPlaylistTracks.length;
    if (start >= total) return;
    set({ rightPlaylistLoadingMore: true });
    try {
      const provider = get().playbackSource;
      const cmd = isKugouProvider(provider) ? "kugou_playlist_tracks_range"
        : provider === "qqmusic" ? "qq_playlist_tracks_range"
        : provider === "migu" ? "migu_playlist_tracks_range"
        : "music_playlist_tracks_range";
      const songs = await invoke<Song[]>(cmd, {
        id,
        start,
        count: 50,
        ...(isKugouProvider(provider) ? kugouProviderArg(provider) : {}),
      });
      set((s) => {
        const shouldSync = s.playQueue.length > 0
          && s.playQueue[s.currentIndex]?.id === s.currentSong?.id
          && s.rightPlaylistTracks.length > 0
          && s.rightPlaylistTracks[0]?.id === s.playQueue[0]?.id;
        if (shouldSync) {
          const queueIds = new Set(s.playQueue.map((q) => q.id));
          const unique = songs.filter((song) => !queueIds.has(song.id));
          return {
            rightPlaylistTracks: [...s.rightPlaylistTracks, ...songs],
            playQueue: unique.length > 0 ? [...s.playQueue, ...unique] : s.playQueue,
          };
        }
        return {
          rightPlaylistTracks: [...s.rightPlaylistTracks, ...songs],
        };
      });
    } catch (e) {
      console.error("loadMore right failed:", e);
    } finally {
      set({ rightPlaylistLoadingMore: false });
    }
  },

  loadLikedList: async (opts) => {
    try {
      const provider = get().playbackSource;
      // 回读结果先合并本次操作目标态，再一次性 set，避免先发布旧列表导致红心闪一下
      const applyLiked = (next: Iterable<string>) => {
        const s = new Set(next);
        if (opts?.forceSongId !== undefined && opts?.forceLiked !== undefined) {
          if (opts.forceLiked) {
            s.add(opts.forceSongId);
          } else {
            s.delete(opts.forceSongId);
          }
        }
        set({ likedSongIds: s });
      };
      if (isKugouProvider(provider)) {
        // 酷狗/概念版: 从"我喜欢"歌单获取已喜欢的歌曲 hash 列表
        // 失败时不要用空数组覆盖现有红心（丢给外层 catch 保留原状态）
        const hashes = await invoke<string[]>("kugou_liked_hashes", {
          ...kugouProviderArg(provider),
        });
        console.log("[Music] kugou liked songs loaded:", hashes.length);
        applyLiked(hashes);
      } else if (provider === "qqmusic") {
        // QQ 音乐: 从"我喜欢"歌单获取已喜欢的歌曲 mid 列表
        const mids = await invoke<string[]>("qq_liked_hashes").catch(() => []);
        console.log("[Music] qq liked songs loaded:", mids.length);
        applyLiked(mids);
      } else if (provider === "migu") {
        // 咪咕暂不支持红心读取
        set({ likedSongIds: new Set() });
      } else if (provider === "qishui") {
        // 汽水: 读「我喜欢的音乐」歌单里的曲目 id。
        // 这里刻意不 catch：接口失败就抛给外层，保留已有红心，别被空集合清掉。
        const ids = await invoke<string[]>("qishui_liked_tracks");
        console.log("[Music] qishui liked songs loaded:", ids.length);
        applyLiked(ids);
      } else {
        const ids = await invoke<string[]>("music_likelist");
        console.log("[Music] liked songs loaded:", ids.length);
        applyLiked(ids);
      }
    } catch (e) {
      console.error("[Music] loadLikedList failed:", e);
    }
  },

  toggleLike: async (songId) => {
    const provider = get().playbackSource;
    // QQ 音乐暂不支持写回红心
    if (provider === "qqmusic") {
      set({ musicToast: { type: "warning", message: "QQ 音乐当前仅支持读取账号收藏，暂不支持写回" } });
      return;
    }
    // 咪咕暂不支持红心
    if (provider === "migu") {
      set({ musicToast: { type: "warning", message: "咪咕音乐暂不支持红心收藏" } });
      return;
    }
    const liked = get().likedSongIds.has(songId);
    console.log("[Music] toggleLike: provider=", provider, "songId=", songId, "liked=", liked);
    // 乐观更新：先改 UI，API 在后台执行
    const newSet = new Set(get().likedSongIds);
    if (liked) {
      newSet.delete(songId);
    } else {
      newSet.add(songId);
    }
    set({ likedSongIds: newSet });
    // 乐观调整「我喜欢」歌单曲目数量：收藏/取消后服务端计数有延迟，等刷新会看不到变化
    const adjustFavoriteCount = (delta: number) => {
      const st = get();
      const isFavName = (n: string) => {
        const l = (n || "").trim().toLowerCase();
        return l.startsWith("我喜欢") || l.includes("我喜欢的音乐") || l.includes("liked music") || l.includes("my favorites");
      };
      const favIds = new Set(st.userPlaylists.filter((p) => isFavName(p.name)).map((p) => p.id));
      const isFav = (pl: Playlist) => isFavName(pl.name) || favIds.has(pl.id);
      const nextCount = (c: number) => Math.max(0, c + delta);
      set({
        userPlaylists: st.userPlaylists.map((p) =>
          isFav(p) ? { ...p, track_count: nextCount(p.track_count) } : p
        ),
        leftPlaylistMeta:
          st.leftPlaylistMeta && isFav(st.leftPlaylistMeta)
            ? { ...st.leftPlaylistMeta, track_count: nextCount(st.leftPlaylistMeta.track_count) }
            : st.leftPlaylistMeta,
        rightPlaylistMeta:
          st.rightPlaylistMeta && isFav(st.rightPlaylistMeta)
            ? { ...st.rightPlaylistMeta, track_count: nextCount(st.rightPlaylistMeta.track_count) }
            : st.rightPlaylistMeta,
      });
    };
    const delta = liked ? -1 : 1;
    adjustFavoriteCount(delta);
    const desiredLiked = !liked;
    try {
      if (isKugouProvider(provider)) {
        // 酷狗/概念版: 需要完整的歌曲对象来执行喜欢/取消喜欢
        // 从多个来源查找完整歌曲对象 (currentSong → playQueue → searchResults → 歌单列表 → 推荐)
        let song = get().currentSong;
        if (!song || song.id !== songId) {
          song = get().playQueue.find((s) => s.id === songId) || null;
        }
        if (!song) {
          song = get().searchResults.find((s) => s.id === songId) || null;
        }
        if (!song) {
          song = get().leftPlaylistTracks.find((s) => s.id === songId) || null;
        }
        if (!song) {
          song = get().rightPlaylistTracks.find((s) => s.id === songId) || null;
        }
        if (!song) {
          song = get().recommendSongs.find((s) => s.id === songId) || null;
        }
        if (!song) {
          song = get().artistSongs.find((s) => s.id === songId) || null;
        }
        if (!song) {
          console.warn("[Music] toggleLike: song not found in any list, using minimal object");
          // 构造最小歌曲对象，QQ音乐需要 mid，酷狗需要 hash
          song = { provider, id: songId, hash: songId, mid: songId, name: "", artist: "", artists: [], album: "", cover: "", duration: 0, fee: 0, playable: true, language: 0 };
        }
        const likeCmd = isKugouProvider(provider) ? "kugou_like_toggle" : "qq_like_toggle";
        await invoke(likeCmd, { song, like: desiredLiked, ...kugouProviderArg(provider) });
      } else if (provider === "qishui") {
        // 汽水只需 track id，不需要完整 Song 对象
        await invoke("qishui_like_toggle", { songId, like: desiredLiked });
      } else {
        await invoke("music_like", { id: songId, like: desiredLiked });
      }
    } catch (e) {
      // 回滚
      console.error("Toggle like failed:", e, "provider:", provider, "songId:", songId, "like:", !liked);
      if (provider === "qishui" && !notifyQishuiDepsMissing(e)) {
        set({ musicToast: { type: "warning", message: `汽水收藏失败：${String(e)}` } });
      }
      const rollback = new Set(get().likedSongIds);
      if (liked) {
        rollback.add(songId);
      } else {
        rollback.delete(songId);
      }
      set({ likedSongIds: rollback });
      adjustFavoriteCount(-delta);
    }
  },

  loadLyrics: async (songId) => {
    set({ loadingLyrics: true });
    try {
      const lyrics = await invoke<Lyrics>("music_lyric", { id: songId });
      set({ currentLyrics: lyrics });
      // 歌词到位后立刻补推一次 SMTC 状态：手机远程端的歌词走这份 LRC，
      // 暂停状态下没有 timeupdate 事件，不补推的话手机永远拿不到歌词
      pushSmtc(true);
      if (get().desktopLyricsVisible) {
        get().emitDesktopLyricsData();
      }
    } catch {
      set({ currentLyrics: null });
      if (get().desktopLyricsVisible) {
        get().emitDesktopLyricsData();
      }
    } finally {
      set({ loadingLyrics: false });
    }
  },

  loadLyricsForSong: async (song) => {
    // 本地导入歌曲：读取同目录的同名 .lrc 歌词文件
    if (song.provider === "local") {
      // 加载期间清空归属标记，避免用残留的旧歌词（切歌时 currentLyrics 不立即清空）误判布局
      set({ loadingLyrics: true, currentLyricsSongId: null });
      try {
        let hasLyric = false;
        const localPath = song._localPath || song.hash || "";
        if (localPath) {
          const lrcText = await invoke<string>("get_local_lyric", { path: localPath });
          if (lrcText && lrcText.trim()) {
            hasLyric = true;
            set({ currentLyrics: { lyric: lrcText }, currentLyricsSongId: song.id });
            // 歌词到位后立刻补推（同上：暂停状态无 timeupdate，手机端等不到）
            pushSmtc(true);
            if (get().desktopLyricsVisible) {
              get().emitDesktopLyricsData();
            }
          }
        }
        if (!hasLyric) {
          set({ currentLyrics: null, currentLyricsSongId: song.id });
          if (get().desktopLyricsVisible) {
            get().emitDesktopLyricsData();
          }
        }
        // 自愈：歌词文件在导入后被新增/删除时，同步歌曲标识并持久化
        if (hasLyric !== !!song._localHasLyric) {
          set((state) => {
            const st = state as { localSongs: Song[]; currentSong: Song | null };
            const nextLocal = st.localSongs.map((s) =>
              s.id === song.id ? { ...s, _localHasLyric: hasLyric } : s
            );
            const cur = st.currentSong;
            // 同步当前播放歌曲的标识：历史导入的歌曲首次播放时也能立即显示歌词面板
            return cur && cur.id === song.id
              ? { localSongs: nextLocal, currentSong: { ...cur, _localHasLyric: hasLyric } }
              : { localSongs: nextLocal };
          });
          try {
            const s = await getStore();
            await s.set("localSongs", get().localSongs.map(serializeLocalSong));
            await s.save();
          } catch (e) {
            console.error("Sync local lyric flag persist failed:", e);
          }
        }
      } catch {
        set({ currentLyrics: null });
        if (get().desktopLyricsVisible) {
          get().emitDesktopLyricsData();
        }
      } finally {
        set({ loadingLyrics: false });
      }
      return;
    }
    set({ loadingLyrics: true });
    try {
      const lyrics = isKugouProvider(song.provider)
        ? await invoke<Lyrics>("kugou_lyric", {
            hash: song.hash || song.id,
            albumAudioId: song.album_audio_id,
            duration: Math.floor(song.duration / 1000),
          })
        : song.provider === "qqmusic"
        ? await invoke<Lyrics>("qq_lyric", {
            mid: song.mid || song.id,
            id: song.id,
          })
        : song.provider === "migu"
        ? await invoke<Lyrics>("migu_lyric", {
            contentId: song.content_id || song.id,
            copyrightId: song.id,
          })
        : song.provider === "qishui"
        ? await invoke<Lyrics>("qishui_lyric", { id: song.id })
        : await invoke<Lyrics>("music_lyric", { id: song.id });
      set({ currentLyrics: lyrics });
      // 歌词到位后立刻补推一次 SMTC 状态（暂停时无 timeupdate 事件，必须主动推）
      pushSmtc(true);
      if (get().desktopLyricsVisible) {
        get().emitDesktopLyricsData();
      }
    } catch {
      set({ currentLyrics: null });
      if (get().desktopLyricsVisible) {
        get().emitDesktopLyricsData();
      }
    } finally {
      set({ loadingLyrics: false });
    }
  },

  loadComments: async (songId, page = 1) => {
    set({ loadingComments: true, commentError: "" });
    try {
      const result = await invoke<CommentPage>("music_song_comments", { id: songId, page, pageSize: 20 });
      // 分页时追加到已有列表（跳过已加载的 id），第一页直接替换
      set((state) => {
        if (page === 1 || !state.currentComments) {
          return { currentComments: result, loadingComments: false };
        }
        const seen = new Set(state.currentComments.comments.map((c) => c.comment_id));
        const merged = [...state.currentComments.comments, ...result.comments.filter((c) => !seen.has(c.comment_id))];
        return {
          currentComments: { ...result, comments: merged, hot_comments: state.currentComments.hot_comments },
          loadingComments: false,
        };
      });
    } catch (e) {
      console.error("[Music] loadComments failed:", e);
      set({ loadingComments: false, commentError: String(e) || "加载评论失败" });
    }
  },

  sendComment: async (songId, content) => {
    const trimmed = content.trim();
    if (!trimmed) return false;
    set({ sendingComment: true });
    try {
      await invoke("music_send_comment", { id: songId, content: trimmed });
      // 发送成功后刷新第一页，让新评论出现在列表
      await get().loadComments(songId, 1);
      return true;
    } catch (e) {
      console.error("[Music] sendComment failed:", e);
      return false;
    } finally {
      set({ sendingComment: false });
    }
  },

  clearComments: () => {
    set({ currentComments: null });
  },

  loadRecommendations: async () => {
    try {
      const provider = get().playbackSource;
      if (isKugouProvider(provider) || provider === "qqmusic") {
        // 酷狗/QQ 不显示推荐歌单 (QQ 推荐歌单接口受限, 与酷狗一致只显示榜单)
        set({ recommendations: [], recommendSongs: [], dailyRecommendPlaylists: [] });
      } else if (provider === "qishui") {
        // 汽水无推荐歌单接口：右侧面板改由「听歌模式」承担
        set({ recommendations: [], recommendSongs: [], dailyRecommendPlaylists: [] });
      } else if (provider === "migu") {
        // 咪咕: 歌单广场推荐 (填入 dailyRecommendPlaylists 由推荐区渲染)
        const playlists = await invoke<Playlist[]>("migu_recommend_playlists").catch(() => []);
        set({ recommendations: [], recommendSongs: [], dailyRecommendPlaylists: playlists });
      } else {
        const [songs, dailyPlaylists] = await Promise.all([
          invoke<Song[]>("music_recommend_songs").catch(() => []),
          invoke<Playlist[]>("music_recommend_resource").catch(() => []),
        ]);
        set({ recommendations: [], recommendSongs: songs, dailyRecommendPlaylists: dailyPlaylists });
      }
    } catch {
      // ignore
    }
  },

  loadOfficialCharts: async () => {
    // 酷狗/概念版: 加载酷狗官方排行榜
    if (isKugouProvider(get().playbackSource)) {
      try {
        const provider = get().playbackSource;
        const rawCharts = await invoke<Playlist[]>("kugou_rank_list", {
          ...kugouProviderArg(provider),
        }).catch(() => []);
        const charts = provider === "kugou_concept"
          ? rawCharts.map((c) => ({ ...c, provider: "kugou_concept" as MusicProvider }))
          : rawCharts;
        set({ officialCharts: charts });
        // 持久化缓存
        try {
          const s = await getStore();
          await s.set("officialCharts", charts);
          await s.save();
        } catch {}
      } catch {
        set({ officialCharts: [] });
      }
      return;
    }
    // QQ 音乐: 使用预设榜单 (榜单列表接口已失效, 后端返回实测可用的 topid)
    if (get().playbackSource === "qqmusic") {
      try {
        const charts = await invoke<Playlist[]>("qq_rank_list").catch(() => []);
        set({ officialCharts: charts });
        // 持久化缓存
        try {
          const s = await getStore();
          await s.set("officialCharts", charts);
          await s.save();
        } catch {}
      } catch {
        set({ officialCharts: [] });
      }
      return;
    }
    // 咪咕: 三个内置榜单 (热歌/新歌/原创)
    if (get().playbackSource === "migu") {
      try {
        const charts = await invoke<Playlist[]>("migu_rank_list").catch(() => []);
        set({ officialCharts: charts });
        try {
          const s = await getStore();
          await s.set("officialCharts", charts);
          await s.save();
        } catch {}
      } catch {
        set({ officialCharts: [] });
      }
      return;
    }
    const chartIds = [
      "3778678",      // 热歌榜
      "19723756",     // 飙升榜
      "3779629",      // 新歌榜
      "2884035",      // 原创榜
      "112504",       // 抖音排行榜
      "6723173524",   // 网络热歌榜
      "5453912201",   // VIP热歌榜
      "6886768100",   // 中文DJ榜
      "1978921795",   // 电音榜
      "2809513713",   // 说唱榜
      "71384707",     // 古典榜
    ];
    const chartNames = [
      "热歌榜", "飙升榜", "新歌榜", "原创榜",
      "抖音排行榜", "网络热歌榜", "VIP热歌榜", "中文DJ榜",
      "电音榜", "说唱榜", "古典榜",
    ];
    try {
      const results = await Promise.all(
        chartIds.map((id) =>
          invoke<Playlist>("music_playlist_detail", { id })
            .catch(() => ({
              provider: "netease" as const,
              id,
              name: chartNames[chartIds.indexOf(id)] || "",
              cover: "",
              track_count: 0,
              creator: "网易云音乐",
              subscribed: false,
            }))
        )
      );
      set({ officialCharts: results });
      // 持久化缓存
      try {
        const s = await getStore();
        await s.set("officialCharts", results);
        await s.save();
      } catch {}
    } catch {}
  },

  togglePlaylistSubscribe: async (playlistId, currentSubscribed) => {
    const newSubscribed = !currentSubscribed;
    try {
      await invoke("music_playlist_subscribe", { id: playlistId, subscribe: newSubscribed });
      // 刷新我的歌单列表
      await get().loadUserPlaylists();
      // 获取已收藏的歌单 ID 集合，同步到所有列表
      const subscribedIds = new Set(get().userPlaylists.filter((pl) => pl.subscribed).map((pl) => pl.id));
      set((state) => ({
        playlistSearchResults: state.playlistSearchResults.map((pl) =>
          ({ ...pl, subscribed: subscribedIds.has(pl.id) })
        ),
        recommendations: state.recommendations.map((pl) =>
          ({ ...pl, subscribed: subscribedIds.has(pl.id) })
        ),
        dailyRecommendPlaylists: state.dailyRecommendPlaylists.map((pl) =>
          ({ ...pl, subscribed: subscribedIds.has(pl.id) })
        ),
        officialCharts: state.officialCharts.map((pl) =>
          ({ ...pl, subscribed: subscribedIds.has(pl.id) })
        ),
        leftPlaylistMeta: state.leftPlaylistMeta?.id === playlistId
          ? { ...state.leftPlaylistMeta, subscribed: newSubscribed } : state.leftPlaylistMeta,
        rightPlaylistMeta: state.rightPlaylistMeta?.id === playlistId
          ? { ...state.rightPlaylistMeta, subscribed: newSubscribed } : state.rightPlaylistMeta,
      }));
    } catch (e) {
      console.error("Playlist subscribe failed:", e);
    }
  },
}));
