use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub const PEGAR_ITEM: u32 = WM_APP + 1;

pub const FORMATO_TEXTO: &str = "CF_UNICODETEXT";
pub const FORMATO_ARCHIVOS: &str = "CF_HDROP";
pub const FORMATO_DIBV5: &str = "CF_DIBV5";
pub const FORMATO_DIB: &str = "CF_DIB";
pub const FORMATO_HTML: &str = "HTML Format";
pub const FORMATO_RTF: &str = "Rich Text Format";
pub const FORMATO_PNG: &str = "PNG";

pub const ANCHO_DEL_PANEL: f32 = 352.0;
pub const ALTO_DEL_PANEL: f32 = 400.0;
pub const ITEMS_EN_EL_PANEL: i64 = 50;
