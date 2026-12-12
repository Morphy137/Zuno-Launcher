//! The shell service: one background thread with a hidden window that owns everything Windows
//! delivers to an app rather than to one of its windows — global hotkeys, the tray icon and its
//! menu, and activation requests from later launches. Its message loop blocks in `GetMessageW`,
//! so it costs nothing while idle. Events reach the UI through an async channel.

use std::{cell::RefCell, path::PathBuf, sync::mpsc, thread::JoinHandle};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
            Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey},
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
                NIN_SELECT, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    hotkey::Accelerator,
    instance::{self, InstanceGuard},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellEvent {
    /// A hotkey registered with [`ShellService::register_hotkey`] was pressed.
    Hotkey(u32),
    /// The app was launched again; these are that launch's arguments (program name excluded).
    SecondInstance(Vec<String>),
    /// The tray icon was clicked (or selected with the keyboard).
    TrayActivated,
    /// A tray menu item was chosen.
    TrayMenu(u32),
}

#[derive(Clone, Debug)]
pub enum TrayIcon {
    /// The first icon resource of the executable, or the system application icon.
    Application,
    /// An `.ico` file.
    File(PathBuf),
}

#[derive(Clone, Debug)]
pub enum TrayItem {
    /// `id` must not be 0.
    Action {
        id: u32,
        label: String,
    },
    Separator,
}

/// The tray icon. Labels are user-facing: pass localized strings.
#[derive(Clone, Debug)]
pub struct TrayOptions {
    pub tooltip: String,
    pub icon: TrayIcon,
    pub menu: Vec<TrayItem>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum HotkeyError {
    /// Another app (or another id of this app) owns the combination.
    Unavailable,
    /// Ids must be below 0xC000.
    InvalidId,
    /// The service thread is gone.
    Stopped,
}

impl std::fmt::Display for HotkeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Unavailable => "the hotkey is registered by another application",
            Self::InvalidId => "hotkey ids must be below 0xC000",
            Self::Stopped => "the shell service has stopped",
        };
        f.write_str(text)
    }
}

impl std::error::Error for HotkeyError {}

enum Command {
    RegisterHotkey(u32, Accelerator, mpsc::Sender<Result<(), HotkeyError>>),
    UnregisterHotkey(u32),
    SetTray(Option<TrayOptions>),
}

const WM_COMMAND_READY: u32 = WM_APP + 1;
const WM_TRAY: u32 = WM_APP + 2;
const TRAY_UID: u32 = 1;
/// `NIN_SELECT | NINF_KEY` (not exported by `windows`).
const NIN_KEYSELECT: u32 = NIN_SELECT | 0x1;

/// Running service; stopping it (drop) removes the tray icon and the hotkeys.
pub struct ShellService {
    hwnd: isize,
    commands: mpsc::Sender<Command>,
    thread: Option<JoinHandle<()>>,
}

impl ShellService {
    /// Starts the service thread. With `instance`, later launches of the same instance reach it
    /// as [`ShellEvent::SecondInstance`].
    pub fn start(
        instance: Option<&InstanceGuard>,
        tray: Option<TrayOptions>,
    ) -> windows::core::Result<(Self, async_channel::Receiver<ShellEvent>)> {
        let class = match instance {
            Some(guard) => instance::service_class(&guard.name),
            None => format!("Zuno.Shell.{}", std::process::id()),
        };
        let (events_tx, events) = async_channel::unbounded();
        let (commands, commands_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("zuno-shell-service".into())
            .spawn(move || run(class, tray, events_tx, commands_rx, ready_tx))
            .expect("spawn shell service thread");
        let hwnd = ready_rx.recv().unwrap_or_else(|_| Err(windows::core::Error::from_thread()))?;
        Ok((Self { hwnd, commands, thread: Some(thread) }, events))
    }

    fn send(&self, command: Command) -> bool {
        self.commands.send(command).is_ok()
            && unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_COMMAND_READY, WPARAM(0), LPARAM(0)) }.is_ok()
    }

    /// Registers (or re-registers) hotkey `id`. Presses arrive as [`ShellEvent::Hotkey`].
    pub fn register_hotkey(&self, id: u32, accelerator: Accelerator) -> Result<(), HotkeyError> {
        if id >= 0xC000 {
            return Err(HotkeyError::InvalidId);
        }
        let (tx, rx) = mpsc::channel();
        if !self.send(Command::RegisterHotkey(id, accelerator, tx)) {
            return Err(HotkeyError::Stopped);
        }
        rx.recv().unwrap_or(Err(HotkeyError::Stopped))
    }

    pub fn unregister_hotkey(&self, id: u32) {
        self.send(Command::UnregisterHotkey(id));
    }

    /// Adds, updates (e.g. relabels after a language change) or removes the tray icon.
    pub fn set_tray(&self, tray: Option<TrayOptions>) {
        self.send(Command::SetTray(tray));
    }
}

impl Drop for ShellService {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct State {
    events: async_channel::Sender<ShellEvent>,
    commands: mpsc::Receiver<Command>,
    tray: Option<TrayOptions>,
    tray_icon: Option<HICON>,
    hotkeys: Vec<u32>,
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn run(
    class: String,
    tray: Option<TrayOptions>,
    events: async_channel::Sender<ShellEvent>,
    commands: mpsc::Receiver<Command>,
    ready: mpsc::Sender<windows::core::Result<isize>>,
) {
    let created = unsafe { create_window(&class) };
    let hwnd = match created {
        Ok(hwnd) => hwnd,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    STATE.with(|s| {
        *s.borrow_mut() =
            Some(State { events, commands, tray: None, tray_icon: None, hotkeys: Vec::new(), taskbar_created })
    });
    set_tray(hwnd, tray);
    let _ = ready.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn create_window(class: &str) -> windows::core::Result<HWND> {
    unsafe {
        // Tray menus and icons are positioned in physical px on any monitor.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?;
        let class = HSTRING::from(class);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
        // A hidden top-level window rather than a message-only one: only top-level windows get
        // the TaskbarCreated broadcast (re-add the tray icon after Explorer restarts) and can
        // own a tray menu.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            &class,
            &class,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        // An elevated primary still takes activation requests from a normal launch (UIPI drops
        // WM_COPYDATA from lower integrity otherwise). It carries only launch arguments, which
        // that process could pass by starting Zuno anyway.
        if let Err(e) = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None) {
            eprintln!("activation from non-elevated launches unavailable: {e:?}");
        }
        Ok(hwnd)
    }
}

fn emit(event: ShellEvent) {
    STATE.with(|s| {
        if let Some(state) = s.borrow().as_ref() {
            let _ = state.events.try_send(event);
        }
    });
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    zuno_core::ffi::guard("shell service window", || LRESULT(0), || unsafe { service_proc(hwnd, msg, wparam, lparam) })
}

unsafe fn service_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND_READY => {
            drain_commands(hwnd);
            LRESULT(0)
        }
        WM_HOTKEY => {
            emit(ShellEvent::Hotkey(wparam.0 as u32));
            LRESULT(0)
        }
        WM_COPYDATA => {
            let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if data.dwData != instance::ACTIVATE_MAGIC {
                return LRESULT(0);
            }
            let words = if data.lpData.is_null() {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(data.lpData as *const u16, data.cbData as usize / 2) }
            };
            emit(ShellEvent::SecondInstance(instance::decode_args(words)));
            LRESULT(1)
        }
        WM_TRAY => {
            // NOTIFYICON_VERSION_4: the event is in the low word of lParam, the anchor in wParam.
            match (lparam.0 & 0xFFFF) as u32 {
                NIN_SELECT | NIN_KEYSELECT => emit(ShellEvent::TrayActivated),
                WM_CONTEXTMENU => {
                    let x = (wparam.0 & 0xFFFF) as i16 as i32;
                    let y = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    show_tray_menu(hwnd, POINT { x, y });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            set_tray(hwnd, None);
            let hotkeys = STATE.with(|s| s.borrow_mut().as_mut().map(|st| std::mem::take(&mut st.hotkeys)));
            for id in hotkeys.unwrap_or_default() {
                unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), id as i32);
                }
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            let taskbar_created = STATE.with(|s| s.borrow().as_ref().map(|st| st.taskbar_created));
            if taskbar_created == Some(msg) {
                let tray = STATE.with(|s| s.borrow_mut().as_mut().and_then(|st| st.tray.take()));
                // Explorer restarted: the old icon is gone, so add it again from scratch.
                STATE.with(|s| s.borrow_mut().as_mut().map(|st| st.tray_icon.take().map(destroy_icon)));
                set_tray(hwnd, tray);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn drain_commands(hwnd: HWND) {
    loop {
        let command = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.commands.try_recv().ok()));
        let Some(command) = command else { return };
        match command {
            Command::RegisterHotkey(id, accelerator, reply) => {
                let mods = HOT_KEY_MODIFIERS(accelerator.modifiers.bits() | MOD_NOREPEAT.0);
                let result = unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), id as i32);
                    RegisterHotKey(Some(hwnd), id as i32, mods, u32::from(accelerator.vk))
                };
                STATE.with(|s| {
                    if let Some(st) = s.borrow_mut().as_mut() {
                        st.hotkeys.retain(|&h| h != id);
                        if result.is_ok() {
                            st.hotkeys.push(id);
                        }
                    }
                });
                let _ = reply.send(result.map_err(|_| HotkeyError::Unavailable));
            }
            Command::UnregisterHotkey(id) => {
                unsafe {
                    let _ = UnregisterHotKey(Some(hwnd), id as i32);
                }
                STATE.with(|s| s.borrow_mut().as_mut().map(|st| st.hotkeys.retain(|&h| h != id)));
            }
            Command::SetTray(tray) => set_tray(hwnd, tray),
        }
    }
}

fn destroy_icon(icon: HICON) {
    unsafe {
        let _ = DestroyIcon(icon);
    }
}

fn load_icon(icon: &TrayIcon) -> Option<HICON> {
    unsafe {
        let (cx, cy) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let handle = match icon {
            TrayIcon::File(path) => {
                LoadImageW(None, &HSTRING::from(path.as_os_str()), IMAGE_ICON, cx, cy, LR_LOADFROMFILE)
            }
            TrayIcon::Application => {
                let module = GetModuleHandleW(None).ok()?;
                // Resource id 1 is the conventional application icon.
                LoadImageW(
                    Some(module.into()),
                    PCWSTR(std::ptr::without_provenance(1)),
                    IMAGE_ICON,
                    cx,
                    cy,
                    LR_DEFAULTCOLOR,
                )
            }
        };
        match handle {
            Ok(h) => Some(HICON(h.0)),
            Err(_) => LoadIconW(None, IDI_APPLICATION).ok(),
        }
    }
}

fn set_tray(hwnd: HWND, tray: Option<TrayOptions>) {
    let previous = STATE.with(|s| s.borrow_mut().as_mut().map(|st| (st.tray.take(), st.tray_icon.take())));
    let (previous, previous_icon) = previous.unwrap_or_default();
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        ..Default::default()
    };
    let Some(tray) = tray else {
        if previous.is_some() {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            }
        }
        if let Some(icon) = previous_icon {
            destroy_icon(icon);
        }
        return;
    };
    let icon = load_icon(&tray.icon);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = icon.unwrap_or_default();
    for (dst, src) in data.szTip.iter_mut().take(127).zip(tray.tooltip.encode_utf16()) {
        *dst = src;
    }
    unsafe {
        if previous.is_some() {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        } else {
            let _ = Shell_NotifyIconW(NIM_ADD, &data);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }
    if let Some(old) = previous_icon {
        destroy_icon(old);
    }
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.tray = Some(tray);
            st.tray_icon = icon;
        }
    });
}

fn show_tray_menu(hwnd: HWND, at: POINT) {
    let items = STATE.with(|s| s.borrow().as_ref().and_then(|st| st.tray.as_ref().map(|t| t.menu.clone())));
    let Some(items) = items.filter(|i| !i.is_empty()) else { return };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for item in &items {
            let _ = match item {
                TrayItem::Action { id, label } => {
                    AppendMenuW(menu, MF_STRING, *id as usize, &HSTRING::from(label.as_str()))
                }
                TrayItem::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            };
        }
        // Without the foreground the menu would not close when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, hwnd, None).0 as u32;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if chosen != 0 {
            emit(ShellEvent::TrayMenu(chosen));
        }
    }
}
