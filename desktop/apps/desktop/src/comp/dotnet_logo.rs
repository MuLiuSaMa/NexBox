//! dotnet-logo.tsx. OWNER: Tools agent. Keep `dotnet_logo` signature unchanged.
//! 1:1 vector port of `src/components/dotnet-logo.tsx` (.NET 官方字标：紫色圆角底 + 白色 ".NET").

use rune::{icon, Icon, El};
use crate::state::AppState;

static DOTNET_LOGO_ICON: Icon = Icon::svg(
    "DotnetLogo",
    r##"<svg viewBox="0 0 24 24"><rect width="24" height="24" rx="5" fill="#512BD4" /><g transform="translate(2.64 2.693) scale(0.78)" fill="#FFFFFF"><path d="M24 8.77h-2.468v7.565h-1.425V8.77h-2.462V7.53H24zm-6.852 7.565h-4.821V7.53h4.63v1.24h-3.205v2.494h2.953v1.234h-2.953v2.604h3.396zm-6.708 0H8.882L4.78 9.863a2.896 2.896 0 0 1-.258-.51h-.036c.032.189.048.592.048 1.21v5.772H3.157V7.53h1.659l3.965 6.32c.167.261.275.442.323.54h.024c-.04-.233-.06-.629-.06-1.185V7.529h1.372zm-8.703-.693a.868.829 0 0 1-.869.829.868.829 0 0 1-.868-.83.868.829 0 0 1 .868-.828.868.829 0 0 1 .869.829Z" /></g></svg>"##,
);

/// `.NET` 官方字标：`viewBox="0 0 24 24"` 等比缩放到 `size × size`。
pub fn dotnet_logo(size: f32, s: &AppState) -> El {
    let _ = s;
    icon(&DOTNET_LOGO_ICON, size)
}
