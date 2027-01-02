//! Key and virtual-key mapping. Implemented by the runner track.
use windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW;

/// Virtual-key map shared by hardware and background input dispatch.
pub const VK_MAP: &[(&str, u16)] = &[
    ("enter", 0x0D),
    ("return", 0x0D),
    ("tab", 0x09),
    ("esc", 0x1B),
    ("escape", 0x1B),
    ("space", 0x20),
    ("backspace", 0x08),
    ("delete", 0x2E),
    ("up", 0x26),
    ("down", 0x28),
    ("left", 0x25),
    ("right", 0x27),
    ("shift", 0x10),
    ("ctrl", 0x11),
    ("control", 0x11),
    ("alt", 0x12),
    ("f1", 0x70),
    ("f2", 0x71),
    ("f3", 0x72),
    ("f4", 0x73),
    ("f5", 0x74),
    ("f6", 0x75),
    ("f7", 0x76),
    ("f8", 0x77),
    ("f9", 0x78),
    ("f10", 0x79),
    ("f11", 0x7A),
    ("f12", 0x7B),
];

/// Virtual keys that require the extended-key flag in SendInput.
pub const EXTENDED_VKS: &[u16] = &[0x26, 0x28, 0x25, 0x27, 0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22];

pub fn map_virtual_key(key: &str) -> Option<u16> {
    let key = key.trim().to_lowercase();
    VK_MAP
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, vk)| *vk)
}

pub fn is_extended_vk(vk: u16) -> bool {
    EXTENDED_VKS.contains(&vk)
}

pub fn resolve_vk(key: &str) -> Option<u16> {
    let key = key.trim().to_lowercase();
    if let Some(vk) = map_virtual_key(&key) {
        return Some(vk);
    }
    let mut chars = key.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let code = first as u32;
    if code > u16::MAX as u32 {
        return None;
    }
    // PORT NOTE: VkKeyScanW maps layout-dependent printable keys to their VK.
    let result = unsafe { VkKeyScanW(code as u16) };
    if result == -1 {
        None
    } else {
        Some((result as u16) & 0xFF)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_known_keys() {
        assert_eq!(map_virtual_key("enter"), Some(0x0D));
        assert_eq!(map_virtual_key("F12"), Some(0x7B));
        assert_eq!(map_virtual_key("control"), Some(0x11));
        assert_eq!(map_virtual_key("unknown"), None);
    }

    #[test]
    fn extended_keys_match_expected_set() {
        for vk in [
            0x26u16, 0x28, 0x25, 0x27, 0x2E, 0x2D, 0x24, 0x23, 0x21, 0x22,
        ] {
            assert!(is_extended_vk(vk));
        }
        assert!(!is_extended_vk(0x0D));
    }

    #[test]
    fn resolves_printable_characters() {
        assert_eq!(resolve_vk("a"), Some(0x41));
        assert_eq!(resolve_vk("Enter"), Some(0x0D));
        assert_eq!(resolve_vk(""), None);
    }
}
