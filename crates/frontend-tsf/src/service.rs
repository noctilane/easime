//! The text service itself: the COM object Windows creates in every
//! application that lets the user type, and the factory that makes it.
//!
//! **What it does.** Windows asks about every key twice, `OnTestKeyDown` ("would
//! you take it?") and `OnKeyDown` (take it). Both go to the [`Typist`] (the part
//! with no Windows API in it, [`crate::typing`]), which decides. What comes back
//! is an edit of the document: finished text, and the text being composed. The
//! composition is a TSF composition: its text is in the document, and the
//! application shows it as composing. The document is only touched inside an
//! *edit session* that TSF grants (`RequestEditSession`), which is what
//! [`EditSession`] is.
//!
//! The composition is underlined through TSF display attributes
//! ([`crate::display`]); the service is their provider. Candidates go to its
//! window, or to an application that draws them itself ([`crate::element`]).
//!
//! The language is also a button in the notification area of the taskbar
//! ([`crate::langbar`]); a click there is not a key, so the service handles it
//! itself (`tray_request`).
//!
//! **Korean the way Windows expects it** ([`crate::mode`]). The service tells
//! Windows that the keyboard is open and in native mode while it composes a
//! language (`publish_mode`, and again before a key if something closed it),
//! and selects the Korean syllable being composed as an *interim character*.
//! Programs that use the old input method interface (Excel's cells) reach the
//! service through a bridge of Windows, which finishes a composition made while
//! the keyboard is closed: every jamo then stood alone. When an application
//! ends a composition, its text is finished text and the engine starts afresh,
//! with the cursor put after the text (`settle_selection`).
//!
//! The active language and last non-English language are shared across
//! applications in the same Windows session ([`crate::shared_mode`]).
//!
//! One service lives per thread of an application, so each has its own typist,
//! and syncs its mode from the shared slot on activation, focus changes, and
//! idle key checks. Everything here runs on that one thread, so plain cells
//! are enough; no cell is borrowed while a call goes out to the application,
//! because the application may call back in.
//!
//! A panic must never take the application down with it: every entry point
//! catches it, writes it to the log and says "not eaten".

use crate::candidate;
use crate::diag;
use crate::display;
use crate::element::{CandidateAction, Candidates};
use crate::indicator::{self, Indicator};
use crate::install;
use crate::keyboard::{self, Activation, Keyboards};
use crate::keys::{self, KeyInfo, KeyboardState};
use crate::langbar::{self, LangBar, Request};
use crate::marks::Mark;
use crate::mode;
use crate::page;
use crate::placement::Rect;
use crate::profiles;
use crate::registration;
use crate::shared_mode::{self, SharedMemory, SharedMode};
use crate::switcher::Switcher;
use crate::typing::{Edit, Outcome, Step, Typist, plan, plan_outside};
use easime_config::{Appearance, Config};
use engine_japanese::loader::Access;
use ime_session::{ConfigReloader, Dictionaries, Session};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_POINTER, E_UNEXPECTED, HWND, LPARAM, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IClassFactory, IClassFactory_Impl,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardState, SetKeyboardState};
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, ITfInputProcessorProfileMgr,
    TF_INPUTPROCESSORPROFILE,
};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED,
    GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION, GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,
    GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT, IEnumTfDisplayAttributeInfo,
    INSERT_TEXT_AT_SELECTION_FLAGS, ITfCompartmentMgr, ITfComposition, ITfCompositionSink,
    ITfCompositionSink_Impl, ITfContext, ITfContextComposition, ITfContextView,
    ITfDisplayAttributeInfo, ITfDisplayAttributeProvider, ITfDisplayAttributeProvider_Impl,
    ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl, ITfFnConfigure, ITfFnConfigure_Impl,
    ITfFunction_Impl, ITfInsertAtSelection, ITfKeyEventSink, ITfKeyEventSink_Impl, ITfKeystrokeMgr,
    ITfLangBarItemMgr, ITfRange, ITfSource, ITfTextInputProcessor, ITfTextInputProcessor_Impl,
    ITfTextInputProcessorEx, ITfTextInputProcessorEx_Impl, ITfThreadMgr, ITfThreadMgrEventSink,
    ITfThreadMgrEventSink_Impl, ITfThreadMgrEx, ITfUIElementMgr, TF_AE_NONE, TF_ANCHOR_END,
    TF_ANCHOR_START, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DEFAULT_SELECTION, TF_E_SYNCHRONOUS,
    TF_ES_ASYNCDONTCARE, TF_ES_READ, TF_ES_READWRITE, TF_ES_SYNC, TF_IAS_QUERYONLY, TF_SELECTION,
    TF_SELECTIONSTYLE, TF_SS_TRANSITORY, TF_TMF_UIELEMENTENABLEDONLY,
};
use windows::core::{
    BOOL, BSTR, GUID, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement,
};

/// How many objects of this DLL are alive (text services and their factories),
/// for `DllCanUnloadNow`.
static IN_USE: AtomicIsize = AtomicIsize::new(0);
/// How many `LockServer(TRUE)` calls are not yet undone.
static LOCKS: AtomicIsize = AtomicIsize::new(0);

/// Whether nothing of this DLL is in use: Windows may unload it only then.
pub fn unloadable() -> bool {
    IN_USE.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0
}

/// Counts an object of this DLL as alive for as long as it lives (a field of
/// the COM objects TSF may keep, such as the display attributes).
pub(crate) struct Alive;

impl Alive {
    pub(crate) fn new() -> Self {
        IN_USE.fetch_add(1, Ordering::SeqCst);
        Alive
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        IN_USE.fetch_sub(1, Ordering::SeqCst);
    }
}

thread_local! {
    /// What this thread remembers about its Windows keyboard. Not in the
    /// service: Windows stops it and starts another when the keyboard changes.
    static KEYBOARDS: RefCell<Keyboards> = RefCell::new(Keyboards::default());
}

/// How often the settings file is looked at for changes.
const CONFIG_POLL: Duration = Duration::from_secs(2);

/// Run `f`; if it panics, log that and answer `fallback` instead of letting the
/// panic cross into the application.
fn guarded<T>(what: &str, fallback: T, f: impl FnOnce() -> T) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => value,
        Err(_) => {
            diag::log(&format!("panic in {what}; the key is passed on"));
            fallback
        }
    }
}

fn keyboard_state() -> KeyboardState {
    let mut state = [0u8; 256];
    // SAFETY: the buffer is the 256 bytes the call wants. A failure leaves it
    // zeroed: no modifier held.
    let _ = unsafe { GetKeyboardState(&mut state) };
    state
}

/// What became of a number in a compartment of the thread.
struct Written {
    /// What it was before (`None`: Windows did not say).
    before: Option<i32>,
    /// What it is after, read back (`None`: Windows did not say).
    after: Option<i32>,
    /// Whether it was written (it was not already the number wanted).
    changed: bool,
}

/// Set a number in a compartment of the thread (the values Windows keeps for the
/// keyboard of a thread), unless it already is that number.
fn set_thread_number(
    thread_manager: &ITfThreadMgr,
    client_id: u32,
    which: &GUID,
    value: i32,
) -> Result<Written> {
    let compartments: ITfCompartmentMgr = thread_manager.cast()?;
    // SAFETY: the manager is alive; the GUID and the value live for the calls.
    let compartment = unsafe { compartments.GetCompartment(which) }?;
    let read = || {
        // SAFETY: the compartment is alive for the call.
        unsafe { compartment.GetValue() }
            .ok()
            .and_then(|value| i32::try_from(&value).ok())
    };
    let before = read();
    if before == Some(value) {
        return Ok(Written {
            before,
            after: before,
            changed: false,
        });
    }
    // SAFETY: as above.
    unsafe { compartment.SetValue(client_id, &VARIANT::from(value)) }?;
    Ok(Written {
        before,
        after: read(),
        changed: true,
    })
}

/// A number of a compartment for the log: hexadecimal, or that Windows did not
/// say.
fn shown(value: Option<i32>) -> String {
    value.map_or_else(|| "unread".to_owned(), |value| format!("{value:04X}"))
}

/// A value the tests put in the place of what Windows says (an environment
/// variable): the automatic tests run where only an English keyboard and
/// programs that speak TSF exist. Looked for once (`present`); read again on
/// every use only if it was there, so a test can change it.
fn debug_value(present: &std::sync::OnceLock<bool>, name: &str) -> Option<String> {
    if !*present.get_or_init(|| std::env::var_os(name).is_some()) {
        return None;
    }
    std::env::var(name).ok()
}

/// The Windows language to take the active keyboard to be listed under
/// (`EASIME_DEBUG_KEYBOARD`, four hex digits such as `0411`), if a test says.
fn debug_keyboard() -> Option<u16> {
    static PRESENT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    debug_value(&PRESENT, "EASIME_DEBUG_KEYBOARD")
        .and_then(|text| u16::from_str_radix(text.trim(), 16).ok())
        .filter(|&lang_id| lang_id != 0)
}

/// Undocumented CUAS compartment GUID on `ITfDocumentMgr`: when its `VT_I4`
/// value has bit `0x01` set, the document is an IMM32 bridge rather than a
/// TSF-capable text store.
const GUID_CUAS_EMULATED_DOCUMENT_MGR: GUID =
    GUID::from_u128(0xa94c5fd2_c471_4031_9546_709c17300cb9);

/// The document kind forced by tests (`EASIME_DEBUG_TRANSITORY=1`), if set.
/// `"0"` (or unset) leaves real TSF document inspection active.
fn debug_document() -> Option<mode::Document> {
    static PRESENT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    debug_value(&PRESENT, "EASIME_DEBUG_TRANSITORY")
        .and_then(|text| (text.trim() == "1").then_some(mode::Document::LegacyBridge))
}

/// What the service is in the middle of when the application calls back into
/// it (for the log line of a composition the application ended).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doing {
    /// Nothing: the call comes between two keys.
    Nothing,
    /// Handling a key, outside an edit of the document.
    Key,
    /// Editing the document.
    Edit,
}

/// How many times a kind of line is written to the log before only every
/// so-manyth is ([`worth_logging`]).
const LOG_FIRST: u32 = 10;

/// Whether the `count`th line of a kind is written: the first ones, then one
/// each time the count doubles, so a program that ends a composition on every
/// key does not fill the log.
fn worth_logging(count: u32) -> bool {
    count <= LOG_FIRST || count.is_power_of_two()
}

/// What kind of document `context` belongs to, separating full TSF
/// contexts (including Chromium/Terminal `TF_SS_TRANSITORY` stores and
/// Edit/RichEdit transitory extensions) from legacy IMM32 CUAS bridges.
pub fn document_kind(context: &ITfContext) -> Option<mode::Document> {
    // SAFETY: the context is alive for the call.
    let status = unsafe { context.GetStatus() }.ok()?;
    let transitory = status.dwStaticFlags & TF_SS_TRANSITORY != 0;
    if !transitory {
        return Some(mode::Document::Native);
    }
    // SAFETY: the context is alive for the call.
    let document_mgr = unsafe { context.GetDocumentMgr() }.ok();
    let (has_full_parent, cuas_emulated) = document_mgr
        .as_ref()
        .and_then(|doc| doc.cast::<ITfCompartmentMgr>().ok().map(|mgr| (doc, mgr)))
        .map(|(doc, compartments)| {
            // SAFETY: the compartment manager is alive and the GUIDs live for the calls.
            let has_full_parent = unsafe {
                compartments
                    .GetCompartment(&GUID_COMPARTMENT_TRANSITORYEXTENSION_PARENT)
                    .and_then(|compartment| compartment.GetValue())
            }
            .ok()
            .and_then(|value| IUnknown::try_from(&value).ok())
            .and_then(|unknown| unknown.cast::<ITfDocumentMgr>().ok())
            .filter(|parent| parent != doc)
            .and_then(|parent| unsafe { parent.GetTop() }.ok())
            .and_then(|parent_ctx| unsafe { parent_ctx.GetStatus() }.ok())
            .is_some_and(|parent_status| parent_status.dwStaticFlags & TF_SS_TRANSITORY == 0);
            // SAFETY: as above.
            let cuas_emulated = unsafe {
                compartments
                    .GetCompartment(&GUID_CUAS_EMULATED_DOCUMENT_MGR)
                    .and_then(|compartment| compartment.GetValue())
            }
            .ok()
            .and_then(|value| i32::try_from(&value).ok())
            .is_some_and(|value| value & 1 != 0);
            (has_full_parent, cuas_emulated)
        })
        .unwrap_or((false, false));
    Some(mode::classify_document(
        transitory,
        has_full_parent,
        cuas_emulated,
    ))
}

/// The kind of document for the rules of [`mode`] and [`keyboard`]: what the
/// tests say, what Windows says, or else the program's own.
fn document_of(context: &ITfContext) -> mode::Document {
    debug_document()
        .or_else(|| document_kind(context))
        .unwrap_or(mode::Document::Native)
}

/// Query the cursor's insertion range without passing Rust's non-null empty
/// slice pointer across COM.
///
/// # Safety
/// Must be called inside an edit session whose `cookie` grants access to `insert`.
unsafe fn query_insertion_range(insert: &ITfInsertAtSelection, cookie: u32) -> Result<ITfRange> {
    let mut raw = std::ptr::null_mut();
    // SAFETY: `insert` is valid; `pchText` is null with `cch == 0`.
    unsafe {
        (Interface::vtable(insert).InsertTextAtSelection)(
            Interface::as_raw(insert),
            cookie,
            TF_IAS_QUERYONLY,
            PCWSTR::null(),
            0,
            &mut raw,
        )
    }
    .ok()?;
    if raw.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: `InsertTextAtSelection` succeeded and gave an owned non-null `ITfRange`.
    Ok(unsafe { ITfRange::from_raw(raw) })
}

/// Replace `range` with `wide`, passing a static NUL pointer with zero length
/// when `wide` is empty (never Rust's dangling empty-slice address, and never
/// null since stores like Chromium reject null pointers even when `cch == 0`).
///
/// # Safety
/// Must be called inside a write edit session whose `cookie` grants write access to `range`.
unsafe fn set_range_text(range: &ITfRange, cookie: u32, wide: &[u16]) -> Result<()> {
    if wide.is_empty() {
        static EMPTY: [u16; 1] = [0];
        // SAFETY: `range` is valid; `EMPTY` is a readable `'static` NUL pointer with `cch == 0`.
        unsafe {
            (Interface::vtable(range).SetText)(
                Interface::as_raw(range),
                cookie,
                0,
                PCWSTR(EMPTY.as_ptr()),
                0,
            )
        }
        .ok()
    } else {
        // SAFETY: `range` is alive and `wide` lives for the call.
        unsafe { range.SetText(cookie, 0, wide) }
    }
}

/// Make `range` the selection of `context`: the interim character of a Korean
/// syllable (`interim`, the range covers the syllable) or a plain cursor.
fn select(context: &ITfContext, cookie: u32, range: ITfRange, interim: bool) -> Result<()> {
    let mut selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(range)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: interim.into(),
        },
    };
    // SAFETY: the selection holds a live range; TSF takes its own reference.
    let set = unsafe { context.SetSelection(cookie, std::slice::from_ref(&selection)) };
    // SAFETY: the range was put there above and is released once.
    unsafe { ManuallyDrop::drop(&mut selection.range) };
    set
}

/// A composition is about to end, or has just been ended by the application: if
/// the selection still covers its text (the interim character of a Korean
/// syllable), put the cursor after the text instead. Left as it is, the next
/// thing typed would replace the syllable. A selection the application put
/// somewhere else is its own business.
fn settle_selection(context: &ITfContext, composition: &ITfComposition, cookie: u32) -> Result<()> {
    // SAFETY: the composition, the context and the ranges are alive for the calls.
    let range = unsafe { composition.GetRange() }?;
    if unsafe { range.IsEmpty(cookie) }?.as_bool() {
        return Ok(());
    }
    let mut selection = [TF_SELECTION::default()];
    let mut fetched = 0;
    // SAFETY: the buffer holds the one selection asked for.
    unsafe { context.GetSelection(cookie, TF_DEFAULT_SELECTION, &mut selection, &mut fetched) }?;
    // SAFETY: the range was handed to us by GetSelection; taken once.
    let Some(selected) = (unsafe { ManuallyDrop::take(&mut selection[0].range) }) else {
        return Ok(());
    };
    // SAFETY: as above.
    let covers = unsafe { selected.IsEqualStart(cookie, &range, TF_ANCHOR_START) }?.as_bool()
        && unsafe { selected.IsEqualEnd(cookie, &range, TF_ANCHOR_END) }?.as_bool();
    if !covers {
        return Ok(());
    }
    // SAFETY: as above.
    unsafe { range.Collapse(cookie, TF_ANCHOR_END) }?;
    select(context, cookie, range, false)
}

/// Whether the application asks text services to leave this context's keys
/// alone: a password field (keyboard disabled) or a place that takes no text,
/// such as a web page itself (an empty context, where letters are shortcuts).
/// TSF leaves honoring this to the text service.
fn keys_not_ours(context: Option<&ITfContext>) -> bool {
    why_not_ours(context).is_some()
}

/// Why the application asks text services to leave this context's keys alone,
/// in words for the log; `None` if it does not.
fn why_not_ours(context: Option<&ITfContext>) -> Option<&'static str> {
    let context = context?;
    let compartments = context.cast::<ITfCompartmentMgr>().ok()?;
    [
        (GUID_COMPARTMENT_KEYBOARD_DISABLED, "keyboard disabled"),
        (GUID_COMPARTMENT_EMPTYCONTEXT, "empty context"),
    ]
    .iter()
    .find(|(which, _)| {
        // SAFETY: the compartment manager is alive; the GUID lives for the call.
        unsafe { compartments.GetCompartment(which) }
            .and_then(|compartment| unsafe { compartment.GetValue() })
            .ok()
            .and_then(|value| i32::try_from(&value).ok())
            .is_some_and(|value| value != 0)
    })
    .map(|(_, why)| *why)
}

/// What TSF gave the service when it was activated.
struct Activated {
    thread_manager: ITfThreadMgr,
    client_id: u32,
    /// Where the thread sink was registered, to take it away again.
    thread_sink_cookie: u32,
    /// Which keyboard of Windows is active (easime under which language).
    profiles: Option<ITfInputProcessorProfileMgr>,
}

/// The composition that is going on, and the context it is in.
struct Composing {
    context: ITfContext,
    composition: ITfComposition,
}

/// The text service of one thread of one application.
#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfThreadMgrEventSink,
    ITfDisplayAttributeProvider,
    ITfFnConfigure
)]
pub struct TextService {
    activated: RefCell<Option<Activated>>,
    typist: RefCell<Option<Typist>>,
    reloader: RefCell<Option<ConfigReloader>>,
    /// Session-local shared input mode slot across Windows applications.
    shared: RefCell<Option<SharedMemory>>,
    /// Sequence number last published or applied from `shared`.
    shared_seq: Cell<u64>,
    /// The box that says which language is on, and whether and how long to show it.
    indicator: RefCell<Indicator>,
    /// The candidates while a conversion is going on.
    candidates: Candidates,
    /// The application shows text service windows only as TSF UI elements
    /// (some full-screen programs): the mode box, which is not one, stays away.
    ui_elements_only: Cell<bool>,
    appearance: RefCell<Appearance>,
    /// Whether to share the active input language across applications.
    share_mode: Cell<bool>,
    /// Whether the log already says that no cursor position could be found.
    told_no_caret: Cell<bool>,
    /// What the log last said about whether the keys of the text field are
    /// ours: `None` = nothing yet, `Some(None)` = ours, `Some(Some(why))` = the
    /// application asked us to stay out of the way.
    told_keys: Cell<Option<Option<&'static str>>>,
    /// How many input mode changes the log has.
    told_mode: Cell<u32>,
    /// How often the kana lock was released.
    released_kana: Cell<u32>,
    /// How many compositions the application ended.
    ended: Cell<u32>,
    /// How often a key of the application's finished a composition while
    /// easime was asked about it.
    finished_asking: Cell<u32>,
    /// What the service is in the middle of.
    doing: Cell<Doing>,
    /// The text field whose reading is kept out of the document and shown in
    /// easime's window ([`mode::composes_outside`]), while there is one.
    outside: RefCell<Option<ITfContext>>,
    /// Whether the log already says that a reading is kept out of a document.
    told_outside: Cell<bool>,
    /// Whether the log already says where the first reading went.
    told_reading: Cell<bool>,
    /// The Windows language of the active keyboard, last seen (0: not yet).
    keyboard: Cell<u16>,
    /// Runs [`TextService::fit_keyboard`] once the thread is done with what it
    /// is doing.
    switcher: RefCell<Switcher>,
    /// The keyboard is to be fitted when what is being composed is finished.
    fit_later: Cell<bool>,
    /// The mode box is to be shown once the service runs: the user chose this
    /// language, and the service that showed it was stopped for the keyboard.
    show_box: Cell<bool>,
    /// Whether the log already says that there is no keyboard to move to.
    told_no_keyboard: Cell<bool>,
    /// Shared with the edit sessions, which start and end compositions.
    composing: Rc<RefCell<Option<Composing>>>,
    /// TSF's numbers for the underlines, once asked for (`None` if TSF would
    /// not give them: the composition is then not underlined).
    atoms: Cell<Option<Option<[u32; 3]>>>,
    /// The button in the notification area ([`crate::langbar`]).
    langbar: RefCell<Option<LangBar>>,
    /// The service as the sink of its own compositions, kept from the
    /// activation on: what starts outside a key (the language bar) edits the
    /// document too, and the edit needs the sink.
    self_sink: RefCell<Option<ITfCompositionSink>>,
}

impl TextService {
    pub fn new() -> Self {
        IN_USE.fetch_add(1, Ordering::SeqCst);
        Self {
            activated: RefCell::new(None),
            typist: RefCell::new(None),
            reloader: RefCell::new(None),
            shared: RefCell::new(None),
            shared_seq: Cell::new(0),
            indicator: RefCell::new(Indicator::default()),
            candidates: Candidates::default(),
            ui_elements_only: Cell::new(false),
            appearance: RefCell::new(Appearance::default()),
            share_mode: Cell::new(true),
            told_no_caret: Cell::new(false),
            told_keys: Cell::new(None),
            told_mode: Cell::new(0),
            released_kana: Cell::new(0),
            ended: Cell::new(0),
            finished_asking: Cell::new(0),
            doing: Cell::new(Doing::Nothing),
            outside: RefCell::new(None),
            told_outside: Cell::new(false),
            told_reading: Cell::new(false),
            keyboard: Cell::new(0),
            switcher: RefCell::new(Switcher::default()),
            fit_later: Cell::new(false),
            show_box: Cell::new(false),
            told_no_keyboard: Cell::new(false),
            composing: Rc::new(RefCell::new(None)),
            atoms: Cell::new(None),
            langbar: RefCell::new(None),
            self_sink: RefCell::new(None),
        }
    }
}

impl Default for TextService {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TextService {
    fn drop(&mut self) {
        IN_USE.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The language bar menu's entry that opens the settings, in the language of
/// the user's Windows (Korean or English).
fn langbar_settings_text() -> String {
    let korean = easime_config::system_language_tags()
        .first()
        .is_some_and(|tag| tag.to_ascii_lowercase().starts_with("ko"));
    if korean {
        "easime 설정…".to_owned()
    } else {
        "easime settings…".to_owned()
    }
}

/// The settings the cycle runs with (see [`profiles::effective_config`]).
fn cycle_config(config: &Config) -> Config {
    profiles::effective_config(
        config,
        &easime_config::system_languages(),
        &profiles::TYPEABLE,
        profiles::HOME,
    )
}

/// The file name of the program the service runs in, for the log (which of the
/// programs that share the log a line is about).
fn program_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "an unknown program".to_owned())
}

/// The input method this thread starts with: the user's settings, with the
/// languages of the one easime profile as the cycle (English, then each language).
fn make_typist() -> (Typist, Option<ConfigReloader>, Config) {
    let config = Config::load().unwrap_or_else(|why| {
        diag::log(&format!("settings not read, using the defaults: {why}"));
        Config::default()
    });
    diag::set_log_keys(config.general.debug_key_log);
    let cycle = cycle_config(&config);
    diag::log(&format!(
        "start in {} (build {}): languages {:?}, switch key {:?}",
        program_name(),
        env!("EASIME_COMMIT"),
        cycle.languages.enabled.clone().unwrap_or_default(),
        config.shortcuts.toggle_key
    ));
    // Opened when a word is first converted, mapped so that every application
    // using it shares one copy, from the folder next to this DLL.
    let dictionary = Dictionaries::on_first_lookup(
        install::dictionary_dirs(
            engine_japanese::loader::user_dictionary_dir(),
            crate::exports::dll_path().as_deref(),
        ),
        Access::Map,
        diag::log,
    );
    let session = Session::new(&cycle, dictionary, Box::new(diag::log));
    let reloader = easime_config::config_path().map(|path| ConfigReloader::new(path, CONFIG_POLL));
    let mut typist = Typist::new(session, config.shortcuts.toggle_key);
    typist.set_shortcuts(config.shortcuts.clone());
    // The service shows candidates itself (`candidate`); a conversion whose
    // window cannot be shown is taken back (`show_candidates`).
    typist.set_candidate_window(true);
    (typist, reloader, config)
}

impl TextService_Impl {
    /// Start serving: take the key sink and the thread sink, and remember what
    /// TSF gave us.
    fn activate(&self, thread_manager: &ITfThreadMgr, client_id: u32) -> Result<()> {
        if self.activated.borrow().is_some() {
            return Ok(());
        }
        let sink: ITfKeyEventSink = self.to_interface();
        let keystrokes: ITfKeystrokeMgr = thread_manager.cast()?;
        // SAFETY: both interfaces are alive for the call.
        unsafe { keystrokes.AdviseKeyEventSink(client_id, &sink, true) }
            .map_err(|e| windows::core::Error::new(e.code(), format!("AdviseKeyEventSink: {e}")))?;

        let thread_sink: ITfThreadMgrEventSink = self.to_interface();
        let advised = thread_manager.cast::<ITfSource>().and_then(|source| {
            // SAFETY: the sink is alive for the call.
            unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink) }
        });
        let cookie = match advised {
            Ok(cookie) => cookie,
            Err(e) => {
                // Activation fails: TSF will not call Deactivate, so the key
                // sink must not stay behind holding this service.
                // SAFETY: the interface is alive for the call.
                let _ = unsafe { keystrokes.UnadviseKeyEventSink(client_id) };
                return Err(windows::core::Error::new(
                    e.code(),
                    format!("AdviseSink(thread): {e}"),
                ));
            }
        };

        // SAFETY: the interface is alive for the call.
        let flags = thread_manager
            .cast::<ITfThreadMgrEx>()
            .and_then(|manager| unsafe { manager.GetActiveFlags() })
            .unwrap_or(0);
        let elements_only = flags & TF_TMF_UIELEMENTENABLEDONLY != 0;
        if elements_only {
            diag::log("this program shows text service windows only as UI elements: no mode box");
        }
        self.ui_elements_only.set(elements_only);

        let (typist, reloader, config) = make_typist();
        *self.typist.borrow_mut() = Some(typist);
        *self.reloader.borrow_mut() = reloader;
        self.candidates
            .set_appearance(config.appearance.theme, config.appearance.candidate_scale);
        *self.appearance.borrow_mut() = config.appearance;
        self.share_mode.set(config.languages.share_mode);
        let shared = match SharedMemory::open_default() {
            Ok(memory) => Some(memory),
            Err(e) => {
                diag::log(&format!(
                    "shared input mode unavailable (using per-app mode): {e}"
                ));
                None
            }
        };
        *self.shared.borrow_mut() = shared;
        self.shared_seq.set(0);
        *self.activated.borrow_mut() = Some(Activated {
            thread_manager: thread_manager.clone(),
            client_id,
            thread_sink_cookie: cookie,
            // SAFETY: an in-process COM class of Windows itself.
            profiles: unsafe {
                CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
            }
            .ok(),
        });
        *self.self_sink.borrow_mut() = Some(self.to_interface());
        let activation = KEYBOARDS.with(|k| k.borrow_mut().activated(Instant::now()));
        if let Activation::Moved((language, last), announce) = activation {
            // Go on in the language the keyboard was changed for, whether or
            // not applications share their language. Before the shared one: a
            // choice made in another program meanwhile is the newer one.
            if let Some(typist) = self.typist.borrow_mut().as_mut() {
                typist.sync_shared_mode(SharedMode {
                    seq: 0,
                    language,
                    last,
                });
            }
            self.show_box.set(announce);
        }
        self.sync_shared_mode(false);
        self.add_langbar(thread_manager);
        let service = self.to_object();
        self.candidates.set_handler(Some(Rc::new(move |action| {
            service.get().candidate_request(action);
        })));
        self.release_kana_lock();
        self.publish_mode("start");
        let service = self.to_object();
        self.switcher
            .borrow_mut()
            .set_handler(Rc::new(move || service.get().fit_keyboard()));
        self.ask_for_keyboard();
        Ok(())
    }

    /// Put the button on the language bar (and so in the notification area).
    /// Without it the service works as before, so a failure is only logged.
    fn add_langbar(&self, thread_manager: &ITfThreadMgr) {
        let Ok(manager) = thread_manager.cast::<ITfLangBarItemMgr>() else {
            diag::log("language bar: TSF has no manager for it, no tray button");
            return;
        };
        let state = self
            .typist
            .borrow()
            .as_ref()
            .map(|typist| (typist.language(), typist.cycle().to_vec()));
        let Some((language, cycle)) = state else {
            return;
        };
        // The button asks this service for what the user chose. The loop (the
        // service holds the button, the button the service) is cut in
        // `Deactivate`.
        let service = self.to_object();
        let handler = Box::new(move |request: Request| service.get().tray_request(request));
        match LangBar::add(manager, language, cycle, langbar_settings_text(), handler) {
            Ok(bar) => *self.langbar.borrow_mut() = Some(bar),
            Err(e) => diag::log(&format!("language bar: could not add the button: {e}")),
        }
    }
}

/// What does not need the COM object itself: the rest of the service's work,
/// which the language bar button also calls (`tray_request`).
impl TextService {
    fn client_id(&self) -> Option<u32> {
        self.activated.borrow().as_ref().map(|a| a.client_id)
    }

    /// TSF's manager of UI elements, to hand candidates to an application
    /// that draws them itself.
    fn elements(&self) -> Option<ITfUIElementMgr> {
        self.activated
            .borrow()
            .as_ref()
            .and_then(|a| a.thread_manager.cast().ok())
    }

    /// Make `outcome`'s edit in the document of `context`. Returns false if
    /// the document could not be edited (the failure is in the log).
    fn perform(&self, context: &ITfContext, outcome: &Outcome) -> bool {
        let mut edited = true;
        if let Some(edit) = &outcome.edit {
            let (steps, parts) = self.steps(context, edit);
            if !steps.is_empty()
                && let Err(e) = self.run(context, steps, parts, true)
            {
                diag::log(&format!("could not edit the document: {e}"));
                edited = false;
            }
        }
        // After the edit, so the box sits next to where the cursor is now.
        if let Some(language) = outcome.switched_to {
            diag::log(&format!("language -> {language:?}"));
            self.publish_shared_mode();
            self.show_indicator(context, language);
            self.update_langbar();
            self.language_chosen();
        }
        edited
    }

    /// The user chose a language: the keyboard follows, where it has to.
    fn language_chosen(&self) {
        KEYBOARDS.with(|k| k.borrow_mut().language_chosen());
        self.ask_for_keyboard();
    }

    /// Have [`Self::fit_keyboard`] run when the thread is done with the key or
    /// the focus change it is in the middle of.
    fn ask_for_keyboard(&self) {
        self.switcher.borrow_mut().ask();
    }

    /// The keyboard was to change while something was composed: once that is
    /// over, it can.
    fn fit_when_done(&self) {
        let composing = self
            .typist
            .try_borrow()
            .is_ok_and(|typist| typist.as_ref().is_some_and(Typist::has_composition))
            || self
                .composing
                .try_borrow()
                .is_ok_and(|composing| composing.is_some());
        if self.fit_later.get() && !composing {
            self.ask_for_keyboard();
        }
    }

    /// In a program on the old input method interface, move to easime's entry
    /// under the language that is typed, if the user has it switched on, so the
    /// program composes the text in place ([`keyboard`]). Windows stops this
    /// service on the way and starts it again under the other keyboard.
    fn fit_keyboard(&self) {
        guarded("fit_keyboard", (), || {
            let state = self.typist.borrow().as_ref().map(|typist| {
                (
                    typist.language(),
                    typist.last_language(),
                    typist.has_composition(),
                )
            });
            let Some((language, last, composing)) = state else {
                return;
            };
            let known = self.active_keyboard();
            if let Some(current) = known {
                KEYBOARDS.with(|k| k.borrow_mut().seen(current));
            }
            // Windows may have named the keyboard before this one while it
            // started the service.
            self.publish_mode("keyboard");
            let show_box = self.show_box.take();
            let announce = KEYBOARDS.with(|k| k.borrow_mut().take_announce());
            if composing || self.composing.borrow().is_some() {
                self.fit_later.set(true);
                return;
            }
            self.fit_later.set(false);
            let Some(context) = self.focused_context() else {
                return;
            };
            if show_box {
                self.show_indicator(&context, language);
            }
            // Which keyboard to leave is not guessed.
            let Some(current) = known else {
                return;
            };
            let manager = self
                .activated
                .borrow()
                .as_ref()
                .and_then(|a| a.profiles.clone());
            let Some(manager) = manager else {
                return;
            };
            if keys_not_ours(Some(&context)) {
                return;
            }
            let document = document_of(&context);
            let Some(target) = keyboard::wanted(language, current, document, |lang_id| {
                registration::switched_on(&manager, lang_id)
            }) else {
                if mode::composes_outside(language, current, document)
                    && !self.told_no_keyboard.replace(true)
                {
                    diag::log(&format!(
                        "keyboard: easime is not switched on under the Windows language of {language:?}; staying under {current:04X}"
                    ));
                }
                return;
            };
            let move_it = KEYBOARDS.with(|k| {
                let mut keyboards = k.borrow_mut();
                let may = keyboards.may_move(current, target);
                if may {
                    let announce = announce || show_box;
                    keyboards.moving(target, (language, last), announce, Instant::now());
                }
                may
            });
            if !move_it {
                return;
            }
            diag::log(&format!(
                "keyboard: {current:04X} -> {target:04X} for {language:?}"
            ));
            // This service may be stopped from here on: only the manager is used.
            let (moving, said) = registration::move_to(&manager, target);
            if !moving {
                KEYBOARDS.with(|k| k.borrow_mut().stayed());
            }
            diag::log(&format!("keyboard: {said}"));
        });
    }

    /// Whether what is typed in `context` now is composed outside the document
    /// ([`mode::composes_outside`]).
    fn composes_outside(&self, context: &ITfContext) -> bool {
        let Some(language) = self
            .typist
            .try_borrow()
            .ok()
            .and_then(|typist| typist.as_ref().map(Typist::language))
        else {
            return false;
        };
        mode::composes_outside(language, self.keyboard_language(), document_of(context))
    }

    /// The operations that make `edit` in the document of `context`, with the
    /// underlines of the composition. Where the composition is kept out of the
    /// document, only finished text is written and the field is remembered as
    /// the one whose reading easime's window shows.
    fn steps(&self, context: &ITfContext, edit: &Edit) -> (Vec<Step>, Vec<(Range<usize>, u32)>) {
        let composing = self.composing.borrow().is_some();
        if !self.composes_outside(context) {
            self.outside.borrow_mut().take();
            return (plan(composing, edit), self.parts(&edit.marks));
        }
        if !self.told_outside.replace(true) {
            diag::log(
                "composition: this program uses the old input method interface under a Korean keyboard; the reading is shown in easime's window and only finished text is written",
            );
        }
        *self.outside.borrow_mut() = (!edit.preedit.is_empty()).then(|| context.clone());
        (plan_outside(composing, edit), Vec::new())
    }

    /// Publish this thread's active and last non-English language to the
    /// session-local shared slot after an explicit switch.
    fn publish_shared_mode(&self) {
        if !self.share_mode.get() {
            return;
        }
        let state = self
            .typist
            .borrow()
            .as_ref()
            .map(|typist| (typist.language(), typist.last_language()));
        if let (Some((language, last)), Some(shared)) = (state, self.shared.borrow().as_ref()) {
            let seq = shared.publish(language, last);
            self.shared_seq.set(seq);
        }
    }

    /// Pull a newer mode published by another application in the session when
    /// idle (never interrupts an active composition and never pops up the mode
    /// box on focus entry).
    fn sync_shared_mode(&self, refresh_bar: bool) {
        if !self.share_mode.get() {
            return;
        }
        let Some(remote) = self.shared.borrow().as_ref().and_then(SharedMemory::read) else {
            return;
        };
        if !shared_mode::should_apply(self.shared_seq.get(), remote) {
            return;
        }
        let needs_reload = self.typist.borrow().as_ref().is_some_and(|typist| {
            !typist.has_composition() && !typist.cycle().contains(&remote.language)
        });
        if needs_reload {
            self.reload_settings(None);
        }
        let (applied, changed) = {
            let mut typist = self.typist.borrow_mut();
            let Some(typist) = typist.as_mut() else {
                return;
            };
            if typist.has_composition() {
                (false, None)
            } else {
                (true, typist.sync_shared_mode(remote))
            }
        };
        if !applied {
            return;
        }
        self.shared_seq.set(remote.seq);
        if let Some(language) = changed {
            diag::log(&format!("shared mode -> {language:?}"));
            if refresh_bar {
                self.update_langbar();
            }
            self.ask_for_keyboard();
        }
    }

    /// The button shows the language and the cycle the typist has now.
    fn update_langbar(&self) {
        let state = self
            .typist
            .borrow()
            .as_ref()
            .map(|typist| (typist.language(), typist.cycle().to_vec()));
        // Outside every borrow of ours: TSF asks the button for its icon now.
        let button = self.langbar.borrow().as_ref().map(LangBar::button);
        if let (Some((language, cycle)), Some(button)) = (state, button) {
            button.get().set(language, cycle);
        }
        // And Windows hears of the mode (see `mode`).
        self.publish_mode("switch");
    }

    /// Tell Windows the mode of the keyboard: open and native while easime
    /// composes a language, closed and alphanumeric in English ([`mode`]).
    /// Returns whether Windows had it otherwise. Programs that use the old
    /// input method interface read these values, and Windows finishes a
    /// composition that goes on while the keyboard is closed.
    ///
    /// A change is in the log with the numbers before and after (`why` says
    /// what made easime look), so that a program and easime writing over each
    /// other's values shows there.
    fn publish_mode(&self, why: &str) -> bool {
        let keyboard = self.keyboard_language();
        let Some((thread_manager, client_id)) = self
            .activated
            .borrow()
            .as_ref()
            .map(|a| (a.thread_manager.clone(), a.client_id))
        else {
            return false;
        };
        let Some(language) = self
            .typist
            .try_borrow()
            .ok()
            .and_then(|typist| typist.as_ref().map(Typist::language))
        else {
            return false;
        };
        let wanted = mode::of(language, keyboard);
        let mut said = Vec::new();
        let mut changed = false;
        for (which, value, name) in [
            (
                GUID_COMPARTMENT_KEYBOARD_OPENCLOSE,
                i32::from(wanted.open),
                "open",
            ),
            (
                GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION,
                wanted.conversion as i32,
                "conversion",
            ),
        ] {
            match set_thread_number(&thread_manager, client_id, &which, value) {
                Ok(written) if written.changed => {
                    changed = true;
                    let mut line = format!("{name} {} -> {value:04X}", shown(written.before));
                    if written.after != Some(value) {
                        line.push_str(&format!(" (Windows now says {})", shown(written.after)));
                    }
                    said.push(line);
                }
                Ok(_) => {}
                Err(e) => said.push(format!("{name} could not be set: {e}")),
            }
        }
        if !said.is_empty() {
            let told = self.told_mode.get() + 1;
            self.told_mode.set(told);
            if worth_logging(told) {
                diag::log(&format!(
                    "input mode ({why}, #{told}): {}; keyboard {keyboard:04X}, typing {language:?}",
                    said.join(", ")
                ));
            }
        }
        changed
    }

    /// Under a Japanese keyboard: turn the kana lock off if it is on
    /// ([`mode::kana_locked`]), before the application translates a key that
    /// easime leaves to it. The thread's own keyboard state, nothing of the
    /// system's.
    fn release_kana_lock(&self) {
        let mut state = keyboard_state();
        if !mode::kana_locked(self.keyboard_language(), state[mode::VK_KANA]) {
            return;
        }
        state[mode::VK_KANA] &= !1;
        // SAFETY: the buffer is the 256 bytes the call wants.
        let set = unsafe { SetKeyboardState(&state) };
        let count = self.released_kana.get() + 1;
        self.released_kana.set(count);
        if worth_logging(count) {
            diag::log(&match set {
                Ok(()) => format!(
                    "input mode: the kana lock was on under the Japanese keyboard; turned off (#{count})"
                ),
                Err(e) => format!(
                    "input mode: the kana lock is on under the Japanese keyboard and could not be turned off: {e}"
                ),
            });
        }
    }

    /// Run `f` while the service is `doing` something, for the log line of a
    /// composition the application ends meanwhile.
    fn during<T>(&self, doing: Doing, f: impl FnOnce() -> T) -> T {
        let before = self.doing.replace(doing);
        let result = f();
        self.doing.set(before);
        result
    }

    /// The Windows language (LANGID) the active keyboard is listed under, if
    /// Windows says: easime under Korean, or under another language of the user.
    fn active_keyboard(&self) -> Option<u16> {
        debug_keyboard().or_else(|| {
            self.activated
                .borrow()
                .as_ref()
                .and_then(|a| a.profiles.clone())
                .and_then(|profiles| {
                    let mut profile = TF_INPUTPROCESSORPROFILE::default();
                    // SAFETY: the GUID and `profile` live for the call.
                    unsafe { profiles.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut profile) }
                        .ok()
                        .map(|()| profile.langid)
                })
                .filter(|&lang_id| lang_id != 0)
        })
    }

    /// [`Self::active_keyboard`], Korean if Windows does not say. Logged when it
    /// changes.
    fn keyboard_language(&self) -> u16 {
        let found = self.active_keyboard();
        let lang_id = found.unwrap_or(crate::profiles::KOREAN);
        if self.keyboard.replace(lang_id) != lang_id {
            diag::log(&format!(
                "input mode: the keyboard is easime under language {lang_id:04X}{}",
                if found.is_none() {
                    " (Windows did not say)"
                } else {
                    ""
                }
            ));
        }
        lang_id
    }

    /// Before a key is composed: the keyboard must be open and native, or
    /// Windows finishes the composition at once in programs that use the old
    /// input method interface. A program (or Windows, when the focus moves to
    /// another input context) may have changed it since easime last said so;
    /// what it was is in the log (`publish_mode`).
    fn keep_open(&self) {
        let composing_language = self
            .typist
            .borrow()
            .as_ref()
            .is_some_and(|typist| typist.language() != ime_core::Language::English);
        if composing_language {
            self.publish_mode("before a key");
        }
    }

    /// Say in the log, when it changes, whether the application lets easime have
    /// the keys of the text field in focus. No key is named: it is the answer to
    /// "do the keys reach easime here at all, and if not why", the first thing to
    /// know when typing does nothing in some program.
    fn note_keys(&self, why: Option<&'static str>, context: Option<&ITfContext>) {
        let now = Some(why);
        let before = self.told_keys.replace(now);
        if before == now {
            return;
        }
        match (before, why) {
            (None, None) => {
                let document = match context.and_then(document_kind) {
                    Some(mode::Document::Native) => "the program's own",
                    Some(mode::Document::TransitoryExtension) => "transitory with a full parent",
                    Some(mode::Document::TransitoryNative) => "transitory, the program's own",
                    Some(mode::Document::LegacyBridge) => "a legacy IMM32 bridge (CUAS)",
                    None => "unknown",
                };
                diag::log(&format!(
                    "keys: the first key reached easime in this program (document: {document})"
                ));
            }
            (_, Some(why)) => diag::log(&format!(
                "keys: the application asks easime to stay out of the way here ({why})"
            )),
            (Some(Some(_)), None) | (Some(None), None) => {
                diag::log("keys: easime has the keys of this text field")
            }
        }
    }

    /// Say in the log that the application ended a composition, with what
    /// tells the cases apart: when (while easime edited the document, while it
    /// handled a key, or between keys), in what kind of document, under which
    /// keyboard, typing which language, and how long the composition was. No
    /// text and no key. The first ones are written, then one each time the
    /// count doubles.
    fn note_ended(&self, context: Option<&ITfContext>) {
        let count = self.ended.get() + 1;
        self.ended.set(count);
        if !worth_logging(count) {
            return;
        }
        let when = match self.doing.get() {
            Doing::Edit => "while easime edited the document",
            Doing::Key => "while easime handled a key",
            Doing::Nothing => "between keys",
        };
        let document = match context.and_then(document_kind) {
            Some(mode::Document::Native) => "the program's own",
            Some(mode::Document::TransitoryExtension) => "transitory extension",
            Some(mode::Document::TransitoryNative) => "transitory (TSF)",
            Some(mode::Document::LegacyBridge) => "CUAS",
            None => "unknown",
        };
        let typing = self.typist.try_borrow().ok().and_then(|typist| {
            typist
                .as_ref()
                .map(|typist| (typist.language(), typist.shown().encode_utf16().count()))
        });
        let (language, units) = match typing {
            Some((language, units)) => (format!("{language:?}"), units.to_string()),
            None => ("unknown".to_owned(), "unknown".to_owned()),
        };
        diag::log(&format!(
            "the application ended the composition (#{count}: {when}; document: {document}; keyboard {:04X}; typing {language}; {units} units composed)",
            self.keyboard.get()
        ));
    }

    /// What the user asked of the button: another language (the text being
    /// composed is finished first, as with the switch key) or the settings app.
    fn tray_request(&self, request: Request) {
        guarded("language bar", (), || {
            if request == Request::Settings {
                langbar::open_settings();
                return;
            }
            let outcome = {
                let mut typist = self.typist.borrow_mut();
                let Some(typist) = typist.as_mut() else {
                    return;
                };
                match request {
                    Request::Toggle => typist.toggle_language(),
                    Request::Select(language) => typist.select_language(language),
                    Request::Settings => return,
                }
            };
            if outcome.switched_to.is_none() {
                return;
            }
            // The text of the switch is finished where the composition is, else
            // in the document that has the focus; with neither there is nothing
            // to finish and only the language changes.
            let context = self
                .composing
                .borrow()
                .as_ref()
                .map(|composing| composing.context.clone())
                .or_else(|| self.outside.borrow().as_ref().cloned())
                .or_else(|| self.focused_context());
            match context {
                Some(context) => {
                    self.perform(&context, &outcome);
                    // The candidates are over with what was composed.
                    self.show_candidates(&context);
                }
                None => {
                    if let Some(language) = outcome.switched_to {
                        diag::log(&format!("language -> {language:?} (from the language bar)"));
                    }
                    self.candidates.end(self.elements().as_ref());
                    self.publish_shared_mode();
                    self.update_langbar();
                    self.language_chosen();
                }
            }
        });
    }

    /// What the user clicked in the candidate window, or what an application
    /// drawing candidates asked through `ITfCandidateListUIElementBehavior`.
    fn candidate_request(&self, action: CandidateAction) {
        guarded("candidates", (), || {
            let outcome = {
                let mut typist = self.typist.borrow_mut();
                let Some(typist) = typist.as_mut() else {
                    return;
                };
                match action {
                    CandidateAction::Select(index) => typist.select_candidate(index),
                    CandidateAction::Choose(index) => typist.choose_candidate(index),
                    CandidateAction::Page(forward) => typist.turn_candidate_page(forward),
                    CandidateAction::Finalize => typist.finalize_candidates(),
                    CandidateAction::Abort => typist.abort_candidates(),
                }
            };
            diag::log_key(|| format!("candidates {action:?} -> {outcome:?}"));
            if !outcome.eaten {
                return;
            }
            let context = self
                .composing
                .borrow()
                .as_ref()
                .map(|composing| composing.context.clone())
                .or_else(|| self.outside.borrow().as_ref().cloned())
                .or_else(|| self.focused_context());
            match context {
                Some(context) => {
                    self.perform(&context, &outcome);
                    self.show_candidates(&context);
                }
                None => self.candidates.end(self.elements().as_ref()),
            }
            self.fit_when_done();
        });
    }

    /// The text field that has the focus, if the application tells.
    fn focused_context(&self) -> Option<ITfContext> {
        let thread_manager = self.activated.borrow().as_ref()?.thread_manager.clone();
        // SAFETY: the interfaces are alive for the calls.
        let document = unsafe { thread_manager.GetFocus() }.ok()?;
        unsafe { document.GetTop() }.ok()
    }

    /// The service as the sink of its compositions (set from the activation on).
    fn composition_sink(&self) -> Result<ITfCompositionSink> {
        self.self_sink.borrow().clone().ok_or_else(|| E_FAIL.into())
    }

    /// Say which language is on, next to the text cursor, if the user wants it.
    /// Only a switch the user made comes here, never a focus change.
    fn show_indicator(&self, context: &ITfContext, language: ime_core::Language) {
        let appearance = self.appearance.borrow().clone();
        if !appearance.indicator_box || self.ui_elements_only.get() {
            return;
        }
        let caret = self.caret_of(context).or_else(indicator::system_caret);
        let Some(caret) = caret else {
            // Not at some other place: the language is still in the tray and
            // the settings. Say so once in the log instead of every switch.
            if !self.told_no_caret.replace(true) {
                diag::log("mode box: this program gives no text cursor position, so none is shown");
            }
            return;
        };
        let shown = self
            .indicator
            .borrow_mut()
            .show(language, caret, &appearance);
        diag::log_key(|| format!("mode box {language:?} at {shown:?} for {caret:?}"));
    }

    /// Show the candidates the last key left, or end them. If they cannot be
    /// shown, the conversion is taken back: a candidate the user did not see
    /// is never chosen.
    fn show_candidates(&self, context: &ITfContext) {
        let tags = easime_config::system_language_tags();
        let wanted = self.typist.borrow().as_ref().and_then(|typist| {
            let list = typist.candidates()?;
            let notice = typist
                .notice()
                .map(|n| ime_session::candidate::notice_text(n, &tags).to_owned());
            let page = page::page_with_notice(list, typist.shown(), notice)?;
            Some((list.clone(), page, typist.language()))
        });
        let elements = self.elements();
        let Some((list, page, language)) = wanted else {
            // No candidates. A standalone one-time notice (failed Hanja lookup)
            // or a reading kept out of the document is shown in our window
            // without registering an empty candidate UI element.
            let standalone_notice = self.typist.borrow().as_ref().and_then(|typist| {
                let notice = typist.notice()?;
                Some((
                    page::Page {
                        reading: typist.shown().to_owned(),
                        rows: Vec::new(),
                        notice: Some(ime_session::candidate::notice_text(notice, &tags).to_owned()),
                        footer: String::new(),
                    },
                    typist.language(),
                ))
            });
            let reading = standalone_notice.or_else(|| {
                self.outside
                    .borrow()
                    .as_ref()
                    .is_some_and(|field| field == context)
                    .then(|| {
                        self.typist.borrow().as_ref().map(|typist| {
                            (
                                page::Page {
                                    reading: typist.shown().to_owned(),
                                    rows: Vec::new(),
                                    notice: None,
                                    footer: String::new(),
                                },
                                typist.language(),
                            )
                        })
                    })
                    .flatten()
                    .filter(|(page, _)| !page.reading.is_empty())
            });
            match reading {
                Some((page, language)) => {
                    // The first time in a program, each step is in the log
                    // before it is taken: a program that goes down here
                    // (Excel did, 2026-12-04) leaves the last one.
                    let first = !self.told_reading.replace(true);
                    let caret = || {
                        if first {
                            diag::log("composition: asking the program where its cursor is");
                        }
                        let caret = self.caret_of(context);
                        if first {
                            diag::log(&format!(
                                "composition: the program {} where its cursor is; showing the reading",
                                if caret.is_some() {
                                    "says"
                                } else {
                                    "does not say"
                                }
                            ));
                        }
                        caret.or_else(candidate::fallback_anchor)
                    };
                    let shown = self
                        .candidates
                        .reading(elements.as_ref(), page, language, caret);
                    if first {
                        diag::log(&format!(
                            "composition: the reading is {}",
                            if shown { "shown" } else { "not shown" }
                        ));
                    }
                    if !shown && !self.told_no_caret.replace(true) {
                        diag::log(
                            "composition: no place for the window that shows the reading; it is typed unseen",
                        );
                    }
                }
                None => self.candidates.end(elements.as_ref()),
            }
            return;
        };
        let shown = self.candidates.show(
            elements.as_ref(),
            // SAFETY: the context is alive for the call.
            || unsafe { context.GetDocumentMgr() }.ok(),
            &list,
            page,
            language,
            || self.caret_of(context).or_else(candidate::fallback_anchor),
        );
        if shown {
            return;
        }
        diag::log("candidates could not be shown; the conversion is taken back");
        let edit = self
            .typist
            .borrow_mut()
            .as_mut()
            .and_then(Typist::candidates_not_shown);
        if let Some(edit) = edit {
            let (steps, parts) = self.steps(context, &edit);
            if !steps.is_empty()
                && let Err(e) = self.run(context, steps, parts, true)
            {
                diag::log(&format!("could not edit the document: {e}"));
            }
        }
        self.candidates.end(elements.as_ref());
    }

    /// Where the text cursor is on the screen, as the application's document says.
    fn caret_of(&self, context: &ITfContext) -> Option<Rect> {
        let client_id = self.client_id()?;
        let found = Rc::new(Cell::new(None));
        let session: ITfEditSession = CaretQuery {
            context: context.clone(),
            found: found.clone(),
        }
        .into();
        // SAFETY: the context and the session are alive for the call.
        let result = unsafe {
            context.RequestEditSession(
                client_id,
                &session,
                TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0),
            )
        };
        if let Err(e) = result {
            diag::log_key(|| format!("cursor position: {e}"));
        }
        found.get()
    }

    /// The underlines of a composition, with TSF's numbers for them.
    fn parts(&self, marks: &[(Range<usize>, Mark)]) -> Vec<(Range<usize>, u32)> {
        if marks.is_empty() {
            return Vec::new();
        }
        let atoms = self.atoms.get().unwrap_or_else(|| {
            let atoms = display::atoms()
                .inspect_err(|e| diag::log(&format!("no underlines for the composition: {e}")))
                .ok();
            self.atoms.set(Some(atoms));
            atoms
        });
        let Some(atoms) = atoms else {
            return Vec::new();
        };
        marks
            .iter()
            .map(|(part, mark)| (part.clone(), display::atom_of(&atoms, *mark)))
            .collect()
    }

    /// Run `steps` in an edit session of `context`. A key wants its text now
    /// (`sync`); a composition that ends because the focus moved does not mind
    /// when.
    fn run(
        &self,
        context: &ITfContext,
        steps: Vec<Step>,
        parts: Vec<(Range<usize>, u32)>,
        sync: bool,
    ) -> std::result::Result<(), String> {
        let Some(client_id) = self.client_id() else {
            return Ok(());
        };
        let sink = self.composition_sink().map_err(|e| format!("sink: {e}"))?;
        let language = self
            .typist
            .try_borrow()
            .ok()
            .and_then(|typist| typist.as_ref().map(Typist::language))
            .unwrap_or(ime_core::Language::English);
        let keyboard = self.keyboard_language();
        let failed_at = Rc::new(Cell::new(None));
        let session: ITfEditSession = EditSession {
            context: context.clone(),
            sink: sink.clone(),
            composing: self.composing.clone(),
            steps: steps.clone(),
            parts: parts.clone(),
            language,
            keyboard,
            failed_at: failed_at.clone(),
        }
        .into();
        let write = TF_ES_READWRITE.0;
        let first = if sync {
            TF_ES_SYNC.0 | write
        } else {
            TF_ES_ASYNCDONTCARE.0 | write
        };
        // SAFETY: the context and the session are alive for the call. The
        // session runs inside it (sync) or later (async), on this thread.
        let mut result = self
            .during(Doing::Edit, || unsafe {
                context.RequestEditSession(
                    client_id,
                    &session,
                    TF_CONTEXT_EDIT_CONTEXT_FLAGS(first),
                )
            })
            .map_err(|e| format!("RequestEditSession: {e}"))?;
        if result == TF_E_SYNCHRONOUS {
            // The application could not grant the lock now: have the text put
            // in when it can.
            failed_at.set(None);
            let session: ITfEditSession = EditSession {
                context: context.clone(),
                sink,
                composing: self.composing.clone(),
                steps,
                parts,
                language,
                keyboard,
                failed_at: failed_at.clone(),
            }
            .into();
            // SAFETY: as above.
            result = unsafe {
                context.RequestEditSession(
                    client_id,
                    &session,
                    TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_ASYNCDONTCARE.0 | write),
                )
            }
            .map_err(|e| format!("RequestEditSession(async): {e}"))?;
        }
        result.ok().map_err(|e| match failed_at.get() {
            Some(step) => format!("{step}: {e}"),
            None => e.to_string(),
        })
    }

    /// The composition is over without a key (the focus moved on, the service
    /// stops): end it in the document, where it is, and forget the engine's
    /// copy. The text stays as it is shown.
    fn end_composition(&self) {
        let taken = self.composing.borrow().as_ref().map(|c| c.context.clone());
        if let Some(context) = taken
            && let Err(e) = self.run(&context, vec![Step::End], Vec::new(), false)
        {
            diag::log(&format!("could not end the composition: {e}"));
            // Do not keep a composition we cannot reach.
            self.composing.borrow_mut().take();
        }
        // A reading kept out of the document is not in it yet: write what the
        // window showed, so that it stays as a composition in the document
        // would have.
        let outside = self.outside.borrow_mut().take();
        let reading = self
            .typist
            .borrow()
            .as_ref()
            .map(|typist| typist.shown().to_owned())
            .filter(|reading| !reading.is_empty());
        if let (Some(context), Some(reading)) = (outside, reading)
            && let Err(e) = self.run(
                &context,
                vec![Step::Text(reading), Step::End],
                Vec::new(),
                false,
            )
        {
            diag::log(&format!("could not write the reading: {e}"));
        }
        if let Some(typist) = self.typist.borrow_mut().as_mut() {
            typist.forget();
        }
        self.candidates.end(self.elements().as_ref());
    }

    /// A composition left in another text field (the focus moved without
    /// telling us) is finished there before a key of this one is handled, so
    /// no edit of this field ever touches the other field's composition.
    fn leave_other_context(&self, context: &ITfContext) {
        let elsewhere = self
            .composing
            .borrow()
            .as_ref()
            .is_some_and(|c| c.context != *context)
            || self
                .outside
                .borrow()
                .as_ref()
                .is_some_and(|field| field != context);
        if elsewhere {
            self.end_composition();
        }
    }

    /// A key press: what `OnKeyDown` does, and `OnTestKeyDown` for a key that
    /// is the application's but finishes the composition first. Returns
    /// whether the key is eaten.
    fn key_down(&self, context: &ITfContext, key: KeyInfo) -> bool {
        // First the other field, then new settings (which may finish the
        // composition of this one).
        self.leave_other_context(context);
        self.reload_settings(Some(context));
        self.sync_shared_mode(true);
        self.keep_open();
        let outcome = match self.typist.borrow_mut().as_mut() {
            Some(typist) => typist.key_down(key, &keyboard_state()),
            None => return false,
        };
        diag::log_key(|| format!("key down {key:?} -> {outcome:?}"));
        // The user has seen which language it is and goes on: the box next
        // to the text cursor does not wait for its time when configured.
        if outcome.switched_to.is_none()
            && self.appearance.borrow().hide_indicator_on_type
            && keys::starts_typing(key)
        {
            self.indicator.borrow_mut().hide();
        }
        if !self.perform(context, &outcome) && outcome.eaten {
            // The document did not take the text (it may refuse
            // compositions): give the key to the application rather than
            // lose it, and start afresh.
            if let Some(typist) = self.typist.borrow_mut().as_mut() {
                typist.give_back();
            }
            self.candidates.end(self.elements().as_ref());
            return false;
        }
        self.show_candidates(context);
        self.fit_when_done();
        outcome.eaten
    }

    /// Settings changed on disk: use them. What is being composed is finished
    /// first.
    fn reload_settings(&self, context: Option<&ITfContext>) {
        let changed = self
            .reloader
            .borrow_mut()
            .as_mut()
            .and_then(|reloader| reloader.poll(Instant::now()));
        let Some(result) = changed else {
            return;
        };
        match result {
            Ok(config) => {
                diag::log("settings changed, using them");
                diag::set_log_keys(config.general.debug_key_log);
                self.share_mode.set(config.languages.share_mode);
                self.candidates
                    .set_appearance(config.appearance.theme, config.appearance.candidate_scale);
                *self.appearance.borrow_mut() = config.appearance.clone();
                let edit = self
                    .typist
                    .borrow_mut()
                    .as_mut()
                    .and_then(|typist| typist.apply_config(&cycle_config(&config)));
                if let (Some(edit), Some(context)) = (edit, context) {
                    let (steps, _) = self.steps(context, &edit);
                    if !steps.is_empty()
                        && let Err(e) = self.run(context, steps, Vec::new(), true)
                    {
                        diag::log(&format!("could not edit the document: {e}"));
                    }
                }
                // The languages of the cycle may have changed.
                self.update_langbar();
            }
            Err(why) => diag::log(&format!("settings changed but not understood, kept: {why}")),
        }
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, thread_manager: Ref<ITfThreadMgr>, client_id: u32) -> Result<()> {
        let thread_manager = thread_manager.ok()?;
        self.activate(thread_manager, client_id)
    }

    fn Deactivate(&self) -> Result<()> {
        guarded("Deactivate", Ok(()), || {
            self.switcher.borrow_mut().destroy();
            self.end_composition();
            self.indicator.borrow_mut().destroy();
            self.candidates.destroy(self.elements().as_ref());
            let bar = self.langbar.borrow_mut().take();
            if let Some(bar) = bar {
                bar.remove();
            }
            // Every step is tried even if one fails: a sink left behind would
            // keep this service alive and keep being called.
            let taken = self.activated.borrow_mut().take();
            if let Some(activated) = taken {
                if let Ok(keystrokes) = activated.thread_manager.cast::<ITfKeystrokeMgr>() {
                    // SAFETY: the interface is alive for the call.
                    let _ = unsafe { keystrokes.UnadviseKeyEventSink(activated.client_id) };
                }
                if let Ok(source) = activated.thread_manager.cast::<ITfSource>() {
                    // SAFETY: as above.
                    let _ = unsafe { source.UnadviseSink(activated.thread_sink_cookie) };
                }
            }
            *self.typist.borrow_mut() = None;
            *self.reloader.borrow_mut() = None;
            *self.shared.borrow_mut() = None;
            self.shared_seq.set(0);
            *self.self_sink.borrow_mut() = None;
            Ok(())
        })
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(
        &self,
        thread_manager: Ref<ITfThreadMgr>,
        client_id: u32,
        _flags: u32,
    ) -> Result<()> {
        let thread_manager = thread_manager.ok()?;
        self.activate(thread_manager, client_id)
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        guarded("OnSetFocus(keys)", Ok(()), || {
            if foreground.as_bool() {
                KEYBOARDS.with(|k| k.borrow_mut().arrived(Instant::now()));
                self.ask_for_keyboard();
            }
            Ok(())
        })
    }

    fn OnTestKeyDown(
        &self,
        context: Ref<ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        guarded("OnTestKeyDown", Ok(false.into()), || {
            // Before anything is left to the application, a password field
            // included.
            self.release_kana_lock();
            let why = why_not_ours(context.as_ref());
            self.note_keys(why, context.as_ref());
            if why.is_some() {
                if let Some(typist) = self.typist.borrow_mut().as_mut() {
                    typist.key_elsewhere();
                }
                return Ok(false.into());
            }
            self.sync_shared_mode(true);
            let key = KeyInfo::from_message(wparam.0 as u16, lparam.0);
            let state = keyboard_state();
            let (wanted, finishes, composing) = match self.typist.borrow_mut().as_mut() {
                Some(typist) => {
                    // Observe presses here because strict TSF hosts skip
                    // OnKeyDown when OnTestKeyDown returns false (as modifiers must).
                    typist.observe_key_down(key, &state);
                    (
                        typist.test_key_down(key, &state),
                        typist.finishes_composition(key, &state),
                        typist.has_composition(),
                    )
                }
                None => (false, false, false),
            };
            diag::log_key(|| format!("test key down {key:?} -> {wanted} (finishes: {finishes})"));
            if finishes && let Some(context) = context.as_ref() {
                // The key is the application's, and what is being composed
                // ends with it: end it now and say no. Said yes to and passed
                // on in `OnKeyDown`, the key is lost in programs that use the
                // old input method interface (`Typist::finishes_composition`).
                // Asked again, there is nothing left to finish.
                // Without a composition the engine only takes note of the key
                // (a digit, for the point after it).
                let count = self.finished_asking.get() + u32::from(composing);
                self.finished_asking.set(count);
                if composing && count <= 3 {
                    diag::log(
                        "keys: a key of the program's finished the composition while easime was asked about it; the key is left to the program",
                    );
                }
                let eaten = self.during(Doing::Key, || self.key_down(context, key));
                return Ok(eaten.into());
            }
            Ok(wanted.into())
        })
    }

    fn OnTestKeyUp(
        &self,
        context: Ref<ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        guarded("OnTestKeyUp", Ok(false.into()), || {
            if keys_not_ours(context.as_ref()) {
                if let Some(typist) = self.typist.borrow_mut().as_mut() {
                    typist.key_elsewhere();
                }
                return Ok(false.into());
            }
            let key = KeyInfo::from_message(wparam.0 as u16, lparam.0);
            let (wanted, hanja_tap) = match self.typist.borrow_mut().as_mut() {
                Some(typist) => {
                    let wanted = typist.test_key_up(key);
                    let ready = typist.hanja_tap_ready(key);
                    if !ready {
                        typist.clear_hanja_tap_for(key);
                    }
                    (wanted, ready)
                }
                None => (false, false),
            };
            if hanja_tap && let Some(context) = context.as_ref() {
                // Trigger on TestKeyUp and answer false so strict TSF hosts
                // fire the tap while every app still receives Ctrl release.
                self.leave_other_context(context);
                let outcome = match self.typist.borrow_mut().as_mut() {
                    Some(typist) => typist.key_up(key),
                    None => return Ok(false.into()),
                };
                diag::log_key(|| format!("test key up (hanja tap) {key:?} -> {outcome:?}"));
                self.during(Doing::Key, || {
                    self.perform(context, &outcome);
                    self.show_candidates(context);
                });
                return Ok(false.into());
            }
            Ok(wanted.into())
        })
    }

    fn OnKeyDown(&self, context: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        guarded("OnKeyDown", Ok(false.into()), || {
            let Some(context) = context.as_ref() else {
                return Ok(false.into());
            };
            // For a program that does not ask first.
            self.release_kana_lock();
            if keys_not_ours(Some(context)) {
                return Ok(false.into());
            }
            let key = KeyInfo::from_message(wparam.0 as u16, lparam.0);
            let eaten = self.during(Doing::Key, || self.key_down(context, key));
            Ok(eaten.into())
        })
    }

    fn OnKeyUp(&self, context: Ref<ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        guarded("OnKeyUp", Ok(false.into()), || {
            let Some(context) = context.as_ref() else {
                return Ok(false.into());
            };
            if keys_not_ours(Some(context)) {
                return Ok(false.into());
            }
            let key = KeyInfo::from_message(wparam.0 as u16, lparam.0);
            self.leave_other_context(context);
            let outcome = match self.typist.borrow_mut().as_mut() {
                Some(typist) => typist.key_up(key),
                None => return Ok(false.into()),
            };
            diag::log_key(|| format!("key up {key:?} -> {outcome:?}"));
            self.during(Doing::Key, || {
                self.perform(context, &outcome);
                // A switch on the release finishes a conversion too.
                self.show_candidates(context);
            });
            Ok(outcome.eaten.into())
        })
    }

    fn OnPreservedKey(&self, _context: Ref<ITfContext>, _guid: *const GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}

/// Windows' own places for a text service's options (the keyboard's options in
/// the Settings app, the old "Text Services and Input Languages" panel) make
/// the service by its class id, ask it for `ITfFnConfigure` and call `Show`.
/// The options of easime are its settings app.
impl ITfFunction_Impl for TextService_Impl {
    fn GetDisplayName(&self) -> Result<BSTR> {
        Ok(BSTR::from("easime"))
    }
}

impl ITfFnConfigure_Impl for TextService_Impl {
    fn Show(&self, _parent: HWND, _langid: u16, _profile: *const GUID) -> Result<()> {
        guarded("Show", Err(E_FAIL.into()), || {
            diag::log("options asked for by Windows: opening the settings app");
            if langbar::open_settings() {
                Ok(())
            } else {
                Err(E_FAIL.into())
            }
        })
    }
}

impl ITfCompositionSink_Impl for TextService_Impl {
    /// The application ended our composition (the user clicked elsewhere, the
    /// field went away): its text stays as shown, so only the engine's copy
    /// has to go.
    fn OnCompositionTerminated(&self, write: u32, composition: Ref<ITfComposition>) -> Result<()> {
        guarded("OnCompositionTerminated", Ok(()), || {
            // Not by us (our own end of a composition does not come here): the
            // application did it, which loses the engine's copy of the syllable.
            let ended_context = self
                .composing
                .try_borrow()
                .ok()
                .and_then(|composing| composing.as_ref().map(|c| c.context.clone()));
            self.note_ended(ended_context.as_ref());
            let ended = self
                .composing
                .try_borrow_mut()
                .ok()
                .and_then(|mut composing| {
                    let matches = composing.as_ref().is_some_and(|current| {
                        composition
                            .as_ref()
                            .is_none_or(|ended| *ended == current.composition)
                    });
                    matches.then(|| composing.take()).flatten()
                });
            let Some(ended) = ended else {
                return Ok(());
            };
            // What stays in the document is finished text: no underline.
            let terminated = composition.as_ref().unwrap_or(&ended.composition);
            if let Err(e) = display::unmark(&ended.context, terminated, write) {
                diag::log_key(|| format!("underline not taken off: {e}"));
            }
            // The syllable stays as finished text with the cursor after it.
            if let Err(e) = settle_selection(&ended.context, terminated, write) {
                diag::log(&format!(
                    "could not put the cursor after the ended composition: {e}"
                ));
            }
            if let Ok(mut typist) = self.typist.try_borrow_mut()
                && let Some(typist) = typist.as_mut()
            {
                typist.forget();
            }
            let elements = self.activated.try_borrow().ok().and_then(|activated| {
                activated
                    .as_ref()
                    .and_then(|a| a.thread_manager.cast::<ITfUIElementMgr>().ok())
            });
            self.candidates.end(elements.as_ref());
            self.fit_when_done();
            Ok(())
        })
    }
}

impl ITfDisplayAttributeProvider_Impl for TextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        guarded(
            "EnumDisplayAttributeInfo",
            Err(windows::Win32::Foundation::E_FAIL.into()),
            || Ok(display::AttributeList::new().into()),
        )
    }

    // The signature, raw pointer included, is COM's: the caller owns it.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    fn GetDisplayAttributeInfo(&self, id: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        guarded(
            "GetDisplayAttributeInfo",
            Err(windows::Win32::Foundation::E_FAIL.into()),
            || {
                // SAFETY: TSF passes a GUID that lives for the call, or null.
                let id = unsafe { id.as_ref() }.ok_or(E_POINTER)?;
                display::info(id)
            },
        )
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _document: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _document: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    /// Another text field has the focus: the composition of the old one ends
    /// where it is.
    fn OnSetFocus(
        &self,
        _focus: Ref<ITfDocumentMgr>,
        _previous: Ref<ITfDocumentMgr>,
    ) -> Result<()> {
        guarded("OnSetFocus", Ok(()), || {
            self.end_composition();
            self.reload_settings(None);
            self.sync_shared_mode(true);
            self.ask_for_keyboard();
            Ok(())
        })
    }

    fn OnPushContext(&self, _context: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, _context: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }
}

/// The operations on the document, run where TSF allows them.
#[implement(ITfEditSession)]
struct EditSession {
    context: ITfContext,
    sink: ITfCompositionSink,
    composing: Rc<RefCell<Option<Composing>>>,
    steps: Vec<Step>,
    /// The underlines of the composition after the steps (UTF-16 ranges and
    /// TSF's numbers for the attributes).
    parts: Vec<(Range<usize>, u32)>,
    /// The language whose text is composed (a Korean syllable is selected as
    /// an interim character, see [`mode::interim_character`]).
    language: ime_core::Language,
    /// The Windows language the active keyboard is listed under.
    keyboard: u16,
    /// Which TSF step failed first, for the error log.
    failed_at: Rc<Cell<Option<&'static str>>>,
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        guarded::<Result<()>>(
            "DoEditSession",
            Err(windows::Win32::Foundation::E_FAIL.into()),
            || {
                let mut index = 0;
                while index < self.steps.len() {
                    match (&self.steps[index], self.steps.get(index + 1)) {
                        (Step::Text(text), Some(Step::End)) => {
                            let wide: Vec<u16> = text.encode_utf16().collect();
                            match self.active_composition()? {
                                Some((composition, range)) => {
                                    // SAFETY: `range` is alive and `wide` lives for the call.
                                    self.step("SetText", unsafe {
                                        set_range_text(&range, cookie, &wide)
                                    })?;
                                    self.composing.borrow_mut().take();
                                    self.finish_composition(cookie, &composition, false)?;
                                }
                                None => self.commit_without_composition(cookie, &wide)?,
                            }
                            index += 2;
                        }
                        // The text of the last step stays as the composition.
                        (Step::Text(text), _) => {
                            self.write(cookie, text, index + 1 == self.steps.len())?;
                            index += 1;
                        }
                        (Step::End, _) => {
                            if let Some(composing) = self.composing.borrow_mut().take() {
                                self.finish_composition(cookie, &composing.composition, true)?;
                            }
                            index += 1;
                        }
                    }
                }
                // The text is in; an underline that cannot be drawn is not
                // worth failing the edit for.
                let composing = self
                    .composing
                    .borrow()
                    .as_ref()
                    .map(|c| c.composition.clone());
                if let Some(composition) = composing
                    && !self.parts.is_empty()
                    && let Err(e) = display::mark(&self.context, &composition, cookie, &self.parts)
                {
                    diag::log_key(|| format!("composition not underlined: {e}"));
                }
                Ok(())
            },
        )
    }
}

impl EditSession_Impl {
    fn step<T>(&self, name: &'static str, result: Result<T>) -> Result<T> {
        result.inspect_err(|_| {
            if self.failed_at.get().is_none() {
                self.failed_at.set(Some(name));
            }
        })
    }

    /// The active composition and its range, if one is still open. If the
    /// application already terminated the cached composition behind our back
    /// (`E_UNEXPECTED`), clear it so typing can continue cleanly.
    fn active_composition(&self) -> Result<Option<(ITfComposition, ITfRange)>> {
        let existing = self
            .composing
            .borrow()
            .as_ref()
            .map(|c| c.composition.clone());
        let Some(composition) = existing else {
            return Ok(None);
        };
        // SAFETY: `composition` is a live COM pointer.
        match unsafe { composition.GetRange() } {
            Ok(range) => Ok(Some((composition, range))),
            Err(e) if e.code() == E_UNEXPECTED => {
                self.composing.borrow_mut().take();
                diag::log_key(|| {
                    "cached composition was already terminated; starting afresh".to_owned()
                });
                Ok(None)
            }
            Err(e) => self.step("GetRange", Err(e)),
        }
    }

    /// Make `text` the text of the composition, starting one at the cursor if
    /// there is none. The cursor goes after it, unless the text `stays` as the
    /// composition and is one Korean syllable: that is selected as an interim
    /// character, the way Korean input works on Windows.
    fn write(&self, cookie: u32, text: &str, stays: bool) -> Result<()> {
        let mut created_now = false;
        let (composition, range) = match self.active_composition()? {
            Some(active) => active,
            None => {
                let insert: ITfInsertAtSelection =
                    self.step("cast ITfInsertAtSelection", self.context.cast())?;
                // SAFETY: the context is alive; `QUERYONLY` inserts nothing.
                let at_cursor = self.step("InsertTextAtSelection(query)", unsafe {
                    query_insertion_range(&insert, cookie)
                })?;
                let composer: ITfContextComposition =
                    self.step("cast ITfContextComposition", self.context.cast())?;
                // SAFETY: the range and the sink are alive for the call.
                let composition = self.step("StartComposition", unsafe {
                    composer.StartComposition(cookie, &at_cursor, &self.sink)
                })?;
                // SAFETY: the composition was just created.
                let range = self.step("GetRange", unsafe { composition.GetRange() })?;
                *self.composing.borrow_mut() = Some(Composing {
                    context: self.context.clone(),
                    composition: composition.clone(),
                });
                created_now = true;
                (composition, range)
            }
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the range is alive; `wide` lives for the call.
        if let Err(e) = unsafe { set_range_text(&range, cookie, &wide) } {
            if created_now {
                self.composing.borrow_mut().take();
                // SAFETY: clean up the newly created composition on failure.
                let _ = unsafe { composition.EndComposition(cookie) };
            }
            return self.step("SetText", Err(e));
        }
        let interim = stays && mode::interim_character(self.language, wide.len(), self.keyboard);
        if !interim {
            // SAFETY: as above.
            if let Err(e) = unsafe { range.Collapse(cookie, TF_ANCHOR_END) } {
                return self.step("Collapse", Err(e));
            }
        }
        let moved = select(&self.context, cookie, range, interim);
        // The text is written; a cursor that could not be moved must not stop
        // the steps after this one (ending the composition, for one).
        if let Err(e) = moved {
            diag::log(&format!("could not move the cursor after the text: {e}"));
        }
        Ok(())
    }

    /// Commit `wide` when no composition is active (`plan_outside` or a
    /// pre-ended composition): start a composition, write the text, shrink the
    /// composition with `ShiftStart` so CUAS treats it as committed text, and end
    /// it. Falls back to `InsertTextAtSelection` if the context refuses or
    /// immediately terminates a temporary composition.
    fn commit_without_composition(&self, cookie: u32, wide: &[u16]) -> Result<()> {
        if wide.is_empty() {
            return Ok(());
        }
        let insert: ITfInsertAtSelection =
            self.step("cast ITfInsertAtSelection", self.context.cast())?;
        let insert_directly = || -> Result<()> {
            // SAFETY: the context is alive and `wide` lives for the call.
            let inserted = self.step("InsertTextAtSelection(commit)", unsafe {
                insert.InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), wide)
            })?;
            // SAFETY: the range is alive.
            let _ = unsafe { inserted.Collapse(cookie, TF_ANCHOR_END) };
            if let Err(e) = select(&self.context, cookie, inserted, false) {
                diag::log(&format!("could not put the cursor after the text: {e}"));
            }
            Ok(())
        };
        // SAFETY: the context is alive; `QUERYONLY` inserts nothing.
        let at_cursor = self.step("InsertTextAtSelection(query)", unsafe {
            query_insertion_range(&insert, cookie)
        })?;
        let composer: ITfContextComposition =
            self.step("cast ITfContextComposition", self.context.cast())?;
        // SAFETY: the range and the sink are alive for the call.
        let composition = match unsafe { composer.StartComposition(cookie, &at_cursor, &self.sink) }
        {
            Ok(composition) => composition,
            Err(e) => {
                diag::log(&format!(
                    "StartComposition failed when committing ({e}); inserting directly"
                ));
                return insert_directly();
            }
        };
        // SAFETY: the composition was just created.
        let range = match unsafe { composition.GetRange() } {
            Ok(range) => range,
            Err(e) if e.code() == E_UNEXPECTED => {
                diag::log("composition terminated during StartComposition; inserting directly");
                return insert_directly();
            }
            Err(e) => return self.step("GetRange", Err(e)),
        };
        // SAFETY: the range is alive; `wide` lives for the call.
        if let Err(e) = unsafe { set_range_text(&range, cookie, wide) } {
            if e.code() == E_UNEXPECTED {
                diag::log("composition terminated before SetText; inserting directly");
                return insert_directly();
            }
            // SAFETY: clean up the newly created composition on failure.
            let _ = unsafe { composition.EndComposition(cookie) };
            return self.step("SetText", Err(e));
        }
        self.finish_composition(cookie, &composition, false)
    }

    /// End `composition`; its text stays in the document.
    fn finish_composition(
        &self,
        cookie: u32,
        composition: &ITfComposition,
        settle_existing_selection: bool,
    ) -> Result<()> {
        if let Err(e) = display::unmark(&self.context, composition, cookie) {
            diag::log_key(|| format!("underline not taken off: {e}"));
        }
        if settle_existing_selection
            && let Err(e) = settle_selection(&self.context, composition, cookie)
        {
            diag::log(&format!("could not put the cursor after the text: {e}"));
        }
        // SAFETY: the composition and edit cookie are alive.
        match unsafe { composition.GetRange() } {
            Ok(range) => {
                // SAFETY: the range and edit cookie are alive.
                let empty = unsafe { range.IsEmpty(cookie) }.is_ok_and(|empty| empty.as_bool());
                if !empty {
                    if let Ok(after) = unsafe { range.Clone() }
                        && unsafe { after.Collapse(cookie, TF_ANCHOR_END) }.is_ok()
                    {
                        // Push finished text out of the composition range so CUAS
                        // emits `GCS_RESULTSTR` and clears `GUID_PROP_COMPOSING`.
                        let shifted = unsafe { composition.ShiftStart(cookie, &after) };
                        let already_ended = match &shifted {
                            Ok(()) => false,
                            Err(e) if e.code() == E_UNEXPECTED => true,
                            Err(e) => {
                                diag::log(&format!("could not shift composition start: {e}"));
                                false
                            }
                        };
                        if !settle_existing_selection
                            && let Err(e) = select(&self.context, cookie, after, false)
                        {
                            diag::log(&format!("could not put the cursor after the text: {e}"));
                        }
                        if already_ended {
                            return Ok(());
                        }
                    }
                } else if !settle_existing_selection
                    && let Err(e) = select(&self.context, cookie, range, false)
                {
                    diag::log(&format!("could not put the cursor after the text: {e}"));
                }
            }
            Err(e) if e.code() == E_UNEXPECTED => {
                diag::log_key(|| {
                    "composition was already terminated before finish_composition".to_owned()
                });
                return Ok(());
            }
            Err(e) => diag::log_key(|| format!("composition range before finish: {e}")),
        }
        // SAFETY: the composition is alive.
        match unsafe { composition.EndComposition(cookie) } {
            Ok(()) => Ok(()),
            Err(e) if e.code() == E_UNEXPECTED => {
                diag::log_key(|| "composition was already terminated on EndComposition".to_owned());
                Ok(())
            }
            Err(e) => self.step("EndComposition", Err(e)),
        }
    }
}

/// Asks the document where its cursor is on the screen.
#[implement(ITfEditSession)]
struct CaretQuery {
    context: ITfContext,
    found: Rc<Cell<Option<Rect>>>,
}

impl ITfEditSession_Impl for CaretQuery_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        guarded::<Result<()>>(
            "CaretQuery",
            Err(windows::Win32::Foundation::E_FAIL.into()),
            || {
                let mut selection = [TF_SELECTION::default()];
                let mut fetched = 0;
                // SAFETY: the buffer holds the one selection asked for.
                unsafe {
                    self.context.GetSelection(
                        cookie,
                        TF_DEFAULT_SELECTION,
                        &mut selection,
                        &mut fetched,
                    )
                }?;
                // SAFETY: the range was handed to us by GetSelection; taken once.
                let Some(range) = (unsafe { ManuallyDrop::take(&mut selection[0].range) }) else {
                    return Ok(());
                };
                // SAFETY: the context is alive.
                let view: ITfContextView = unsafe { self.context.GetActiveView() }?;
                let mut area = windows::Win32::Foundation::RECT::default();
                let mut clipped = BOOL::default();
                // SAFETY: the range, the rectangle and the flag live for the call.
                unsafe { view.GetTextExt(cookie, &range, &mut area, &mut clipped) }?;
                if area.left == 0 && area.top == 0 && area.right == 0 && area.bottom == 0 {
                    return Ok(());
                }
                self.found.set(Some(Rect {
                    left: area.left,
                    top: area.top,
                    right: area.right.max(area.left + 1),
                    bottom: area.bottom.max(area.top + 1),
                }));
                Ok(())
            },
        )
    }
}

/// Makes text services. Counted like the services: COM may hold a factory
/// without locking the server, and the DLL must not go away under it.
#[implement(IClassFactory)]
pub struct ClassFactory;

impl ClassFactory {
    fn new() -> Self {
        IN_USE.fetch_add(1, Ordering::SeqCst);
        ClassFactory
    }
}

impl Drop for ClassFactory {
    fn drop(&mut self) {
        IN_USE.fetch_sub(1, Ordering::SeqCst);
    }
}

impl IClassFactory_Impl for ClassFactory_Impl {
    // The signature, raw pointers included, is COM's: the caller owns them.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if object.is_null() || interface.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: the caller passes a pointer to write the result to.
        unsafe { *object = std::ptr::null_mut() };
        if outer.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let service: ITfTextInputProcessorEx = TextService::new().into();
        // SAFETY: `interface` and `object` are the caller's, checked above.
        unsafe { service.query(interface, object).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else if LOCKS.fetch_sub(1, Ordering::SeqCst) <= 0 {
            // More unlocks than locks: a bug of the caller. Keep the count sane.
            LOCKS.fetch_add(1, Ordering::SeqCst);
            return Err(E_INVALIDARG.into());
        }
        Ok(())
    }
}

/// The factory, as `DllGetClassObject` hands it out.
pub fn class_factory() -> IClassFactory {
    ClassFactory::new().into()
}

/// What `ITfTextInputProcessor` a created service is. Kept for tests that make
/// one without going through COM's class lookup.
pub fn new_text_service() -> ITfTextInputProcessor {
    let service: ITfTextInputProcessorEx = TextService::new().into();
    service
        .cast()
        .expect("the service implements the base interface")
}
