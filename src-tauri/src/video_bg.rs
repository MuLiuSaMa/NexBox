/// 打开原生文件对话框选择视频文件，返回绝对路径
#[tauri::command]
pub fn pick_video_file() -> Result<Option<String>, String> {
    let file = rfd::FileDialog::new()
        .add_filter("视频文件 (mp4/webm)", &["mp4", "webm"])
        .pick_file();

    Ok(file.map(|p| p.to_string_lossy().to_string()))
}

/// 打开原生文件对话框选择背景图片，读取为 data URL 供自定义背景直接使用
#[tauri::command]
pub fn pick_image_background() -> Result<Option<String>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let Some(file) = rfd::FileDialog::new()
        .set_title("选择背景图片")
        .add_filter("图片文件", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
        .pick_file()
    else {
        return Ok(None);
    };

    let ext = file
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        _ => return Err("不支持的图片格式，请选择 PNG、JPG、WEBP、BMP 或 GIF".to_string()),
    };
    let bytes = std::fs::read(&file).map_err(|error| format!("读取背景图片失败: {error}"))?;
    Ok(Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes))))
}
