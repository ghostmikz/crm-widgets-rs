pub const NAMES: [&str; 6] = ["Ocean", "Midnight", "Paper", "Glass", "Forest", "Violet"];

pub struct Palette {
    pub bg: u32, pub header: u32, pub header_text: u32, pub header_sub: u32, pub hover: u32,
    pub text: u32, pub sub: u32, pub line: u32, pub track: u32, pub accent: u32, pub accent_soft: u32,
    pub good: u32, pub warn: u32, pub bad: u32, pub idle: u32, pub chip: u32, pub row_hover: u32,
}

pub fn get(name: &str) -> Palette {
    match name {
        "Midnight" => Palette { bg: 0xFF141A24, header: 0xFF1C2432, header_text: 0xFFE8EDF7, header_sub: 0xFF8EA0BF, hover: 0x22FFFFFF, text: 0xFFE8EDF7, sub: 0xFF8D99AE, line: 0xFF253043, track: 0xFF253043, accent: 0xFF5B9BFF, accent_soft: 0xFF2F4C7D, good: 0xFF3DD68C, warn: 0xFFFFB547, bad: 0xFFFF6B6B, idle: 0xFF4A5568, chip: 0xFF1F2838, row_hover: 0xFF1B2330 },
        "Paper" => Palette { bg: 0xFFFBFAF7, header: 0xFFF1EEE7, header_text: 0xFF1D1D1F, header_sub: 0xFF86868B, hover: 0x14000000, text: 0xFF1D1D1F, sub: 0xFF7A7A80, line: 0xFFECEAE4, track: 0xFFE9E6DF, accent: 0xFFE8590C, accent_soft: 0xFFF6C3A5, good: 0xFF2F9E44, warn: 0xFFD9822B, bad: 0xFFC92A2A, idle: 0xFFCFCBC2, chip: 0xFFF0EDE6, row_hover: 0xFFF3F1EC },
        "Glass" => Palette { bg: 0xFF1A2130, header: 0xFF141A26, header_text: 0xFFFFFFFF, header_sub: 0xFFB8C4D8, hover: 0x26FFFFFF, text: 0xFFF2F5FA, sub: 0xFFA9B4C6, line: 0xFF2C3445, track: 0xFF323A4B, accent: 0xFF7CC4FF, accent_soft: 0xFF3D6A92, good: 0xFF5EE0A0, warn: 0xFFFFC56B, bad: 0xFFFF8A8A, idle: 0xFF5C6678, chip: 0xFF262E3E, row_hover: 0xFF222A39 },
        "Forest" => Palette { bg: 0xFFFFFFFF, header: 0xFF0F7B5F, header_text: 0xFFFFFFFF, header_sub: 0xFFBFE6D8, hover: 0x33FFFFFF, text: 0xFF12302A, sub: 0xFF5E7570, line: 0xFFE3EFEA, track: 0xFFE3EFEA, accent: 0xFF0F8A6A, accent_soft: 0xFF9FD6C3, good: 0xFF2E9E5B, warn: 0xFFD98A1E, bad: 0xFFD64545, idle: 0xFFC7D6D0, chip: 0xFFEAF5F1, row_hover: 0xFFF2F8F6 },
        "Violet" => Palette { bg: 0xFFFFFFFF, header: 0xFF6741D9, header_text: 0xFFFFFFFF, header_sub: 0xFFD9CCFF, hover: 0x33FFFFFF, text: 0xFF221A3B, sub: 0xFF716A85, line: 0xFFECE7F7, track: 0xFFECE7F7, accent: 0xFF6741D9, accent_soft: 0xFFC3B2F5, good: 0xFF2E9E5B, warn: 0xFFE08A1E, bad: 0xFFD64545, idle: 0xFFD3CCE3, chip: 0xFFF3EFFC, row_hover: 0xFFF7F4FD },
        _ => Palette { bg: 0xFFFFFFFF, header: 0xFF1F5FD6, header_text: 0xFFFFFFFF, header_sub: 0xFFCFE0FF, hover: 0x33FFFFFF, text: 0xFF14213D, sub: 0xFF6B7689, line: 0xFFE6ECF5, track: 0xFFE6ECF5, accent: 0xFF1F5FD6, accent_soft: 0xFF9DBCF2, good: 0xFF2E9E5B, warn: 0xFFE08A1E, bad: 0xFFD64545, idle: 0xFFC3CCD9, chip: 0xFFEEF3FB, row_hover: 0xFFF3F6FB },
    }
}
