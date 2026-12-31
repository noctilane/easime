//! Typing through the real TSF: an application is simulated by a thread manager
//! with a document (a text store that holds a string), easime's DLL is
//! registered and activated for this process like Windows does it, and keys are
//! sent through `ITfKeystrokeMgr` the way TSF-aware applications do (ask with
//! `TestKeyDown`, act with `KeyDown`). What lands in the document is what a
//! user would see.
//!
//! The DLL is built by `cargo build -p frontend-tsf` (the CI does that first and
//! sets `EASIME_REQUIRE_DLL`); without it this test says so and skips.

#![cfg(windows)]

use frontend_tsf::{keyboard, mode, profiles, registration, service::document_kind};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    E_FAIL, E_NOTIMPL, E_UNEXPECTED, HWND, LPARAM, POINT, RECT, S_OK, WPARAM,
};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, FORMATETC,
    IDataObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayoutList, GetKeyboardState, HKL, KLF_NOTELLSHELL, LoadKeyboardLayoutW, SetFocus,
    SetKeyboardState,
};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_DisplayAttributeMgr, CLSID_TF_InputProcessorProfiles,
    CLSID_TF_ThreadMgr, GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED,
    GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION, GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,
    GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT, GUID_LBI_INPUTMODE, GUID_PROP_ATTRIBUTE,
    GUID_TFCAT_TIP_KEYBOARD, IEnumITfCompositionView, ITextStoreACP, ITextStoreACP_Impl,
    ITextStoreACPSink, ITfCandidateListUIElement, ITfCandidateListUIElementBehavior,
    ITfCategoryMgr, ITfCompartmentMgr, ITfCompositionView, ITfContext, ITfContextComposition,
    ITfContextOwnerCompositionServices, ITfDisplayAttributeMgr, ITfDocumentMgr, ITfEditSession,
    ITfEditSession_Impl, ITfFnConfigure, ITfFunction, ITfInputProcessorProfileMgr,
    ITfInputProcessorProfiles, ITfKeystrokeMgr, ITfLangBarItemButton, ITfLangBarItemMgr, ITfMenu,
    ITfMenu_Impl, ITfRange, ITfSource, ITfThreadMgr, ITfUIElementMgr, ITfUIElementSink,
    ITfUIElementSink_Impl, TEXT_STORE_LOCK_FLAGS, TF_ATTR_TARGET_CONVERTED,
    TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DISPLAYATTRIBUTE, TF_ES_READ, TF_ES_SYNC,
    TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_ENABLEPROFILE,
    TF_IPPMF_FORPROCESS, TF_LANGBARITEMINFO, TF_LBI_CLK_LEFT, TF_LBI_CLK_RIGHT,
    TF_LBI_STYLE_SHOWNINTRAY, TF_LBMENUF_RADIOCHECKED, TF_LBMENUF_SEPARATOR, TF_LS_DOT,
    TF_PROFILETYPE_INPUTPROCESSOR, TF_SS_TRANSITORY, TS_AE_END, TS_ATTRVAL, TS_E_SYNCHRONOUS,
    TS_LF_SYNC, TS_RT_PLAIN, TS_RUNINFO, TS_S_ASYNC, TS_SELECTION_ACP, TS_SELECTIONSTYLE,
    TS_SS_NOHIDDENTEXT, TS_SS_TRANSITORY, TS_STATUS, TS_TEXTCHANGE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyIcon, DestroyWindow, DispatchMessageW, FindWindowW, GetClientRect,
    GetWindowRect, IsWindowVisible, MSG, PM_REMOVE, PeekMessageW, PostMessageW, SendMessageW,
    SetForegroundWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CANCELMODE, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{
    BOOL, ComObject, GUID, HRESULT, IUnknown, Interface, OutRef, PCWSTR, PWSTR, Ref, Result,
    implement, w,
};

/// `frontend_tsf.dll` in the profile folder of this build
/// (`target[/<triple>]/<profile>/frontend_tsf.dll`).
///
/// Where the test program itself sits inside that folder has moved: it used
/// to run from `deps`, and a newer Cargo runs it from
/// `build/frontend-tsf/<hash>/out` instead, so counting a fixed number of
/// folders up from the program no longer lands in the profile folder
/// (that is what broke this test in CI, with the code itself unchanged).
/// Walking up from the program and looking in each folder finds the DLL in
/// either layout. The walk stops at `target`: the first DLL found is this
/// build's, because for a target-triple build the profile folder comes
/// before the triple folder and `target` itself, and a DLL left somewhere
/// above the target folder is never picked up by mistake.
fn dll() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    for folder in exe.ancestors().skip(1) {
        let candidate = folder.join("frontend_tsf.dll");
        if candidate.is_file() {
            return Some(candidate);
        }
        if folder.file_name() == Some(std::ffi::OsStr::new("target")) {
            break;
        }
    }
    None
}

fn regsvr32(dll: &PathBuf, unregister: bool) -> bool {
    let mut command = Command::new("regsvr32.exe");
    command.arg("/s");
    if unregister {
        command.arg("/u");
    }
    command
        .arg(dll)
        .status()
        .is_ok_and(|status| status.success())
}

/// What the application's text field holds: UTF-16 text and a selection, plus
/// a note of every call TSF made, to read when something goes wrong.
#[derive(Default)]
struct Field {
    text: Vec<u16>,
    selection: (i32, i32),
    /// Whether the selection was set as an interim character (the Korean
    /// syllable being composed).
    interim: bool,
    trace: Vec<String>,
}

impl Field {
    fn string(&self) -> String {
        String::from_utf16_lossy(&self.text)
    }

    /// The application inserts text at the cursor itself (a key it was given).
    fn insert(&mut self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let (start, end) = self.selection;
        self.text
            .splice(start as usize..end as usize, wide.iter().copied());
        let at = start + wide.len() as i32;
        self.selection = (at, at);
        self.interim = false;
    }

    /// The application deletes the character before the cursor.
    fn backspace(&mut self) {
        let (start, end) = self.selection;
        if start == end && start > 0 {
            self.text.remove(start as usize - 1);
            self.selection = (start - 1, start - 1);
        } else if start != end {
            self.text.drain(start as usize..end as usize);
            self.selection = (start, start);
        }
    }
}

/// A text store (what an application gives TSF to edit its text) over a
/// [`Field`]: the smallest one that lets TSF compose in it. Calls TSF should
/// not need answer "not implemented".
#[implement(ITextStoreACP)]
struct TextStore {
    field: Rc<RefCell<Field>>,
    static_flags: Rc<Cell<u32>>,
    sink: RefCell<Option<ITextStoreACPSink>>,
    locked: Cell<bool>,
}

impl TextStore {
    fn note(&self, call: impl FnOnce() -> String) {
        self.field.borrow_mut().trace.push(call());
    }
}

#[allow(non_snake_case)]
impl ITextStoreACP_Impl for TextStore_Impl {
    fn AdviseSink(&self, riid: *const GUID, punk: Ref<IUnknown>, mask: u32) -> Result<()> {
        self.note(|| format!("AdviseSink mask={mask:#x}"));
        // SAFETY: TSF passes a valid IID.
        if unsafe { *riid } != ITextStoreACPSink::IID {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        *self.sink.borrow_mut() = Some(punk.ok()?.cast()?);
        Ok(())
    }

    fn UnadviseSink(&self, _punk: Ref<IUnknown>) -> Result<()> {
        self.note(|| "UnadviseSink".into());
        *self.sink.borrow_mut() = None;
        Ok(())
    }

    fn RequestLock(&self, flags: u32) -> Result<HRESULT> {
        self.note(|| format!("RequestLock {flags:#x}"));
        let sink = self.sink.borrow().clone().ok_or(E_UNEXPECTED)?;
        if self.locked.get() {
            // Already locked: only an asynchronous request can wait.
            return Ok(if flags & TS_LF_SYNC != 0 {
                TS_E_SYNCHRONOUS
            } else {
                TS_S_ASYNC
            });
        }
        self.locked.set(true);
        // SAFETY: the sink is alive.
        let granted = unsafe { sink.OnLockGranted(TEXT_STORE_LOCK_FLAGS(flags & !TS_LF_SYNC)) };
        self.locked.set(false);
        Ok(match granted {
            Ok(()) => S_OK,
            Err(e) => e.code(),
        })
    }

    fn GetStatus(&self) -> Result<TS_STATUS> {
        Ok(TS_STATUS {
            dwStaticFlags: self.static_flags.get(),
            ..TS_STATUS::default()
        })
    }

    fn QueryInsert(
        &self,
        start: i32,
        end: i32,
        _cch: u32,
        result_start: *mut i32,
        result_end: *mut i32,
    ) -> Result<()> {
        // SAFETY: TSF passes valid pointers.
        unsafe {
            *result_start = start;
            *result_end = end;
        }
        Ok(())
    }

    fn GetSelection(
        &self,
        _index: u32,
        count: u32,
        selection: *mut TS_SELECTION_ACP,
        fetched: *mut u32,
    ) -> Result<()> {
        let (start, end) = self.field.borrow().selection;
        self.note(|| format!("GetSelection -> {start},{end}"));
        // SAFETY: TSF passes room for `count` selections.
        unsafe {
            if count >= 1 {
                *selection = TS_SELECTION_ACP {
                    acpStart: start,
                    acpEnd: end,
                    style: TS_SELECTIONSTYLE {
                        ase: TS_AE_END,
                        fInterimChar: false.into(),
                    },
                };
                *fetched = 1;
            } else {
                *fetched = 0;
            }
        }
        Ok(())
    }

    fn SetSelection(&self, count: u32, selection: *const TS_SELECTION_ACP) -> Result<()> {
        if count >= 1 {
            // SAFETY: TSF passes `count` selections.
            let selection = unsafe { *selection };
            let interim = selection.style.fInterimChar.as_bool();
            self.note(|| {
                format!(
                    "SetSelection {},{} interim={interim}",
                    selection.acpStart, selection.acpEnd
                )
            });
            let mut field = self.field.borrow_mut();
            field.selection = (selection.acpStart, selection.acpEnd);
            field.interim = interim;
        }
        Ok(())
    }

    fn GetText(
        &self,
        start: i32,
        end: i32,
        plain: PWSTR,
        plain_wanted: u32,
        plain_returned: *mut u32,
        runs: *mut TS_RUNINFO,
        runs_wanted: u32,
        runs_returned: *mut u32,
        next: *mut i32,
    ) -> Result<()> {
        let field = self.field.borrow();
        let length = field.text.len();
        let end = if end < 0 {
            length
        } else {
            (end as usize).min(length)
        };
        let start = (start.max(0) as usize).min(end);
        let count = (end - start).min(plain_wanted as usize);
        // SAFETY: TSF passes buffers of the sizes it says.
        unsafe {
            if plain_wanted > 0 && !plain.is_null() {
                std::ptr::copy_nonoverlapping(field.text[start..].as_ptr(), plain.0, count);
            }
            *plain_returned = count as u32;
            if runs_wanted > 0 && !runs.is_null() {
                *runs = TS_RUNINFO {
                    uCount: count as u32,
                    r#type: TS_RT_PLAIN,
                };
                *runs_returned = 1;
            } else {
                *runs_returned = 0;
            }
            *next = (start + count) as i32;
        }
        Ok(())
    }

    fn SetText(
        &self,
        _flags: u32,
        start: i32,
        end: i32,
        text: &PCWSTR,
        cch: u32,
    ) -> Result<TS_TEXTCHANGE> {
        let wide = if cch == 0 || text.is_null() {
            &[]
        } else {
            // SAFETY: TSF passes `cch` UTF-16 units.
            unsafe { std::slice::from_raw_parts(text.0, cch as usize) }
        };
        let mut field = self.field.borrow_mut();
        field.trace.push(format!(
            "SetText {start}..{end} {:?}",
            String::from_utf16_lossy(wide)
        ));
        field
            .text
            .splice(start as usize..end as usize, wide.iter().copied());
        let new_end = start + cch as i32;
        let (selection_start, selection_end) = field.selection;
        // Keep the cursor where it was relative to the text after the change.
        let shift = |position: i32| {
            if position >= end {
                position + cch as i32 - (end - start)
            } else if position > start {
                new_end
            } else {
                position
            }
        };
        field.selection = (shift(selection_start), shift(selection_end));
        Ok(TS_TEXTCHANGE {
            acpStart: start,
            acpOldEnd: end,
            acpNewEnd: new_end,
        })
    }

    fn GetFormattedText(&self, _start: i32, _end: i32) -> Result<IDataObject> {
        Err(E_NOTIMPL.into())
    }

    fn GetEmbedded(
        &self,
        _pos: i32,
        _service: *const GUID,
        _riid: *const GUID,
    ) -> Result<IUnknown> {
        Err(E_NOTIMPL.into())
    }

    fn QueryInsertEmbedded(
        &self,
        _service: *const GUID,
        _format: *const FORMATETC,
    ) -> Result<BOOL> {
        Ok(false.into())
    }

    fn InsertEmbedded(
        &self,
        _flags: u32,
        _start: i32,
        _end: i32,
        _object: Ref<IDataObject>,
    ) -> Result<TS_TEXTCHANGE> {
        Err(E_NOTIMPL.into())
    }

    fn InsertTextAtSelection(
        &self,
        flags: u32,
        text: &PCWSTR,
        cch: u32,
        start: *mut i32,
        end: *mut i32,
        change: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        let (selection_start, selection_end) = self.field.borrow().selection;
        self.note(|| format!("InsertTextAtSelection flags={flags:#x} cch={cch}"));
        if flags & windows::Win32::UI::TextServices::TS_IAS_QUERYONLY != 0 {
            // SAFETY: TSF passes valid pointers.
            unsafe {
                if !start.is_null() {
                    *start = selection_start;
                }
                if !end.is_null() {
                    *end = selection_end;
                }
            }
            return Ok(());
        }
        let wide = if cch == 0 || text.is_null() {
            &[]
        } else {
            // SAFETY: TSF passes `cch` UTF-16 units.
            unsafe { std::slice::from_raw_parts(text.0, cch as usize) }
        };
        let mut field = self.field.borrow_mut();
        field.text.splice(
            selection_start as usize..selection_end as usize,
            wide.iter().copied(),
        );
        let new_end = selection_start + cch as i32;
        field.selection = (new_end, new_end);
        // SAFETY: TSF passes valid pointers (`change` may be null).
        unsafe {
            if !start.is_null() {
                *start = selection_start;
            }
            if !end.is_null() {
                *end = new_end;
            }
            if !change.is_null() {
                *change = TS_TEXTCHANGE {
                    acpStart: selection_start,
                    acpOldEnd: selection_end,
                    acpNewEnd: new_end,
                };
            }
        }
        Ok(())
    }

    fn InsertEmbeddedAtSelection(
        &self,
        _flags: u32,
        _object: Ref<IDataObject>,
        _start: *mut i32,
        _end: *mut i32,
        _change: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn RequestSupportedAttrs(&self, _flags: u32, _count: u32, _filter: *const GUID) -> Result<()> {
        Ok(())
    }

    fn RequestAttrsAtPosition(
        &self,
        _pos: i32,
        _count: u32,
        _filter: *const GUID,
        _flags: u32,
    ) -> Result<()> {
        Ok(())
    }

    fn RequestAttrsTransitioningAtPosition(
        &self,
        _pos: i32,
        _count: u32,
        _filter: *const GUID,
        _flags: u32,
    ) -> Result<()> {
        Ok(())
    }

    fn FindNextAttrTransition(
        &self,
        _start: i32,
        _halt: i32,
        _count: u32,
        _filter: *const GUID,
        _flags: u32,
        _next: *mut i32,
        _found: *mut BOOL,
        _offset: *mut i32,
    ) -> Result<()> {
        // SAFETY: TSF passes valid pointers.
        unsafe { *_found = false.into() };
        Ok(())
    }

    fn RetrieveRequestedAttrs(
        &self,
        _count: u32,
        _values: *mut TS_ATTRVAL,
        fetched: *mut u32,
    ) -> Result<()> {
        // SAFETY: TSF passes a valid pointer.
        unsafe { *fetched = 0 };
        Ok(())
    }

    fn GetEndACP(&self) -> Result<i32> {
        Ok(self.field.borrow().text.len() as i32)
    }

    fn GetActiveView(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetACPFromPoint(&self, _view: u32, _point: *const POINT, _flags: u32) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }

    fn GetTextExt(
        &self,
        _view: u32,
        _start: i32,
        _end: i32,
        rect: *mut RECT,
        clipped: *mut BOOL,
    ) -> Result<()> {
        // The text cursor is a thin rectangle at a place of this test's choosing.
        // SAFETY: TSF passes valid pointers.
        unsafe {
            *rect = CURSOR;
            *clipped = false.into();
        }
        Ok(())
    }

    fn GetScreenExt(&self, _view: u32) -> Result<RECT> {
        Err(E_FAIL.into())
    }

    fn GetWnd(&self, _view: u32) -> Result<HWND> {
        Ok(HWND::default())
    }
}

/// A profile that exists only for this test, under US English: a CI runner has
/// no Korean language set up, and TSF refuses to activate a profile of a
/// language the machine does not have. The service behind it is easime's, and
/// its default language cycle starts in Korean.
const TEST_PROFILE: &str = "{3C7E2D91-5B4A-4F08-A6D3-9E1B7C5A2F64}";
const ENGLISH_US: u16 = 0x0409;
/// The language the test profile is registered under.
fn profile_language() -> u16 {
    ENGLISH_US
}

/// Removes the test profile again, whatever happens.
struct TestProfile(ITfInputProcessorProfileMgr);

impl Drop for TestProfile {
    fn drop(&mut self) {
        let clsid = registration::guid(profiles::CLSID);
        // SAFETY: GUID pointers live for the call; an error means "not there".
        let _ = unsafe {
            self.0.UnregisterProfile(
                &clsid,
                profile_language(),
                &registration::guid(TEST_PROFILE),
                0,
            )
        };
    }
}

/// What the application hears about candidate lists (TSF UI elements), and
/// whether it draws them itself, like a full-screen game.
#[derive(Default)]
struct Elements {
    draws_itself: Cell<bool>,
    /// The list that is up, by TSF's number.
    up: Cell<Option<u32>>,
    updates: Cell<u32>,
    ends: Cell<u32>,
}

#[implement(ITfUIElementSink)]
struct ElementSink(Rc<Elements>);

impl ITfUIElementSink_Impl for ElementSink_Impl {
    fn BeginUIElement(&self, id: u32, show: *mut BOOL) -> Result<()> {
        self.0.up.set(Some(id));
        if !show.is_null() {
            // SAFETY: TSF gives room for the answer.
            unsafe { *show = (!self.0.draws_itself.get()).into() };
        }
        Ok(())
    }

    fn UpdateUIElement(&self, _id: u32) -> Result<()> {
        self.0.updates.set(self.0.updates.get() + 1);
        Ok(())
    }

    fn EndUIElement(&self, id: u32) -> Result<()> {
        if self.0.up.get() == Some(id) {
            self.0.up.set(None);
        }
        self.0.ends.set(self.0.ends.get() + 1);
        Ok(())
    }
}

/// A candidate list as an application that draws it reads it.
#[derive(Debug)]
struct Listed {
    items: Vec<String>,
    selection: u32,
    /// Whether easime shows it.
    shown_by_easime: bool,
    page_starts: Vec<u32>,
}

/// The application, as far as the keyboard goes: it asks TSF about every key
/// and gives the key to itself when TSF does not take it.
struct Application {
    keystrokes: ITfKeystrokeMgr,
    field: Rc<RefCell<Field>>,
    static_flags: Rc<Cell<u32>>,
    thread_manager: ITfThreadMgr,
    elements: Rc<Elements>,
    /// Set to make the application end every composition right after each key
    /// (what Excel's cell editor does).
    ends: RefCell<Option<ITfContextOwnerCompositionServices>>,
}

impl Application {
    /// One key press and release. `scan` is the physical key (US layout).
    /// `typed` is what the application itself would insert for the key.
    /// Returns whether TSF took the key.
    fn press(&self, vk: u16, scan: u8, typed: Option<&str>) -> bool {
        let down = LPARAM(((scan as isize) << 16) | 1);
        let up = LPARAM(((scan as isize) << 16) | 1 | (1 << 30) | (1 << 31));
        let wparam = WPARAM(usize::from(vk));
        // SAFETY: the keystroke manager is alive; the values are plain numbers.
        let wanted = unsafe { self.keystrokes.TestKeyDown(wparam, down) }
            .expect("TestKeyDown")
            .as_bool();
        let taken = wanted
            && unsafe { self.keystrokes.KeyDown(wparam, down) }
                .expect("KeyDown")
                .as_bool();
        if let Some(services) = self.ends.borrow().as_ref() {
            // SAFETY: the services are alive; no composition given ends them all.
            let _ = unsafe { services.TerminateComposition(None::<&ITfCompositionView>) };
        }
        if !taken {
            match typed {
                Some("\u{8}") => self.field.borrow_mut().backspace(),
                Some(text) => self.field.borrow_mut().insert(text),
                None => {}
            }
        }
        // SAFETY: as above.
        let wants_release = unsafe { self.keystrokes.TestKeyUp(wparam, up) }
            .expect("TestKeyUp")
            .as_bool();
        if wants_release {
            let _ = unsafe { self.keystrokes.KeyUp(wparam, up) }.expect("KeyUp");
        }
        taken
    }

    /// Only ask whether a key press would be taken (`TestKeyDown`), as a
    /// program does before it decides what to do with the key.
    fn asked(&self, vk: u16, scan: u8) -> bool {
        let down = LPARAM(((scan as isize) << 16) | 1);
        // SAFETY: the keystroke manager is alive; the values are plain numbers.
        unsafe { self.keystrokes.TestKeyDown(WPARAM(usize::from(vk)), down) }
            .expect("TestKeyDown")
            .as_bool()
    }

    /// A key press given without asking first (`KeyDown` alone).
    fn given(&self, vk: u16, scan: u8) -> bool {
        let down = LPARAM(((scan as isize) << 16) | 1);
        // SAFETY: as above.
        unsafe { self.keystrokes.KeyDown(WPARAM(usize::from(vk)), down) }
            .expect("KeyDown")
            .as_bool()
    }

    fn letters(&self, text: &str) {
        for c in text.chars() {
            let (scan, vk) = letter(c);
            self.press(vk, scan, Some(&c.to_string()));
        }
    }

    fn text(&self) -> String {
        self.field.borrow().string()
    }

    /// The selection of the document, and whether it is an interim character.
    fn selection(&self) -> ((i32, i32), bool) {
        let field = self.field.borrow();
        (field.selection, field.interim)
    }

    /// What Windows knows of the keyboard of this thread: the open state and
    /// the conversion mode (what a program using the old input method
    /// interface reads as the open status and the Hangul mode).
    fn input_mode(&self) -> (Option<i32>, Option<i32>) {
        let compartments: ITfCompartmentMgr = self.thread_manager.cast().unwrap();
        let read = |which: &GUID| {
            // SAFETY: the manager is alive; the GUID lives for the calls.
            unsafe { compartments.GetCompartment(which) }
                .and_then(|compartment| unsafe { compartment.GetValue() })
                .ok()
                .and_then(|value| i32::try_from(&value).ok())
        };
        (
            read(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE),
            read(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION),
        )
    }

    /// Something else (a program, or Windows when the focus moves to another
    /// input context) closes the keyboard of the thread.
    fn close_keyboard(&self, client: u32) {
        let compartments: ITfCompartmentMgr = self.thread_manager.cast().unwrap();
        // SAFETY: the manager is alive; the GUID and the value live for the calls.
        unsafe {
            compartments
                .GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE)
                .unwrap()
                .SetValue(client, &VARIANT::from(0))
                .expect("closing the keyboard");
        }
    }

    /// The candidate list that is up, read through TSF the way an application
    /// that draws it does.
    fn candidate_list(&self) -> Option<Listed> {
        let id = self.elements.up.get()?;
        let manager: ITfUIElementMgr = self.thread_manager.cast().unwrap();
        // SAFETY: the manager and the element are alive for the calls; the
        // out values live for them.
        unsafe {
            let list: ITfCandidateListUIElement = manager
                .GetUIElement(id)
                .expect("TSF knows the list")
                .cast()
                .expect("it is a candidate list");
            let count = list.GetCount().unwrap();
            let items = (0..count)
                .map(|i| list.GetString(i).unwrap().to_string())
                .collect();
            let mut pages = 0;
            list.GetPageIndex(&mut [], &mut pages).unwrap();
            let mut page_starts = vec![0; pages as usize];
            list.GetPageIndex(&mut page_starts, &mut pages).unwrap();
            Some(Listed {
                items,
                selection: list.GetSelection().unwrap(),
                shown_by_easime: list.IsShown().unwrap().as_bool(),
                page_starts,
            })
        }
    }
}

/// The scan code and virtual key of a lower-case letter on a US keyboard.
fn letter(c: char) -> (u8, u16) {
    let (row, first) = ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
        .into_iter()
        .zip([0x10u8, 0x1E, 0x2C])
        .find(|(row, _)| row.contains(c))
        .expect("a lower-case letter");
    let scan = first + row.find(c).unwrap() as u8;
    (scan, u16::from(c.to_ascii_uppercase() as u8))
}

/// Where the fake document says its text cursor is on the screen.
const CURSOR: RECT = RECT {
    left: 120,
    top: 200,
    right: 122,
    bottom: 220,
};

/// The mode box, if it is on the screen: its rectangle.
fn mode_box() -> Option<RECT> {
    visible_window(w!("EasimeIndicator"))
}

/// The candidate window, if it is on the screen: its rectangle.
fn candidate_box() -> Option<RECT> {
    visible_window(w!("EasimeCandidates"))
}

/// The rectangle of the window of class `class`, if it is on the screen.
fn visible_window(class: PCWSTR) -> Option<RECT> {
    // SAFETY: looking a window of our own class up by name.
    unsafe {
        let window = FindWindowW(class, None).ok()?;
        if !IsWindowVisible(window).as_bool() {
            return None;
        }
        let mut area = RECT::default();
        GetWindowRect(window, &mut area).ok()?;
        Some(area)
    }
}

const VK_BACK: u16 = 0x08;
const VK_HANJA: u16 = 0x19;
const VK_RETURN: u16 = 0x0D;
const VK_SPACE: u16 = 0x20;
const VK_HANGUL: u16 = 0x15;

/// Let the thread's windows handle their messages for a while: TSF learns about
/// focus through them.
fn pump(milliseconds: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(milliseconds);
    while std::time::Instant::now() < end {
        let mut message = MSG::default();
        // SAFETY: plain message loop of this thread.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// A window of this thread that has the focus, as an application's would, so
/// that TSF counts the thread as focused and sends keys to its text services.
fn focused_window() -> HWND {
    // SAFETY: "STATIC" is a window class every process has; the rest are plain
    // numbers and strings.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("easime typing test"),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            0,
            0,
            300,
            120,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .expect("a window");
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(window));
        window
    }
}

/// The look of an underline, as an application asks TSF for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Underline {
    dotted: bool,
    bold: bool,
    converting: bool,
}

const COMPOSING: Underline = Underline {
    dotted: false,
    bold: false,
    converting: false,
};

const READING: Underline = Underline {
    dotted: true,
    bold: false,
    converting: false,
};

const CONVERTING: Underline = Underline {
    dotted: false,
    bold: true,
    converting: true,
};

/// The display attributes over the document, read the way an application
/// that draws them does: the attribute property's runs of text, each value (an
/// atom) turned into its GUID, and the GUID into the look its provider gives.
fn underlines(context: &ITfContext, client: u32) -> Vec<(String, Underline)> {
    let found = Rc::new(RefCell::new(Vec::new()));
    let session: ITfEditSession = ReadUnderlines {
        context: context.clone(),
        found: found.clone(),
    }
    .into();
    // SAFETY: the context and the session are alive for the call.
    let result = unsafe {
        context.RequestEditSession(
            client,
            &session,
            TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0),
        )
    };
    assert_eq!(
        result.map(|r| r.is_ok()),
        Ok(true),
        "reading the attributes"
    );
    // SAFETY: Windows' own in-process COM classes.
    let categories: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let attributes: ITfDisplayAttributeMgr =
        unsafe { CoCreateInstance(&CLSID_TF_DisplayAttributeMgr, None, CLSCTX_INPROC_SERVER) }
            .unwrap();
    let runs = found.borrow().clone();
    runs.into_iter()
        .map(|(text, atom)| {
            // SAFETY: plain calls on live interfaces; the out values live for them.
            let id = unsafe { categories.GetGUID(atom) }.expect("the atom is TSF's");
            let mut info = None;
            let mut owner = GUID::zeroed();
            unsafe { attributes.GetDisplayAttributeInfo(&id, &mut info, &mut owner) }
                .unwrap_or_else(|e| panic!("TSF knows no display attribute {id:?}: {e}"));
            assert_eq!(owner, registration::guid(profiles::CLSID), "it is easime's");
            let mut look = TF_DISPLAYATTRIBUTE::default();
            unsafe { info.unwrap().GetAttributeInfo(&mut look) }.unwrap();
            let underline = Underline {
                dotted: look.lsStyle == TF_LS_DOT,
                bold: look.fBoldLine.as_bool(),
                converting: look.bAttr == TF_ATTR_TARGET_CONVERTED,
            };
            (text, underline)
        })
        .collect()
}

/// Reads the runs of the document that carry a display attribute.
#[implement(ITfEditSession)]
struct ReadUnderlines {
    context: ITfContext,
    found: Rc<RefCell<Vec<(String, u32)>>>,
}

impl ITfEditSession_Impl for ReadUnderlines_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        // SAFETY: the context is alive; the out values live for the calls.
        let property = unsafe { self.context.GetProperty(&GUID_PROP_ATTRIBUTE) }?;
        let mut runs = None;
        unsafe { property.EnumRanges(cookie, &mut runs, None::<&ITfRange>) }?;
        let Some(runs) = runs else {
            return Ok(());
        };
        loop {
            let mut one = [None];
            let mut fetched = 0;
            unsafe { runs.Next(&mut one, &mut fetched) }?;
            let Some(range) = one[0].take().filter(|_| fetched == 1) else {
                return Ok(());
            };
            let value = unsafe { property.GetValue(cookie, &range) }?;
            let Ok(atom) = i32::try_from(&value) else {
                continue; // no attribute on this run
            };
            let mut text = [0u16; 64];
            let mut length = 0;
            unsafe { range.GetText(cookie, 0, &mut text, &mut length) }?;
            let text = String::from_utf16_lossy(&text[..length as usize]);
            self.found.borrow_mut().push((text, atom as u32));
        }
    }
}

/// How many compositions the context has going on.
fn compositions(context: &ITfContext) -> usize {
    let composer: ITfContextComposition = context.cast().unwrap();
    // SAFETY: the context is alive.
    let list: IEnumITfCompositionView = unsafe { composer.EnumCompositions() }.unwrap();
    let mut count = 0;
    loop {
        let mut view = [None];
        let mut fetched = 0;
        // SAFETY: `view` has room for one item.
        let _ = unsafe { list.Next(&mut view, &mut fetched) };
        if fetched == 0 {
            return count;
        }
        count += 1;
    }
}

#[test]
fn hangul_is_typed_through_tsf_into_a_document() {
    with_the_dll(|| {
        // SAFETY: nothing else reads the environment at the same time.
        unsafe {
            // The keyboard the service takes itself to be listed under: the one
            // it is (US English, the only one a CI machine has) until the test
            // says Japanese (`the_japanese_keyboard`).
            std::env::set_var("EASIME_DEBUG_KEYBOARD", "0409");
            // And the kind of document it takes this one to be: the program's own
            // until the test says otherwise (`a_reading_kept_out_of_the_document`).
            std::env::set_var("EASIME_DEBUG_TRANSITORY", "0");
        }
        type_through_tsf(activate_the_test_profile, scenario, LOGGED);
    });
}

/// A program on the old input method interface with easime switched on under
/// Korean and under Japanese: choosing a language in easime moves it to the
/// Windows keyboard of that language, and what is typed is composed in the
/// program's own document, both ways.
///
/// Whether Windows makes the move at all is what this finds out, so nothing
/// about the keyboard is pretended; only the document is said to be one of an
/// old program. It adds Korean and Japanese to the user's languages (and takes
/// easime away from them again), so it is ignored by default; the CI's Windows
/// runner runs it with `-- --ignored`.
#[test]
#[ignore = "adds Korean and Japanese to the user's Windows languages"]
fn an_old_program_gets_the_keyboard_of_the_language() {
    with_the_dll(|| {
        // SAFETY: nothing else reads the environment at the same time.
        unsafe { std::env::set_var("EASIME_DEBUG_TRANSITORY", "1") }
        write_cycle_settings();
        // Listed under Japanese and Chinese by the registration itself, and
        // switched on under neither.
        assert!(registration::extra_keyboards().is_empty());
        registration::enable_for_current_user().expect("switching easime on under Korean");
        registration::set_extra_keyboard(keyboard::JAPANESE, true)
            .expect("switching easime on under Japanese");
        assert_eq!(registration::extra_keyboards(), [keyboard::JAPANESE]);
        // As installing a newer easime does: the user's Japanese one stays.
        assert!(regsvr32(&dll().unwrap(), false), "registering again");
        registration::enable_for_current_user().expect("switching easime on again");
        assert_eq!(registration::extra_keyboards(), [keyboard::JAPANESE]);
        let typed = std::panic::catch_unwind(|| {
            type_through_tsf(activate_under_korean, the_keyboard_follows, &[]);
        });
        let undone = registration::set_extra_keyboard(keyboard::JAPANESE, false);
        registration::disable_for_current_user().expect("switching easime off");
        if let Err(panic) = typed {
            std::panic::resume_unwind(panic);
        }
        undone.expect("switching easime off under Japanese alone");
    });
}

/// Settings of this test in which one key walks Korean, Japanese, English.
fn write_cycle_settings() {
    let easime = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("easime");
    std::fs::create_dir_all(&easime).unwrap();
    std::fs::write(
        easime.join("config.toml"),
        "[languages]\nenabled = [\"korean\", \"japanese\"]\nswitch = \"cycle\"\n",
    )
    .unwrap();
}

/// The keyboard Windows has active in this thread, as a language id.
fn active_keyboard() -> u16 {
    // SAFETY: Windows' own in-process COM class; the out value lives for the call.
    unsafe {
        let manager: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).unwrap();
        let mut active = TF_INPUTPROCESSORPROFILE::default();
        manager
            .GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)
            .expect("the active keyboard");
        active.langid
    }
}

/// What Windows has of keyboards and languages in this thread: to read in the
/// CI's log when it does not do what the test asks.
fn print_keyboards(when: &str) {
    let mut layouts = [HKL::default(); 16];
    // SAFETY: the slice lives for the call; the list is ours to free.
    unsafe {
        let count = GetKeyboardLayoutList(Some(&mut layouts)).max(0) as usize;
        let layouts: Vec<_> = layouts[..count]
            .iter()
            .map(|hkl| format!("{:08X}", hkl.0 as usize as u32))
            .collect();
        eprintln!(
            "KEYBOARDS {when}: loaded {layouts:?}, active {:04X}",
            active_keyboard()
        );
    }
}

/// Start in Korean, as a user of this keyboard does. A language that was only
/// just added has no keyboard in the session yet, so it is loaded first.
fn activate_under_korean(manager: &ITfInputProcessorProfileMgr) -> Option<TestProfile> {
    print_keyboards("before");
    for layout in [w!("00000412"), w!("00000411")] {
        // SAFETY: the name is a constant.
        let loaded = unsafe { LoadKeyboardLayoutW(layout, KLF_NOTELLSHELL) };
        eprintln!("KEYBOARDS loading: {loaded:?}");
    }
    print_keyboards("after loading");
    let mut result = Ok(());
    for attempt in 0..20 {
        // SAFETY: the GUID pointers live for the call.
        result = unsafe {
            manager.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                profiles::KOREAN,
                &registration::guid(profiles::CLSID),
                &registration::guid(profiles::REGISTERED.guid),
                HKL::default(),
                TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
        };
        if attempt == 0 || result.is_ok() {
            eprintln!("KEYBOARDS activating under Korean, attempt {attempt}: {result:?}");
        }
        if result.is_ok() {
            break;
        }
        pump(250);
    }
    print_keyboards("after activating");
    result.expect("activating easime under Korean");
    pump(500);
    if active_keyboard() != profiles::KOREAN {
        // The profile waits for its language: switch to it, as Win+Space does.
        // SAFETY: Windows' own in-process COM class.
        let changed = unsafe {
            CoCreateInstance::<_, ITfInputProcessorProfiles>(
                &CLSID_TF_InputProcessorProfiles,
                None,
                CLSCTX_INPROC_SERVER,
            )
            .and_then(|all| all.ChangeCurrentLanguage(profiles::KOREAN))
        };
        pump(500);
        print_keyboards(&format!("after changing the language ({changed:?})"));
    }
    None
}

fn the_keyboard_follows(app: &Application, context: &ITfContext, _client: u32) {
    pump(300);
    eprintln!("the keyboard at the start: {:04X}", active_keyboard());
    // The cycle starts in Korean: composed in place under the Korean keyboard.
    app.letters("gks");
    assert_eq!(app.text(), "한");
    assert_eq!(compositions(context), 1);
    assert_eq!(active_keyboard(), profiles::KOREAN);

    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    assert_eq!(app.text(), "한", "the syllable is finished by the switch");
    pump(500);
    assert_eq!(active_keyboard(), keyboard::JAPANESE);
    assert!(
        mode_box().is_some(),
        "the box is there although the service was stopped and started"
    );
    app.letters("ni");
    assert_eq!(app.text(), "한に", "the reading is in the document");
    assert_eq!(compositions(context), 1, "as a composition");
    assert!(candidate_box().is_none(), "and not in easime's own window");
    assert!(app.press(VK_RETURN, 0x1C, Some("\n")));
    assert_eq!(app.text(), "한に");

    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");
    pump(300);
    assert_eq!(
        active_keyboard(),
        keyboard::JAPANESE,
        "English is typed under any keyboard"
    );
    assert!(!app.press(0x41, 0x1E, Some("a")));
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    // Typed on before Windows could change the keyboard: it waits until
    // nothing is composed.
    app.letters("gks");
    pump(500);
    assert_eq!(
        active_keyboard(),
        keyboard::JAPANESE,
        "not under a syllable"
    );
    assert_eq!(app.text(), "한にa한");
    assert_eq!(compositions(context), 1);
    assert!(!app.press(VK_SPACE, 0x39, Some(" ")));
    assert_eq!(app.text(), "한にa한 ");
    pump(500);
    assert_eq!(active_keyboard(), profiles::KOREAN);
    app.letters("gks");
    assert_eq!(app.text(), "한にa한 한");
    assert_eq!(compositions(context), 1);
    assert!(!app.press(VK_SPACE, 0x39, Some(" ")));
    assert_eq!(app.text(), "한にa한 한 ");
}

/// Run `test` with the DLL registered and everything of the user's (settings,
/// dictionary, shared mode) in a place of this test.
fn with_the_dll(test: impl FnOnce() + std::panic::UnwindSafe) {
    let Some(dll) = dll() else {
        assert!(
            std::env::var_os("EASIME_REQUIRE_DLL").is_none(),
            "the DLL was not built: run `cargo build -p frontend-tsf` first"
        );
        eprintln!("SKIPPED: frontend_tsf.dll is not built (cargo build -p frontend-tsf)");
        return;
    };
    // The DLL logs every key, and where. Its settings and the user's dictionary
    // are in a folder of this test (the service reads them from %APPDATA%).
    let appdata = std::env::temp_dir().join(format!("easime-typing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&appdata);
    std::fs::create_dir_all(&appdata).unwrap();
    // SAFETY: nothing else reads the environment at the same time in this test.
    unsafe {
        std::env::set_var("EASIME_LOG_KEYS", "1");
        std::env::set_var(
            "EASIME_SHARED_MODE_NAME",
            format!(r"Local\easime-input-mode-test-{}", std::process::id()),
        );
        std::env::set_var("APPDATA", &appdata);
    }
    registration::unregister().unwrap();
    assert!(regsvr32(&dll, false), "regsvr32 could not register the DLL");
    let result = std::panic::catch_unwind(test);
    regsvr32(&dll, true);
    let _ = std::fs::remove_dir_all(&appdata);
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

/// What the log says without any key in it (`EASIME_LOG_KEYS` is on for this
/// test, but these lines are written whatever it says).
const LOGGED: &[&str] = &[
    "start in typing-",
    "keys: the first key reached easime in this program",
    "keys: the application asks easime to stay out of the way here (keyboard disabled)",
    "keys: the application asks easime to stay out of the way here (empty context)",
    "keys: easime has the keys of this text field",
    "(document: the program's own)",
    "input mode (start, #1): open ",
    "input mode (before a key, ",
    "the application ended the composition (#",
    "between keys; document: the program's own; keyboard 0409; typing Korean; 1 units composed)",
    "keys: a key of the program's finished the composition while easime was asked about it",
    "input mode: the kana lock was on under the Japanese keyboard; turned off (#1)",
    "composition: this program uses the old input method interface under a Korean keyboard",
    // The reading went through the window (with its empty footer,
    // which took Excel down on 2026-12-04) without taking this
    // program down.
    "composition: asking the program where its cursor is",
    "composition: the reading is ",
];

/// Register the test profile and have TSF activate it for this process only.
fn activate_the_test_profile(manager: &ITfInputProcessorProfileMgr) -> Option<TestProfile> {
    let clsid = registration::guid(profiles::CLSID);
    let test_profile = registration::guid(TEST_PROFILE);
    let name: Vec<u16> = "easime typing test".encode_utf16().collect();
    // SAFETY: the slices and GUID pointers live for the call.
    unsafe {
        manager.RegisterProfile(
            &clsid,
            profile_language(),
            &test_profile,
            &name,
            &[],
            0,
            HKL::default(),
            0,
            true,
            0,
        )
    }
    .expect("registering the test profile");
    let cleanup = TestProfile(manager.clone());
    let activated = [ENGLISH_US].into_iter().find_map(|langid| {
        // SAFETY: the GUID pointers live for the call.
        let result = unsafe {
            manager.ActivateProfile(
                TF_PROFILETYPE_INPUTPROCESSOR,
                langid,
                &clsid,
                &test_profile,
                HKL::default(),
                TF_IPPMF_FORPROCESS
                    | TF_IPPMF_ENABLEPROFILE
                    | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
            )
        };
        eprintln!("ActivateProfile under 0x{langid:04X}: {result:?}");
        result.ok().map(|()| langid)
    });
    assert!(
        activated.is_some(),
        "TSF could not activate easime's service (profile language 0x{:04X})",
        profile_language()
    );
    let mut active = TF_INPUTPROCESSORPROFILE::default();
    // SAFETY: the GUID pointer and `active` live for the call.
    let found = unsafe { manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active) };
    eprintln!(
        "active keyboard profile: {found:?}, language 0x{:04X}, ours: {}",
        active.langid,
        active.clsid == clsid && active.guidProfile == test_profile
    );
    Some(cleanup)
}

/// Set up the application, have `activate` start easime in it, and run
/// `scenario`. `logged` is what easime's log must say afterwards.
fn type_through_tsf(
    activate: fn(&ITfInputProcessorProfileMgr) -> Option<TestProfile>,
    scenario: fn(&Application, &ITfContext, u32),
    logged: &[&str],
) {
    // SAFETY: plain COM initialization of this test's thread.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .unwrap();
    // SAFETY: Windows' own in-process COM classes.
    let thread_manager: ITfThreadMgr =
        unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }.unwrap();
    let client = unsafe { thread_manager.Activate() }.expect("thread manager activation");

    // The application's document.
    let field = Rc::new(RefCell::new(Field::default()));
    let static_flags = Rc::new(Cell::new(0u32));
    let store: ITextStoreACP = TextStore {
        field: field.clone(),
        static_flags: static_flags.clone(),
        sink: RefCell::new(None),
        locked: Cell::new(false),
    }
    .into();
    let document = unsafe { thread_manager.CreateDocumentMgr() }.unwrap();
    let mut context = None;
    let mut edit_cookie = 0;
    let store_unknown: IUnknown = store.cast().unwrap();
    // SAFETY: the out pointers live for the call.
    unsafe { document.CreateContext(client, 0, &store_unknown, &mut context, &mut edit_cookie) }
        .expect("a context over the text store");
    let context: ITfContext = context.expect("the context");
    unsafe { document.Push(&context) }.expect("pushing the context");
    // The way an application does it: a window with the focus, tied to the document.
    let window = focused_window();
    pump(200);
    let _ = unsafe { thread_manager.AssociateFocus(window, &document) };
    unsafe { thread_manager.SetFocus(&document) }.expect("focusing the document");
    pump(200);

    // The application hears about candidate lists.
    let elements = Rc::new(Elements::default());
    let element_sink: ITfUIElementSink = ElementSink(elements.clone()).into();
    let source: ITfSource = thread_manager.cast().unwrap();
    // SAFETY: the sink is alive for the call.
    let element_cookie = unsafe { source.AdviseSink(&ITfUIElementSink::IID, &element_sink) }
        .expect("listening to UI elements");

    // easime's text service, activated by TSF for this process only.
    let manager: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
            .unwrap();
    let _cleanup = activate(&manager);
    let keystrokes: ITfKeystrokeMgr = thread_manager.cast().unwrap();
    pump(100);
    // What TSF says about the setup: to read when no key arrives.
    eprintln!("thread has focus: {:?}", unsafe {
        thread_manager.IsThreadFocus()
    });
    eprintln!("foreground key sink: {:?}", unsafe {
        keystrokes.GetForeground()
    });
    eprintln!(
        "focused document is ours: {:?}",
        unsafe { thread_manager.GetFocus() }.map(|focus| focus == document)
    );
    let compartments: ITfCompartmentMgr = thread_manager.cast().unwrap();
    if let Ok(open) = unsafe { compartments.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE) } {
        eprintln!(
            "keyboard open/close: {:?}",
            unsafe { open.GetValue() }.map(|v| i32::try_from(&v).ok())
        );
    }
    let application = Application {
        keystrokes,
        field: field.clone(),
        static_flags,
        thread_manager: thread_manager.clone(),
        elements,
        ends: RefCell::new(None),
    };

    // Run the scenario; whatever happens, show what TSF asked of the document.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        scenario(&application, &context, client);
    }));
    eprintln!("---- what TSF did to the text store:");
    for call in &field.borrow().trace {
        eprintln!("  {call}");
    }
    eprintln!("---- final text: {:?}", application.text());
    // SAFETY: the source, the thread manager and the window are alive.
    let _ = unsafe { source.UnadviseSink(element_cookie) };
    unsafe { thread_manager.Deactivate() }.expect("thread manager deactivation");
    let _ = unsafe { DestroyWindow(window) };
    if let Some(log) = easime_config::log_path()
        && let Ok(text) = std::fs::read_to_string(log)
    {
        for wanted in logged {
            assert!(
                outcome.is_err() || text.contains(*wanted),
                "the log does not say {wanted:?}"
            );
        }
        eprintln!("---- easime.log (last lines):");
        for line in text
            .lines()
            .rev()
            .take(60)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            eprintln!("  {line}");
        }
    }
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic);
    }
}

fn scenario(app: &Application, context: &ITfContext, client: u32) {
    // Hangul: gksrmf is 한글, and only the last syllable is still being composed.
    // Windows is told that the keyboard is open and in Hangul mode from the
    // start (the first language is Korean): programs that use the old input
    // method interface lose a composition made while the keyboard is closed.
    assert_eq!(
        app.input_mode(),
        (Some(1), Some(1)),
        "open and native in Korean"
    );
    app.letters("g");
    assert_eq!(app.text(), "ㅎ", "the first jamo shows at once");
    assert_eq!(compositions(context), 1, "and starts a composition");
    // The test profile is under US English, so the Korean composition has a
    // caret after it. The interim character is specific to Korean profiles.
    assert_eq!(app.selection(), ((1, 1), false), "a caret after the jamo");
    // Underlined as a Korean composition (a thin solid line), as an
    // application drawing TSF's display attributes sees it.
    assert_eq!(underlines(context, client), [("ㅎ".into(), COMPOSING)]);
    app.letters("ksrmf");
    assert_eq!(app.text(), "한글");
    assert_eq!(compositions(context), 1);
    assert_eq!(
        app.selection(),
        ((2, 2), false),
        "a caret after the syllable in progress"
    );
    // The finished syllable has no line; the one still composed has.
    assert_eq!(underlines(context, client), [("글".into(), COMPOSING)]);

    // Space finishes the syllable and then belongs to the application.
    let taken = app.press(VK_SPACE, 0x39, Some(" "));
    assert!(!taken, "the application gets the space itself");
    assert_eq!(app.text(), "한글 ");
    assert_eq!(
        app.selection(),
        ((3, 3), false),
        "a plain cursor after the finished text"
    );
    assert_eq!(
        compositions(context),
        0,
        "nothing is being composed any more"
    );
    assert!(
        underlines(context, client).is_empty(),
        "finished text is not underlined"
    );

    // Backspace takes back jamo of the syllable, then the application's own.
    app.letters("gks");
    assert_eq!(app.text(), "한글 한");
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), "한글 하");
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), "한글 ㅎ");
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), "한글 ");
    assert_eq!(compositions(context), 0);
    assert!(
        !app.press(VK_BACK, 0x0E, Some("\u{8}")),
        "nothing to compose: the application deletes the space"
    );
    assert_eq!(app.text(), "한글");

    assert!(mode_box().is_none(), "no box before the user switches");

    // The Hangul key switches to English: the keys go to the application as typed.
    assert!(app.press(VK_HANGUL, 0x72, None), "the Hangul key is taken");
    // The box says so, just under the text cursor, and goes away by itself.
    let shown = mode_box().expect("the mode box is on the screen after a switch");
    assert_eq!(shown.left, CURSOR.left, "starts at the cursor");
    assert_eq!(shown.top, CURSOR.bottom + 2, "just below the cursor");
    assert!(shown.right - shown.left >= 32 && shown.right - shown.left == shown.bottom - shown.top);
    pump(1500);
    assert!(mode_box().is_none(), "and goes away after its time");
    assert_eq!(
        app.input_mode(),
        (Some(0), Some(0)),
        "closed and alphanumeric in English"
    );
    app.letters("gk");
    assert_eq!(app.text(), "한글gk");
    assert!(app.press(VK_HANGUL, 0x72, None));
    assert_eq!(app.input_mode(), (Some(1), Some(1)), "open again in Korean");
    // Something closes the keyboard under easime (a program, or Windows when
    // the focus moves to another input context): the next key opens it again
    // before it composes, and the syllable is composed as usual.
    app.close_keyboard(client);
    assert_eq!(app.input_mode().0, Some(0));
    assert!(
        mode_box().is_some(),
        "the second switch shows the box again"
    );
    // The first key of the typing that follows takes it away at once, not
    // when its time is up.
    app.letters("gk");
    assert!(mode_box().is_none(), "typing ends the box before its time");
    assert_eq!(app.text(), "한글gk하");
    assert_eq!(
        app.input_mode(),
        (Some(1), Some(1)),
        "the key opened the keyboard again"
    );

    // The Hangul key in the middle of a syllable finishes it first.
    assert!(app.press(VK_HANGUL, 0x72, None));
    assert_eq!(app.text(), "한글gk하");
    assert_eq!(compositions(context), 0);

    // A password field: the application disables the keyboard for text
    // services, and easime leaves every key to it, even in Korean mode.
    assert!(app.press(VK_HANGUL, 0x72, None), "back to Korean");
    set_compartment(context, client, &GUID_COMPARTMENT_KEYBOARD_DISABLED, 1);
    app.letters("gk");
    assert_eq!(app.text(), "한글gk하gk", "typed as the keys are");
    assert_eq!(compositions(context), 0);
    assert!(
        !app.press(VK_HANGUL, 0x72, None),
        "not even the Hangul key is taken there"
    );
    set_compartment(context, client, &GUID_COMPARTMENT_KEYBOARD_DISABLED, 0);
    app.letters("gk");
    assert_eq!(app.text(), "한글gk하gk하", "Korean again outside it");

    // A place that takes no text (a web page itself): letters are shortcuts.
    assert!(
        !app.press(VK_SPACE, 0x39, Some(" ")),
        "the syllable is finished and the space is the application's"
    );
    set_compartment(context, client, &GUID_COMPARTMENT_EMPTYCONTEXT, 1);
    app.letters("k");
    assert_eq!(app.text(), "한글gk하gk하 k");
    set_compartment(context, client, &GUID_COMPARTMENT_EMPTYCONTEXT, 0);

    // Hanja: the Hanja key opens the candidate window just under the cursor,
    // the syllable is marked as being converted, and 1 chooses the first one.
    app.letters("gks");
    assert_eq!(app.text(), "한글gk하gk하 k한");
    assert!(
        candidate_box().is_none(),
        "no candidates before the Hanja key"
    );
    assert!(app.press(VK_HANJA, 0x71, None), "the Hanja key is taken");
    let shown = candidate_box().expect("the candidate window is on the screen");
    assert_eq!(shown.left, CURSOR.left, "starts at the cursor");
    assert_eq!(shown.top, CURSOR.bottom + 2, "just below the cursor");
    assert_eq!(underlines(context, client), [("한".into(), CONVERTING)]);
    // An application that lets easime draw still hears about the list.
    let listed = app.candidate_list().expect("TSF announced the list");
    assert!(listed.shown_by_easime, "easime draws it: {listed:?}");
    assert!(listed.items.len() > 1, "{listed:?}");
    assert_eq!(listed.selection, 0);
    let ends = app.elements.ends.get();
    assert!(
        app.press(0x31, 0x02, Some("1")),
        "1 chooses, it is not typed"
    );
    assert_eq!(
        app.candidate_list().map(|l| l.items),
        None,
        "the list ended"
    );
    assert_eq!(app.elements.ends.get(), ends + 1);
    let text = app.text();
    let chosen = text.chars().last().unwrap();
    assert!(
        ('\u{4E00}'..='\u{9FFF}').contains(&chosen),
        "a Hanja took the syllable's place: {text}"
    );
    assert_eq!(text.chars().count(), "한글gk하gk하 k한".chars().count());
    assert!(candidate_box().is_none(), "the window goes away");
    assert_eq!(compositions(context), 0);
    assert!(underlines(context, client).is_empty());

    // Consonant + Hanja: typing a lone consonant (ㅁ) and pressing Hanja opens
    // the symbol candidate window, and 1 commits ＃.
    let before = app.text();
    app.letters("a");
    assert_eq!(app.text(), format!("{before}ㅁ"));
    assert!(
        app.press(VK_HANJA, 0x71, None),
        "Hanja opens symbols for ㅁ"
    );
    assert!(
        candidate_box().is_some(),
        "the symbol candidate window is shown"
    );
    assert_eq!(underlines(context, client), [("ㅁ".into(), CONVERTING)]);
    let listed = app.candidate_list().expect("TSF announced the symbol list");
    assert_eq!(listed.items.first().map(String::as_str), Some("＃"));
    assert!(listed.items.len() > 9, "{listed:?}");
    assert!(
        app.press(0x31, 0x02, Some("1")),
        "1 chooses the first symbol"
    );
    assert_eq!(app.text(), format!("{before}＃"));
    assert!(candidate_box().is_none(), "the window goes away");
    assert_eq!(compositions(context), 0);
    assert!(underlines(context, client).is_empty());

    // Japanese: the settings add it to the cycle while typing (the service
    // looks at the file again two seconds after it last did) and the user's
    // dictionary knows a word. The reading is dotted, Space converts with the
    // candidate window, Enter takes the choice and is not typed.
    let easime = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("easime");
    std::fs::create_dir_all(easime.join("dictionary")).unwrap();
    std::fs::write(
        easime.join("dictionary").join("words.tsv"),
        "にほん\t日本\n",
    )
    .unwrap();
    // The cycle: this scenario walks Korean, Japanese, English with one key. (The
    // default, English and the last language, is tested without TSF: `typing::tests`.)
    write_cycle_settings();
    pump(2200);
    let before = app.text();
    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    assert_eq!(app.input_mode(), (Some(1), Some(1)), "open in Japanese too");
    app.letters("nihon");
    assert_eq!(app.text(), format!("{before}にほn"));
    assert_eq!(underlines(context, client), [("にほn".into(), READING)]);
    let end = app.field.borrow().text.len() as i32;
    assert_eq!(
        app.selection(),
        ((end, end), false),
        "a reading grows: a cursor after it, no interim character"
    );
    assert!(app.press(VK_SPACE, 0x39, Some(" ")), "Space converts");
    assert_eq!(app.text(), format!("{before}日本"));
    assert!(
        candidate_box().is_some(),
        "with the candidates on the screen"
    );
    assert_eq!(underlines(context, client), [("日本".into(), CONVERTING)]);
    assert!(
        app.press(VK_RETURN, 0x1C, Some("\n")),
        "Enter takes the choice"
    );
    assert_eq!(app.text(), format!("{before}日本"));
    assert!(candidate_box().is_none(), "the window goes away");
    assert_eq!(compositions(context), 0);
    assert!(underlines(context, client).is_empty());

    // An application that draws the candidates itself (a full-screen game)
    // says so when the list begins: easime's window stays away, the
    // conversion is not taken back, and the application reads the list and
    // hears about each change.
    app.elements.draws_itself.set(true);
    let before = app.text();
    app.letters("nihon");
    assert!(app.press(VK_SPACE, 0x39, Some(" ")), "Space converts");
    assert_eq!(app.text(), format!("{before}日本"), "the conversion stays");
    assert!(candidate_box().is_none(), "easime's window stays away");
    let listed = app.candidate_list().expect("the application has the list");
    assert_eq!(listed.items, ["日本", "にほん", "ニホン"]);
    assert_eq!(listed.selection, 0);
    assert!(!listed.shown_by_easime);
    assert_eq!(listed.page_starts, [0], "one page of up to nine");
    let updates = app.elements.updates.get();
    assert!(app.press(VK_SPACE, 0x39, Some(" ")), "the next candidate");
    assert_eq!(app.text(), format!("{before}にほん"));
    assert!(app.elements.updates.get() > updates, "the change is told");
    assert_eq!(app.candidate_list().unwrap().selection, 1);
    assert!(candidate_box().is_none());
    assert!(app.press(VK_RETURN, 0x1C, Some("\n")), "Enter takes it");
    assert_eq!(app.text(), format!("{before}にほん"));
    assert!(app.candidate_list().is_none(), "the list ended");
    app.elements.draws_itself.set(false);

    language_bar(app, context);
    options_entry();
    composition_ended_by_the_application(app, context);
    a_key_of_the_applications_finishes_while_asked(app, context);
    the_japanese_keyboard(app);
    a_reading_kept_out_of_the_document(app, context);
    transitory_tsf_app_and_cuas_distinction(app, context, client);
    candidate_mouse_and_behavior(app, context);
    shared_mode_and_right_ctrl_tap(app);
    chinese_in_the_document(app, context, client);
}

/// Chinese: the letters stand in the document, dotted, with candidates from
/// the first one on; a number takes one and the rest is typed on, Space takes
/// the marked one, Enter keeps the letters.
fn chinese_in_the_document(app: &Application, context: &ITfContext, client: u32) {
    use engine_chinese::Script;
    use engine_chinese::dictionary::{Word, encode};
    let easime = PathBuf::from(std::env::var_os("APPDATA").unwrap()).join("easime");
    let words = [("ni'hao", "你好"), ("ni", "你"), ("hao", "好")].map(|(reading, text)| Word {
        reading: reading.into(),
        text: text.into(),
        cost: 1000,
    });
    std::fs::write(
        easime
            .join("dictionary")
            .join(Script::Simplified.dictionary_file()),
        encode("", words.to_vec()).unwrap(),
    )
    .unwrap();
    std::fs::write(
        easime.join("config.toml"),
        "[languages]\nenabled = [\"chinese_simplified\"]\n",
    )
    .unwrap();
    pump(2200);
    let before = app.text();
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Chinese");
    app.letters("nihao");
    assert_eq!(app.text(), format!("{before}ni'hao"));
    assert_eq!(underlines(context, client), [("ni'hao".into(), READING)]);
    assert!(candidate_box().is_some(), "candidates while typing");
    let listed = app.candidate_list().expect("the candidate list is up");
    assert_eq!(listed.items[..2], ["你好", "你"]);
    assert_eq!(listed.selection, 0);

    assert!(app.press(0x32, 0x03, Some("2")), "2 takes the second one");
    assert_eq!(app.text(), format!("{before}你hao"), "the rest stays");
    assert_eq!(app.candidate_list().unwrap().items[0], "好");
    assert!(
        app.press(VK_SPACE, 0x39, Some(" ")),
        "Space takes the first"
    );
    assert_eq!(app.text(), format!("{before}你好"));
    assert_eq!(compositions(context), 0);
    assert!(candidate_box().is_none(), "the window goes away");

    app.letters("ni");
    assert!(app.press(VK_RETURN, 0x1C, Some("\n")), "Enter, not typed");
    assert_eq!(app.text(), format!("{before}你好ni"), "keeps the letters");
    assert_eq!(compositions(context), 0);
    assert!(candidate_box().is_none());
}

fn shared_mode_and_right_ctrl_tap(app: &Application) {
    let shared = frontend_tsf::shared_mode::SharedMemory::open_default()
        .expect("opening test shared input mode mapping");

    // 1. Another process switches to Korean; our idle OnTestKeyDown picks it up
    // without needing VK_HANGUL.
    shared.publish(ime_core::Language::Korean, Some(ime_core::Language::Korean));
    let before = app.text();
    app.letters("gk");
    assert_eq!(app.text(), format!("{before}하"));
    assert!(
        !app.press(VK_SPACE, 0x39, Some(" ")),
        "Space ends syllable and goes to the application"
    );
    assert_eq!(app.text(), format!("{before}하 "));

    // 2. Strict TSF Right Ctrl tap opens symbol candidates on a consonant
    // without swallowing either the Ctrl press or release.
    let before = app.text();
    app.letters("a");
    assert_eq!(app.text(), format!("{before}ㅁ"));
    let rctrl_down = LPARAM((0x1D << 16) | 1 | (1 << 24));
    let rctrl_up = LPARAM((0x1D << 16) | 1 | (1 << 24) | (1 << 30) | (1 << 31));
    // SAFETY: the keystroke manager is alive; plain integer parameters.
    assert!(
        !unsafe { app.keystrokes.TestKeyDown(WPARAM(0x11), rctrl_down) }
            .expect("TestKeyDown rctrl")
            .as_bool(),
        "Right Ctrl press is left to the application"
    );
    assert!(
        !unsafe { app.keystrokes.TestKeyUp(WPARAM(0x11), rctrl_up) }
            .expect("TestKeyUp rctrl")
            .as_bool(),
        "Right Ctrl release is left to the application"
    );
    assert!(candidate_box().is_some(), "symbol candidate window opened");
    assert!(app.press(0x31, 0x02, Some("1")), "1 chooses first symbol");
    assert_eq!(app.text(), format!("{before}＃"));
    assert!(candidate_box().is_none());

    // 3. Another process switches to English; next idle keys pass straight through.
    shared.publish(
        ime_core::Language::English,
        Some(ime_core::Language::Korean),
    );
    let before = app.text();
    app.letters("gk");
    assert_eq!(app.text(), format!("{before}gk"));
}

fn candidate_mouse_and_behavior(app: &Application, context: &ITfContext) {
    // 1. Clicking a row in easime's own candidate window commits immediately
    // without moving focus away from the document.
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    let before = app.text();
    app.letters("gks");
    assert!(app.press(VK_HANJA, 0x71, None), "open Hanja candidates");
    assert!(candidate_box().is_some(), "candidate window is shown");
    let listed = app.candidate_list().expect("candidate list is up");
    assert!(listed.items.len() >= 2, "{listed:?}");
    let expected = listed.items[1].clone();
    let rows = listed.items.len().min(9) as i32;

    // SAFETY: our own thread's visible candidate window.
    let hwnd = unsafe { FindWindowW(w!("EasimeCandidates"), None) }.expect("candidate HWND");
    // Mouse wheel scrolls pages down (+1 page) and back up (-1 page).
    let wheel_down = WPARAM(((-120i16 as u16) as usize) << 16);
    let wheel_up = WPARAM(((120i16 as u16) as usize) << 16);
    // SAFETY: synchronous wheel messages sent to our own window.
    unsafe {
        let _ = SendMessageW(hwnd, WM_MOUSEWHEEL, Some(wheel_down), Some(LPARAM(0)));
    }
    assert_eq!(app.candidate_list().unwrap().selection, 9);
    // SAFETY: as above.
    unsafe {
        let _ = SendMessageW(hwnd, WM_MOUSEWHEEL, Some(wheel_up), Some(LPARAM(0)));
    }
    assert_eq!(app.candidate_list().unwrap().selection, 0);

    let mut client = RECT::default();
    // SAFETY: valid window and client RECT pointer.
    unsafe { GetClientRect(hwnd, &mut client) }.expect("candidate client rect");
    let scale = client.bottom as f32 / (26 + rows * 28 + 24) as f32;
    let x = client.right / 2;
    let y = ((26.0 + 28.0 * 1.5) * scale).round() as i32;
    let lparam = LPARAM((((y as u32 & 0xffff) << 16) | (x as u32 & 0xffff)) as isize);
    // SAFETY: synchronous mouse click inside row 1 of our own window.
    unsafe {
        let _ = SendMessageW(hwnd, WM_LBUTTONDOWN, Some(WPARAM(1)), Some(lparam));
        let _ = SendMessageW(hwnd, WM_LBUTTONUP, Some(WPARAM(0)), Some(lparam));
    }
    assert_eq!(app.text(), format!("{before}{expected}"));
    assert_eq!(compositions(context), 0);
    assert!(candidate_box().is_none(), "window closes on commit");
    assert!(app.candidate_list().is_none());

    // 2. Self-drawing apps use ITfCandidateListUIElementBehavior to select,
    // finalize, or abort candidates.
    app.elements.draws_itself.set(true);
    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    let before = app.text();
    app.letters("nihon");
    assert!(app.press(VK_SPACE, 0x39, Some(" ")), "Space converts");
    let behavior = || -> ITfCandidateListUIElementBehavior {
        let id = app.elements.up.get().expect("UI element id");
        let manager: ITfUIElementMgr = app.thread_manager.cast().unwrap();
        // SAFETY: manager and element are alive for the calls.
        unsafe {
            manager
                .GetUIElement(id)
                .expect("TSF knows the UI element")
                .cast()
                .expect("element implements ITfCandidateListUIElementBehavior")
        }
    };
    let elem = behavior();
    // SAFETY: out-of-range check on a live element.
    assert!(unsafe { elem.SetSelection(99) }.is_err());

    let updates = app.elements.updates.get();
    // SAFETY: live element on the service's thread.
    unsafe { elem.SetSelection(2) }.expect("SetSelection(2)");
    assert_eq!(app.candidate_list().unwrap().selection, 2);
    assert_eq!(app.text(), format!("{before}ニホン"));
    assert!(app.elements.updates.get() > updates);

    // SAFETY: live element on the service's thread.
    unsafe { elem.Finalize() }.expect("Finalize");
    assert_eq!(app.text(), format!("{before}ニホン"));
    assert_eq!(compositions(context), 0);
    assert!(app.candidate_list().is_none());

    let before = app.text();
    app.letters("nihon");
    assert!(app.press(VK_SPACE, 0x39, Some(" ")), "Space converts again");
    let elem = behavior();
    // Learning promoted the just-finalized ニホン to slot 0: [ニホン, 日本, にほん].
    assert_eq!(
        app.candidate_list().unwrap().items,
        ["ニホン", "日本", "にほん"]
    );
    // SAFETY: live element on the service's thread.
    unsafe { elem.SetSelection(2) }.expect("SetSelection(2)");
    assert_eq!(app.text(), format!("{before}にほん"));
    // SAFETY: live element on the service's thread.
    unsafe { elem.Abort() }.expect("Abort");
    assert_eq!(app.text(), format!("{before}にほん"));
    assert_eq!(compositions(context), 1, "reading stays in composition");
    assert!(app.candidate_list().is_none());
    assert!(
        app.press(VK_RETURN, 0x1C, Some("\n")),
        "Enter commits restored reading"
    );
    assert_eq!(app.text(), format!("{before}にほん"));
    assert_eq!(compositions(context), 0);

    app.elements.draws_itself.set(false);
    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");
}

/// Real Windows apps using TSF (Chrome, Edge, Electron/VS Code, Windows
/// Terminal) also set `TF_SS_TRANSITORY` on their text store, whereas only
/// legacy IMM32 bridges (CUAS, e.g. Excel) also set the CUAS emulated
/// compartment on the `ITfDocumentMgr`, and Edit/RichEdit controls point
/// `GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT` to a full parent document.
/// Under a Korean keyboard, TSF-native `TF_SS_TRANSITORY` apps must compose
/// Japanese inline, while `document_kind` classifies real TSF compartments.
fn transitory_tsf_app_and_cuas_distinction(app: &Application, context: &ITfContext, client: u32) {
    const GUID_CUAS_EMULATED: GUID = GUID::from_u128(0xa94c5fd2_c471_4031_9546_709c17300cb9);
    let pretend = |name: &str, value: &str| {
        // SAFETY: nothing else reads the environment at the same time.
        unsafe { std::env::set_var(name, value) }
    };
    assert_eq!(document_kind(context), Some(mode::Document::Native));
    pretend("EASIME_DEBUG_KEYBOARD", "0412");
    pretend("EASIME_DEBUG_TRANSITORY", "0");

    // Part A: Chromium / Windows Terminal simulation (TSF-native with TF_SS_TRANSITORY).
    app.static_flags.set(TS_SS_TRANSITORY | TS_SS_NOHIDDENTEXT);
    // SAFETY: the context is alive for the call.
    let status = unsafe { context.GetStatus() }.expect("context status");
    assert_ne!(
        status.dwStaticFlags & TF_SS_TRANSITORY,
        0,
        "TSF forwards TS_SS_TRANSITORY"
    );
    assert_eq!(
        document_kind(context),
        Some(mode::Document::TransitoryNative)
    );

    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    let before = app.text();
    app.letters("nihon");
    assert_eq!(
        app.text(),
        format!("{before}にほn"),
        "TSF-native TF_SS_TRANSITORY apps compose Japanese inline"
    );
    assert_eq!(compositions(context), 1);
    assert!(
        candidate_box().is_none(),
        "reading stays in the document, not the fallback window"
    );
    assert!(app.press(VK_SPACE, 0x39, Some(" ")));
    assert_eq!(app.text(), format!("{before}日本"));
    assert!(candidate_box().is_some());
    assert!(app.press(VK_RETURN, 0x1C, Some("\n")));
    assert_eq!(app.text(), format!("{before}日本"));
    assert_eq!(compositions(context), 0);
    assert!(candidate_box().is_none());

    app.static_flags.set(0);
    pretend("EASIME_DEBUG_KEYBOARD", "0409");
    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");

    // Part B: Real `ITfDocumentMgr` compartment classification on throwaway
    // documents. Setting `msctf.dll`'s internal `GUID_COMPARTMENT_CTFIME_DIMFLAGS`
    // (`GUID_CUAS_EMULATED`) on the focused document causes `ITfKeystrokeMgr::TestKeyDown`
    // to skip direct TSF key routing; end-to-end outside reading typing and
    // `ShiftStart` commits are verified in `a_reading_kept_out_of_the_document`.
    let make_doc = |flags: u32| -> (ITfDocumentMgr, ITfContext) {
        let store: ITextStoreACP = TextStore {
            field: Rc::new(RefCell::new(Field::default())),
            static_flags: Rc::new(Cell::new(flags)),
            sink: RefCell::new(None),
            locked: Cell::new(false),
        }
        .into();
        // SAFETY: the thread manager is alive; out pointers live for the call.
        let doc = unsafe { app.thread_manager.CreateDocumentMgr() }.expect("document manager");
        let mut ctx = None;
        let mut cookie = 0;
        let store_unknown: IUnknown = store.cast().unwrap();
        // SAFETY: as above.
        unsafe { doc.CreateContext(client, 0, &store_unknown, &mut ctx, &mut cookie) }
            .expect("context over probe text store");
        let ctx = ctx.expect("probe context");
        // SAFETY: the document manager and context are alive for the call.
        unsafe { doc.Push(&ctx) }.expect("pushing probe context");
        (doc, ctx)
    };

    let (probe_doc, probe_ctx) = make_doc(TS_SS_TRANSITORY);
    assert_eq!(
        document_kind(&probe_ctx),
        Some(mode::Document::TransitoryNative)
    );

    let doc_compartments: ITfCompartmentMgr = probe_doc.cast().unwrap();
    // SAFETY: the compartment manager is alive; GUID and VARIANT live for the call.
    let cuas = unsafe { doc_compartments.GetCompartment(&GUID_CUAS_EMULATED) }.unwrap();
    // SAFETY: as above.
    unsafe { cuas.SetValue(client, &VARIANT::from(1i32)) }.expect("setting CUAS flag");
    assert_eq!(
        document_kind(&probe_ctx),
        Some(mode::Document::LegacyBridge)
    );

    let (parent_doc, _parent_ctx) = make_doc(0);
    // SAFETY: as above.
    let parent_comp =
        unsafe { doc_compartments.GetCompartment(&GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT) }
            .unwrap();
    let parent_unknown: IUnknown = parent_doc.cast().unwrap();
    // SAFETY: as above.
    unsafe { parent_comp.SetValue(client, &VARIANT::from(parent_unknown)) }
        .expect("setting transitory extension parent");
    assert_eq!(
        document_kind(&probe_ctx),
        Some(mode::Document::TransitoryExtension),
        "a full parent takes precedence over CUAS"
    );

    // SAFETY: probe documents are alive for cleanup.
    let _ = unsafe { probe_doc.Pop(0) };
    // SAFETY: as above.
    let _ = unsafe { parent_doc.Pop(0) };
    assert_eq!(document_kind(context), Some(mode::Document::Native));
}

/// A program on the old input method interface, easime chosen under the Korean
/// keyboard: such a program keeps only a Korean syllable as a composition and
/// ends any other after every key (Japanese `nihon` came out as `nいhおn` in
/// Excel). So a Japanese reading is not written into the document: easime's
/// window shows it, and only what is finished is written, once.
fn a_reading_kept_out_of_the_document(app: &Application, context: &ITfContext) {
    let pretend = |name: &str, value: &str| {
        // SAFETY: nothing else reads the environment at the same time.
        unsafe { std::env::set_var(name, value) }
    };
    pretend("EASIME_DEBUG_KEYBOARD", "0412");
    pretend("EASIME_DEBUG_TRANSITORY", "1");

    // Korean is composed in the document as ever, as an interim character.
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    let before = app.text();
    app.letters("g");
    assert_eq!(app.text(), format!("{before}ㅎ"));
    assert_eq!(compositions(context), 1);
    assert!(app.selection().1, "the syllable is the interim character");
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), before);

    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    app.letters("nihon");
    assert_eq!(app.text(), before, "the reading is not in the document");
    assert_eq!(compositions(context), 0, "and no composition is");
    assert!(
        candidate_box().is_some(),
        "easime's window shows the reading"
    );
    // The reading is edited where it is.
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), before, "Backspace took a letter of the reading");
    app.letters("n");
    // Space converts, Enter takes the candidate: written once, as finished text.
    assert!(app.press(VK_SPACE, 0x39, Some(" ")));
    assert_eq!(app.text(), before);
    let listed = app.candidate_list().expect("the candidates are up");
    // The earlier UI-element test committed にほん, so learning promotes it first.
    assert_eq!(listed.items, ["にほん", "日本", "ニホン"]);
    assert!(app.press(VK_SPACE, 0x39, Some(" ")));
    assert!(app.press(VK_RETURN, 0x1C, Some("\n")));
    assert_eq!(app.text(), format!("{before}日本"));
    assert_eq!(compositions(context), 0);
    assert!(
        candidate_box().is_none(),
        "the window is gone with the reading"
    );
    // Kana alone: Enter writes the reading.
    app.letters("ni");
    assert!(candidate_box().is_some());
    assert!(app.press(VK_RETURN, 0x1C, Some("\n")));
    assert_eq!(app.text(), format!("{before}日本に"));
    // A switch of language finishes the reading: nothing is lost.
    app.letters("ho");
    assert_eq!(app.text(), format!("{before}日本に"));
    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");
    assert_eq!(app.text(), format!("{before}日本にほ"));
    assert!(candidate_box().is_none());

    pretend("EASIME_DEBUG_TRANSITORY", "0");
    pretend("EASIME_DEBUG_KEYBOARD", "0409");
}

/// Space, Enter and the like after a syllable are the application's, and the
/// syllable is finished first. easime must say no when it is *asked* about
/// such a key and have finished the syllable by then: a program on the old
/// input method interface turns a key easime said yes to into "the input
/// method has it", and a key that is then passed on is gone (the first Space
/// after a syllable in Excel under a Japanese keyboard, 2026-12-04).
fn a_key_of_the_applications_finishes_while_asked(app: &Application, context: &ITfContext) {
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    let before = app.text();
    for (vk, scan) in [(VK_SPACE, 0x39), (VK_RETURN, 0x1C), (0x31, 0x02)] {
        app.letters("gk");
        assert_eq!(compositions(context), 1);
        assert!(!app.asked(vk, scan), "{vk:#x} is not easime's");
        assert_eq!(
            compositions(context),
            0,
            "the syllable is finished by the time easime has answered"
        );
        assert!(!app.asked(vk, scan), "asked again: still no");
        assert!(
            !app.given(vk, scan),
            "given all the same: nothing left to do"
        );
    }
    assert_eq!(
        app.text(),
        format!("{before}하하하"),
        "nothing lost or doubled"
    );
    // A program that does not ask first: the key finishes and is passed on.
    app.letters("gk");
    assert!(!app.given(VK_SPACE, 0x39));
    assert_eq!(compositions(context), 0);
    assert_eq!(app.text(), format!("{before}하하하하"));
    // A key easime takes is taken both times.
    app.letters("gk");
    assert!(app.asked(VK_BACK, 0x0E), "Backspace edits the syllable");
    assert_eq!(
        app.text(),
        format!("{before}하하하하하"),
        "asking changed nothing"
    );
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert!(app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), format!("{before}하하하하"));
    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");
}

/// Whether the kana lock of this thread is on (the toggle of the key 0x15).
fn kana_lock() -> bool {
    let mut state = [0u8; 256];
    // SAFETY: the buffer is the 256 bytes the call wants.
    unsafe { GetKeyboardState(&mut state) }.expect("the keyboard state");
    state[0x15] & 1 != 0
}

fn set_kana_lock(on: bool) {
    let mut state = [0u8; 256];
    // SAFETY: the buffers are the 256 bytes the calls want.
    unsafe { GetKeyboardState(&mut state) }.expect("the keyboard state");
    state[0x15] = u8::from(on);
    unsafe { SetKeyboardState(&state) }.expect("setting the keyboard state");
    assert_eq!(kana_lock(), on);
}

/// easime chosen under the Japanese keyboard of Windows. The input modes are
/// the Japanese ones, and the kana lock is turned off before a key is left to
/// the application: with it on, a Japanese keyboard layout types half-width
/// katakana for the letters easime passes on in English. The lock is the
/// toggle of the key 0x15, which under a Korean keyboard is Windows' own
/// Hangul mode and is left alone there.
fn the_japanese_keyboard(app: &Application) {
    let keyboard = |lang_id: &str| {
        // SAFETY: nothing else reads the environment at the same time.
        unsafe { std::env::set_var("EASIME_DEBUG_KEYBOARD", lang_id) }
    };
    keyboard("0411");
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    assert_eq!(
        app.input_mode(),
        (Some(1), Some(0x19)),
        "open; native, full shape and roman"
    );
    // Typing Korean is the same under any keyboard.
    let before = app.text();
    app.letters("gk");
    set_kana_lock(true);
    assert!(!app.press(VK_SPACE, 0x39, Some(" ")));
    assert_eq!(app.text(), format!("{before}하 "), "one space, once");
    assert!(!kana_lock(), "turned off before the space went on");
    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");
    assert_eq!(app.input_mode(), (Some(0), Some(0x10)), "closed; roman");

    set_kana_lock(true);
    assert!(
        !app.asked(0x41, 0x1E),
        "English: the letter is the program's"
    );
    assert!(
        !kana_lock(),
        "the kana lock is off before the program makes a character of the key"
    );
    set_kana_lock(true);
    assert!(
        !app.given(0x41, 0x1E),
        "and for a program that does not ask"
    );
    assert!(!kana_lock());

    keyboard("0412");
    set_kana_lock(true);
    assert!(!app.asked(0x41, 0x1E));
    assert!(
        kana_lock(),
        "under a Korean keyboard it is Windows' Hangul mode"
    );
    set_kana_lock(false);
    keyboard("0409");
}

/// An application that ends the composition after every key. What it ended is
/// finished text, as with every Korean input method (a click that ends a
/// composition finishes the syllable): the next jamo starts a new syllable.
/// Nothing may be lost or doubled, and the cursor must be after the ended
/// syllable, not on it as the interim character was: the next thing typed
/// would replace it.
///
/// (Excel's cells showed loose jamo for another reason: the keyboard was never
/// reported as open, see `frontend_tsf::mode`. An earlier attempt took the
/// ended syllable up again; that is not what the other input methods do, and
/// it did not help Excel, whose document keeps no text after a composition.)
fn composition_ended_by_the_application(app: &Application, context: &ITfContext) {
    // The scenario so far ends in English; the cycle goes on to Korean.
    assert!(app.press(VK_HANGUL, 0x72, None), "English to Korean");
    let services: ITfContextOwnerCompositionServices = context
        .cast()
        .expect("the context ends compositions for its owner");
    *app.ends.borrow_mut() = Some(services);
    let before = app.text();
    let cursor_after_text = |app: &Application| {
        let end = app.field.borrow().text.len() as i32;
        assert_eq!(
            app.selection(),
            ((end, end), false),
            "a plain cursor after the ended syllable"
        );
    };

    app.letters("g");
    assert_eq!(app.text(), format!("{before}ㅎ"));
    assert_eq!(compositions(context), 0, "the application ended it");
    cursor_after_text(app);
    app.letters("k");
    assert_eq!(
        app.text(),
        format!("{before}ㅎㅏ"),
        "a new syllable after the ended one, which is neither replaced nor doubled"
    );
    cursor_after_text(app);

    // Backspace and Space find nothing composed: they are the application's.
    assert!(!app.press(VK_BACK, 0x0E, Some("\u{8}")));
    assert_eq!(app.text(), format!("{before}ㅎ"));
    assert!(!app.press(VK_SPACE, 0x39, Some(" ")));
    assert_eq!(app.text(), format!("{before}ㅎ "));

    // A switch finds nothing to finish and writes nothing.
    assert!(app.press(VK_HANGUL, 0x72, None), "Korean to Japanese");
    assert!(app.press(VK_HANGUL, 0x72, None), "Japanese to English");
    assert_eq!(app.text(), format!("{before}ㅎ "));

    *app.ends.borrow_mut() = None;
}

/// The places Windows keeps for a text service's options (the keyboard's
/// options in the Settings app, the old "Text Services and Input Languages"
/// panel) make the service by its class id and ask it for `ITfFnConfigure`.
/// easime answers with its name; `Show` opens the settings app, which the
/// test's DLL has no copy of next to it, so it must say it could not.
fn options_entry() {
    // SAFETY: COM calls on interfaces made here; the values are plain.
    unsafe {
        let configure: ITfFnConfigure = CoCreateInstance(
            &registration::guid(profiles::CLSID),
            None,
            CLSCTX_INPROC_SERVER,
        )
        .expect("the service answers for ITfFnConfigure");
        let function: ITfFunction = configure.cast().expect("a configure is a function");
        assert_eq!(function.GetDisplayName().unwrap().to_string(), "easime");
        let shown = configure.Show(
            HWND::default(),
            0x0412,
            &registration::guid(profiles::CLSID),
        );
        assert!(
            shown.is_err(),
            "no settings app next to the test's DLL: Show says so"
        );
    }
}

/// A menu that remembers what was added to it: (id, flags, text).
#[implement(ITfMenu)]
struct Menu {
    items: RefCell<Vec<(u32, u32, String)>>,
}

impl ITfMenu_Impl for Menu_Impl {
    fn AddMenuItem(
        &self,
        id: u32,
        flags: u32,
        _bitmap: HBITMAP,
        _mask: HBITMAP,
        text: &PCWSTR,
        length: u32,
        _sub_menu: OutRef<ITfMenu>,
    ) -> Result<()> {
        let name = if text.is_null() || length == 0 {
            String::new()
        } else {
            // SAFETY: TSF's contract: `length` UTF-16 units at `text`.
            String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text.0, length as usize) })
        };
        self.items.borrow_mut().push((id, flags, name));
        Ok(())
    }
}

/// The button in the notification area (`frontend_tsf::langbar`), as TSF shows
/// it: it is on the language bar, shown in the tray, says the language with
/// its letter, its tooltip and an icon, follows a switch, and a click or a menu
/// choice switches the language without a key.
fn language_bar(app: &Application, context: &ITfContext) {
    // SAFETY: the interfaces are alive for the calls; the values are plain.
    unsafe {
        let manager: ITfLangBarItemMgr =
            app.thread_manager.cast().expect("the language bar manager");
        let item = manager
            .GetItem(&GUID_LBI_INPUTMODE)
            .expect("easime's button is on the language bar");
        let mut info = TF_LANGBARITEMINFO::default();
        item.GetInfo(&mut info).unwrap();
        assert_eq!(info.clsidService, registration::guid(profiles::CLSID));
        assert!(
            info.dwStyle & TF_LBI_STYLE_SHOWNINTRAY != 0,
            "shown in the notification area"
        );
        let button: ITfLangBarItemButton = item.cast().unwrap();
        let letter = || button.GetText().unwrap().to_string();
        let tooltip = || item.GetTooltipString().unwrap().to_string();

        // The scenario ends in Japanese.
        assert_eq!(letter(), "あ");
        assert_eq!(tooltip(), "easime: 日本語");
        let icon = button.GetIcon().expect("an icon for the tray");
        assert!(!icon.is_invalid(), "the icon exists");
        let _ = DestroyIcon(icon);

        // A left click goes to the next language: the cycle is English,
        // Korean, Japanese, so Japanese goes round to English, whose keys
        // are the application's.
        let before = app.text();
        button
            .OnClick(TF_LBI_CLK_LEFT, Default::default(), std::ptr::null())
            .unwrap();
        assert_eq!(letter(), "A");
        assert_eq!(tooltip(), "easime: English");
        app.letters("gk");
        assert_eq!(app.text(), format!("{before}gk"), "typed as the keys are");
        button
            .OnClick(TF_LBI_CLK_LEFT, Default::default(), std::ptr::null())
            .unwrap();
        assert_eq!(letter(), "한");
        app.letters("gk");
        assert_eq!(app.text(), format!("{before}gk하"));
        assert_eq!(compositions(context), 1, "the syllable is being composed");

        // The menu lists the languages, the current one marked, then the settings.
        let menu = ComObject::new(Menu {
            items: RefCell::new(Vec::new()),
        });
        let interface: ITfMenu = menu.to_interface();
        button.InitMenu(&interface).unwrap();
        let items = menu.get().items.borrow().clone();
        let names: Vec<&str> = items.iter().map(|(_, _, name)| name.as_str()).collect();
        assert_eq!(names[..3], ["English", "한국어", "日本語"]);
        assert_eq!(items[3].1 & TF_LBMENUF_SEPARATOR, TF_LBMENUF_SEPARATOR);
        assert!(names[4].contains("easime"), "the settings entry: {names:?}");
        let checked: Vec<bool> = items[..3]
            .iter()
            .map(|(_, flags, _)| flags & TF_LBMENUF_RADIOCHECKED != 0)
            .collect();
        assert_eq!(
            checked,
            [false, true, false],
            "Korean is the current language"
        );

        // A right click shows the menu itself (a push button has none of
        // Windows' own). A second thread looks for the menu on the screen and
        // closes it, as a user who changes their mind would: nothing is chosen.
        right_click_and_close(&button);
        assert_eq!(letter(), "한", "closing the menu chooses nothing");
        // The menu takes the focus, so the document may finish the syllable
        // (as clicking the taskbar does); what matters is that no text is lost.
        assert_eq!(
            app.text(),
            format!("{before}gk하"),
            "and the text is intact"
        );

        // Choosing a language from the menu finishes what is being composed.
        button.OnMenuSelect(items[2].0).unwrap();
        assert_eq!(letter(), "あ");
        assert_eq!(app.text(), format!("{before}gk하"), "the syllable stays");
        assert_eq!(compositions(context), 0, "and is finished");

        // The switch key moves the button too.
        assert!(app.press(VK_HANGUL, 0x72, None));
        assert_eq!(letter(), "A", "Japanese, then English");
        assert_eq!(tooltip(), "easime: English");
    }
}

/// Right-click the button, which opens its pop-up menu and waits for the user;
/// a second thread finds the menu on the screen and closes it again (Escape, and
/// a request to leave the menu mode). The log says whether the menu was seen.
/// A menu that will not close ends the test run at once instead of hanging it.
fn right_click_and_close(button: &ITfLangBarItemButton) {
    let done = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(AtomicBool::new(false));
    let helper = {
        let (done, seen) = (done.clone(), seen.clone());
        std::thread::spawn(move || {
            let started = Instant::now();
            while !done.load(Ordering::SeqCst) {
                // SAFETY: a window looked up by its class, and plain messages posted to it.
                unsafe {
                    if let Ok(menu) = FindWindowW(w!("#32768"), None)
                        && IsWindowVisible(menu).as_bool()
                    {
                        seen.store(true, Ordering::SeqCst);
                        let _ = PostMessageW(Some(menu), WM_KEYDOWN, WPARAM(0x1B), LPARAM(0));
                        let _ = PostMessageW(Some(menu), WM_KEYUP, WPARAM(0x1B), LPARAM(0));
                        let _ = PostMessageW(Some(menu), WM_CANCELMODE, WPARAM(0), LPARAM(0));
                    }
                }
                if started.elapsed() > Duration::from_secs(30) {
                    eprintln!("the pop-up menu of the button does not close: giving up");
                    std::process::abort();
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        })
    };
    // SAFETY: the interface is alive for the call; the point is plain.
    unsafe { button.OnClick(TF_LBI_CLK_RIGHT, POINT { x: 400, y: 400 }, std::ptr::null()) }
        .unwrap();
    done.store(true, Ordering::SeqCst);
    helper.join().unwrap();
    eprintln!(
        "right click: the pop-up menu was on the screen: {}",
        seen.load(Ordering::SeqCst)
    );
}

/// What an application sets on its own context, as a number.
fn set_compartment(context: &ITfContext, client: u32, which: &GUID, value: i32) {
    let compartments: ITfCompartmentMgr = context.cast().unwrap();
    // SAFETY: the manager is alive; the GUID and the value live for the calls.
    unsafe {
        let compartment = compartments.GetCompartment(which).unwrap();
        compartment
            .SetValue(client, &VARIANT::from(value))
            .expect("setting a compartment of our own context");
    }
}
