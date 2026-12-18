import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "path";

export default defineConfig(async () => ({
  plugins: [
    react({
      jsxImportSource: "@emotion/react",
      babel: {
        plugins: ["@emotion/babel-plugin"],
      },
    }),
  ],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
  build: {
    // Tauri/WebView2 下部分小体积图片以内联 data URL 形式会加载失败；
    // 统一输出为独立资源，保证品牌 Logo 和工具图标稳定显示。
    assetsInlineLimit: 0,
    // 打包时不再额外计算每个产物的 gzip 体积，减少无意义的压缩统计耗时。
    reportCompressedSize: false,
  },
  clearScreen: false,
  server: {
    port: 47829,
    host: "127.0.0.1",
    strictPort: true,
    watch: {
      // 这些目录是构建产物 / 其它 Rust 工程，不需要热更新监听。
      // 尤其 dist 与临时构建目录：dev 期间往里写文件再删除，会让 chokidar
      // 抛 EBUSY（resource busy or locked）并直接终止 tauri dev。
      ignored: [
        "**/src-tauri/**",
        "**/dist/**",
        "**/.verify-build*/**",
        "**/installer/**",
        "**/uninstaller/**",
      ],
    },
  },
}));
