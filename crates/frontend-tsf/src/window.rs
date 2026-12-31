//! What easime's own windows share (Windows): the class they are made from,
//! and drawing text and areas with GDI. Everything made here is freed again:
//! the service lives as long as the application it types in.

use crate::theme::colorref;
use ime_core::Language;
use ime_session::Rgb;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DeleteDC, DeleteObject,
    DrawTextW, FF_DONTCARE, FONT_WEIGHT, FillRect, GetTextExtentPoint32W, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, SRCCOPY, SelectObject, SetTextColor,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleHandleExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, RegisterClassExW, UnregisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW,
};
use windows::core::{PCWSTR, w};

/// A window procedure.
type Procedure = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// This DLL's own module handle (a handle found from an address in it): its
/// file name differs, the installer renames it.
fn own_module() -> Option<HMODULE> {
    let mut module = HMODULE::default();
    // SAFETY: an address inside this DLL; the reference count is left alone.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(own_module as *const () as *const u16),
            &mut module,
        )
    }
    .ok()?;
    Some(module)
}

/// A class of easime's windows.
pub(crate) struct Class {
    pub name: PCWSTR,
    pub procedure: Procedure,
}

impl Class {
    /// A window of this class, not shown and without a size yet.
    pub fn window(
        &self,
        extended: WINDOW_EX_STYLE,
        style: WINDOW_STYLE,
        parent: Option<HWND>,
    ) -> Option<HWND> {
        // Another thread that has just closed its last window may take the class
        // away between the two calls: once more, then.
        (0..3).find_map(|_| self.try_window(extended, style, parent))
    }

    fn try_window(
        &self,
        extended: WINDOW_EX_STYLE,
        style: WINDOW_STYLE,
        parent: Option<HWND>,
    ) -> Option<HWND> {
        let instance = own_module()?;
        let description = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(self.procedure),
            hInstance: instance.into(),
            lpszClassName: self.name,
            ..WNDCLASSEXW::default()
        };
        // SAFETY: registering and creating a window of our own class; the names
        // are constants. Registering twice fails harmlessly: the class exists.
        unsafe {
            RegisterClassExW(&description);
            CreateWindowExW(
                extended,
                self.name,
                w!("easime"),
                style,
                0,
                0,
                0,
                0,
                parent,
                None,
                Some(instance.into()),
                None,
            )
            .ok()
        }
    }

    /// Take the class away. It points into this DLL, which may be unloaded
    /// after the last service goes. It fails while another thread's window
    /// still uses it, and that thread takes it then.
    pub fn unregister(&self) {
        if let Some(instance) = own_module() {
            // SAFETY: the class name is a constant.
            unsafe {
                let _ = UnregisterClassW(self.name, Some(instance.into()));
            }
        }
    }
}

/// A font that has the glyphs of the language in its own shapes, by the names
/// Windows ships with.
pub(crate) fn face_name(language: Language) -> PCWSTR {
    match language {
        Language::Korean => w!("Malgun Gothic"),
        Language::Japanese => w!("Yu Gothic UI"),
        Language::ChineseSimplified => w!("Microsoft YaHei UI"),
        Language::ChineseTraditional => w!("Microsoft JhengHei UI"),
        Language::English => w!("Segoe UI"),
    }
}

/// A font, deleted when dropped.
pub(crate) struct Font(HFONT);

impl Font {
    /// The font of `language`, `height` pixels high.
    pub fn new(language: Language, height: i32, weight: FONT_WEIGHT) -> Self {
        // SAFETY: plain numbers and a constant name.
        Self(unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                weight.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                FF_DONTCARE.0 as u32,
                face_name(language),
            )
        })
    }

    /// Do `work` with this font on `dc`, which has the font it had again after.
    pub fn on<R>(&self, dc: HDC, work: impl FnOnce() -> R) -> R {
        // SAFETY: a live device context and font.
        let previous = unsafe { SelectObject(dc, HGDIOBJ(self.0.0)) };
        let result = work();
        // SAFETY: as above.
        unsafe { SelectObject(dc, previous) };
        result
    }

    /// The width of `text` on `dc`.
    pub fn width(&self, dc: HDC, text: &str) -> i32 {
        // An empty slice's pointer is not an address Windows may read: an empty
        // footer (the reading alone, `Candidates::reading`) took Excel down with
        // an access violation (2026-12-04). Nothing to measure anyway.
        if text.is_empty() {
            return 0;
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        self.on(dc, || {
            // SAFETY: a live device context; the text lives for the call.
            unsafe {
                let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            }
        });
        size.cx
    }

    /// Draw `text` in `area` the way `format` says.
    pub fn draw(&self, dc: HDC, text: &str, area: RECT, color: Rgb, format: DRAW_TEXT_FORMAT) {
        // As in `width`: never hand Windows an empty slice. Nor is there
        // anything to draw where something longer left no room.
        if text.is_empty() || area.left >= area.right {
            return;
        }
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let mut area = area;
        self.on(dc, || {
            // SAFETY: a live device context; the text and area live for the call.
            unsafe {
                SetTextColor(dc, colorref(color));
                DrawTextW(dc, &mut text, &mut area, format);
            }
        });
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: made by `new`, and no longer selected: `on` puts back what was.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}

/// Fill `area` with `color`.
pub(crate) fn fill(dc: HDC, area: RECT, color: Rgb) {
    // SAFETY: a live device context; the brush is freed here.
    unsafe {
        let brush = CreateSolidBrush(colorref(color));
        FillRect(dc, &area, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// Let `paint` draw `width` by `height` pixels out of sight and put them on
/// `dc` in one go: a window that is drawn again with every key must not be
/// seen half drawn. Without the memory for that it draws on `dc` itself.
pub(crate) fn buffered(dc: HDC, width: i32, height: i32, paint: impl FnOnce(HDC)) {
    if width <= 0 || height <= 0 {
        return;
    }
    // SAFETY: a live device context; what is made here is put back and freed.
    unsafe {
        let memory = CreateCompatibleDC(Some(dc));
        let bitmap = CreateCompatibleBitmap(dc, width, height);
        let previous = if memory.is_invalid() || bitmap.is_invalid() {
            HGDIOBJ::default()
        } else {
            SelectObject(memory, HGDIOBJ(bitmap.0))
        };
        if previous.is_invalid() {
            paint(dc);
        } else {
            paint(memory);
            let _ = BitBlt(dc, 0, 0, width, height, Some(memory), 0, 0, SRCCOPY);
            SelectObject(memory, previous);
        }
        if !bitmap.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        if !memory.is_invalid() {
            let _ = DeleteDC(memory);
        }
    }
}
