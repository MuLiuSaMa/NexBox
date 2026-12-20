import type { CSSProperties } from "react";

interface DotnetLogoProps {
  size?: number;
  className?: string;
  style?: CSSProperties;
}

/**
 * .NET 官方字标（紫色圆角底 + 白色 ".NET"）。
 * 内置工具卡片与全局搜索列表共用；className 透传给 svg，便于外层用 Chakra Icon 的 boxSize 控制尺寸。
 */
export function DotnetLogo({ size = 24, className, style }: DotnetLogoProps) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      className={className}
      style={{ display: "block", flexShrink: 0, ...style }}
      aria-hidden="true"
    >
      <rect width="24" height="24" rx="5" fill="#512BD4" />
      <g transform="translate(2.64 2.693) scale(0.78)" fill="#FFFFFF">
        <path d="M24 8.77h-2.468v7.565h-1.425V8.77h-2.462V7.53H24zm-6.852 7.565h-4.821V7.53h4.63v1.24h-3.205v2.494h2.953v1.234h-2.953v2.604h3.396zm-6.708 0H8.882L4.78 9.863a2.896 2.896 0 0 1-.258-.51h-.036c.032.189.048.592.048 1.21v5.772H3.157V7.53h1.659l3.965 6.32c.167.261.275.442.323.54h.024c-.04-.233-.06-.629-.06-1.185V7.529h1.372zm-8.703-.693a.868.829 0 0 1-.869.829.868.829 0 0 1-.868-.83.868.829 0 0 1 .868-.828.868.829 0 0 1 .869.829Z" />
      </g>
    </svg>
  );
}
