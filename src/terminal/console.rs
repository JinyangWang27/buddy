//! Goes to the tab of Windows Terminal or to the console window that a session runs in, on Windows.
//!
//! Every program with a console can be asked for the window of that console. In Windows Terminal, that is a hidden one,
//! which belongs to the window that shows the tab now, also after the tab was dragged elsewhere. Nothing names the tab
//! itself. Only the title of the console shows on it, and two tabs may have the same. So the title gets a mark at its
//! end for a moment, of characters that nobody sees, and the tab that shows the mark is the one. No tab is ever chosen
//! because its title looks right.
//!
//! A process has one console at most, and has to leave its own to look at another. Only a hook may do that. For
//! everything else, `buddy` runs itself once more, which also ends a look that hangs.

use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::process::{self, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HWND, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleTitleW, GetConsoleWindow, SetConsoleTitleW,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, ReleaseMutex,
    WaitForSingleObject,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCondition,
    IUIAutomationElement, IUIAutomationSelectionItemPattern, TreeScope_Descendants,
    UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowTextW, IsIconic,
    IsWindowVisible, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindowAsync,
};
use windows::core::{HSTRING, PWSTR};

use super::command::{PATIENCE, run};
use super::pane::Pane;

fn trace(what: &str) {
    if let Some(file) = env::var_os("BUDDY_TRACE") {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
            let _ = file.write_all(format!("{} {} {}\n", now % 10_000_000, process::id(), what).as_bytes());
        }
    }
}

/// The hidden command that looks at the console of another process.
pub const FIND: &str = "find-console";
/// Its process has no console, so that it can go to another one.
const DETACHED_PROCESS: u32 = 0x0000_0008;
/// The class of the windows of Windows Terminal, also of its Preview.
const TERMINAL: &str = "CASCADIA_HOSTING_WINDOW_CLASS";
/// The class of a console that has a window of its own.
const CONSOLE: &str = "ConsoleWindowClass";
/// What the file of a program with a console says about itself.
const FOR_CONSOLES: u16 = 3;
/// Processes between a hook and the shell of its tab. There are a handful.
const DEEPEST: usize = 64;
/// How long the hidden command may take for everything. It has to end by itself, or its mark stays in the title: after
/// `PATIENCE`, it is stopped. The rest of that is for its process to start.
const FINDING: Duration = Duration::from_secs(4);
/// How long the mark may take to show on the tab. Usually some ten milliseconds.
const MARKED: Duration = Duration::from_millis(700);
/// How long to look for the mark in a title that goes on changing.
const CHANGING: Duration = Duration::from_secs(3);
/// How long the marks stay for the last look, which begins at the end. Usually it takes some 30 milliseconds.
const LAST: Duration = Duration::from_millis(300);
/// How long the terminal may take to select a tab, and Windows to bring a window to the front.
const SHOWN: Duration = Duration::from_millis(700);
const LOOK: Duration = Duration::from_millis(5);
/// How often the title gets another mark once the agent has changed it, which is far more often than an agent does.
const AGAIN: Duration = Duration::from_millis(10);
/// Longest title that gets a mark. One that did not fit could not be put back.
const LONGEST: usize = 1024;
/// Room for such a title with its mark, and with the zero that ends it.
const ROOM: usize = LONGEST + u32::BITS as usize + 1;

/// The console this process belongs to by its parents: the one of the agent that runs this hook, or of the shell
/// above the agent. An agent usually starts its hooks without a console or with a hidden one.
///
/// Leaves the console of this process for good, so only a hook may call it.
pub(super) fn own() -> Option<Pane> {
    let parents = parents()?;
    let mut last = process::id();
    let mut born = born(last)?;
    let mut found: Option<(isize, Pane)> = None;
    for _ in 0..DEEPEST {
        // The number of a parent that has ended may belong to another process, which is younger than its child.
        let Some(parent) = parents.get(&last).copied().filter(|&parent| parent != 0) else {
            break;
        };
        let Some(earlier) = self::born(parent).filter(|&earlier| earlier <= born) else {
            break;
        };
        (last, born) = (parent, earlier);
        let console = Console::of(last).map(|console| (console.handle(), console.window()));
        match (&found, console) {
            // Not a terminal, or a hidden window: nothing that could be shown.
            (None, Some((Some(_), None))) => return None,
            (None, Some((Some(console), Some(_)))) => {
                found = Some((console, pane(last, born)));
            }
            // A program with windows of its own, such as an editor, may have been started from a tab. What runs inside
            // it does not show there.
            (None, None) if !is_for_consoles(last) => return None,
            // It has no console, or one without a window.
            (None, _) => {}
            // The highest one in the same tab stays as long as the tab does.
            (Some((known, _)), Some((Some(console), _))) if *known == console => {
                found = Some((console, pane(last, born)));
            }
            (Some(_), _) => break,
        }
    }
    found.map(|(_, pane)| pane)
}

fn pane(process: u32, born: u64) -> Pane {
    Pane::Console { process, born }
}

/// Every process with its parent.
fn parents() -> Option<HashMap<u32, u32>> {
    let mut parents = HashMap::new();
    // SAFETY: the snapshot is a handle of this function's own, and the entry has the size it names.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(all, &mut entry);
        while next.is_ok() {
            parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            next = Process32NextW(all, &mut entry);
        }
        let _ = CloseHandle(all);
    }
    Some(parents)
}

/// When a process was started, in units of 100 nanoseconds. With its number, that names it for good.
fn born(process: u32) -> Option<u64> {
    let mut times = [FILETIME::default(); 4];
    let [start, end, kernel, user] = &mut times;
    // SAFETY: the handle is this function's own, and each time is written to its own place.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let result = GetProcessTimes(process, start, end, kernel, user);
        let _ = CloseHandle(process);
        result.ok()?;
    }
    let [start, ..] = times;
    Some(u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime))
}

/// Whether the program of this process is made for a console. If that cannot be read, it does not count as one.
fn is_for_consoles(process: u32) -> bool {
    let path = || {
        let mut path = [0; 2 * LONGEST];
        let mut length = path.len() as u32;
        let text = PWSTR(path.as_mut_ptr());
        // SAFETY: the handle is this function's own, and the call gets the length of the place it writes to.
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
            let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, text, &mut length);
            let _ = CloseHandle(process);
            result.ok()?;
        }
        Some(OsString::from_wide(path.get(..length as usize)?))
    };
    let subsystem = path().and_then(|path| subsystem(File::open(path).ok()?));
    subsystem == Some(FOR_CONSOLES)
}

/// What a program is made for, as the head of its file says.
fn subsystem(mut file: impl Read + Seek) -> Option<u16> {
    let mut read = |at: u64| {
        let mut bytes = [0; 4];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        Some(u32::from_le_bytes(bytes))
    };
    let head = read(0x3c)?.into();
    let is_program = read(head)? == u32::from_le_bytes(*b"PE\0\0");
    // Behind the signature, the 20 bytes of the file header and 68 of the next one.
    is_program.then(|| read(head + 92))?.map(|word| word as u16)
}

/// The console of another process, which this one belongs to until the value is dropped.
struct Console;

/// A window on the screen that shows a console.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Window {
    /// Of Windows Terminal, with tabs.
    Tabs(HWND),
    /// The console's own.
    Plain(HWND),
}

impl Window {
    fn handle(self) -> HWND {
        match self {
            Self::Tabs(window) | Self::Plain(window) => window,
        }
    }
}

impl Console {
    /// `None` if the process has none, or runs with more rights than this one.
    fn of(process: u32) -> Option<Self> {
        // SAFETY: these change nothing but the console of this process.
        unsafe {
            let _ = FreeConsole();
            AttachConsole(process).ok()?;
        }
        Some(Self)
    }

    /// The window of the console itself, which stands for it. A console that was made without one has none.
    fn handle(&self) -> Option<isize> {
        // SAFETY: it only asks.
        let window = unsafe { GetConsoleWindow() };
        (!window.is_invalid()).then_some(window.0 as isize)
    }

    /// The window that shows it. Other terminals than Windows Terminal do not say which one that is.
    fn window(&self) -> Option<Window> {
        // SAFETY: they only ask, and a window that is gone has no class.
        unsafe {
            let own = GetConsoleWindow();
            let top = GetAncestor(own, GA_ROOTOWNER);
            match class(top).as_str() {
                TERMINAL => Some(Window::Tabs(top)),
                CONSOLE if top == own && IsWindowVisible(own).as_bool() => Some(Window::Plain(own)),
                _ => None,
            }
        }
    }

    /// `None` without one, and if it is longer than one with a mark.
    fn title(&self) -> Option<String> {
        // One more than there may be, so that a title that fills it is known to be cut.
        let mut title = [0; ROOM + 1];
        // SAFETY: the call gets the length of the place it writes to.
        let length = unsafe { GetConsoleTitleW(&mut title) } as usize;
        let title = title.get(..length).filter(|_| length < ROOM)?;
        String::from_utf16(title).ok().filter(|t| !t.is_empty())
    }

    fn set_title(&self, title: &str) -> Option<()> {
        // SAFETY: the text lives until the call is over.
        unsafe { SetConsoleTitleW(&HSTRING::from(title)) }.ok()
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: it changes nothing but the console of this process.
        let _ = unsafe { FreeConsole() };
    }
}

fn class(window: HWND) -> String {
    let mut name = [0; 128];
    // SAFETY: the call gets the length of the place it writes to.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

/// Brings the tab or the window to the front. `None` if Buddy cannot tell which tab it is, or if Windows did not let
/// the window come. The window may be in front although the tab is not known.
pub(super) fn focus(process: u32, born: u64, cancelled: &AtomicBool) -> Option<()> {
    let (window, is_shown) = ask(process, born, true, cancelled)?;
    let is_in_front = bring_to_front(window, cancelled);
    (is_shown && is_in_front).then_some(())
}

/// Brings only the window to the front, whichever tab it shows. Whether that worked.
pub(super) fn raise(process: u32, born: u64, cancelled: &AtomicBool) -> bool {
    ask(process, born, false, cancelled)
        .is_some_and(|(window, _)| bring_to_front(window, cancelled))
}

/// Asks the hidden command for the window, and whether it shows the session now.
fn ask(process: u32, born: u64, tab: bool, cancelled: &AtomicBool) -> Option<(HWND, bool)> {
    if cancelled.load(Ordering::Relaxed) {
        return None;
    }
    let mut command = Command::new(env::current_exe().ok()?);
    command
        .arg(FIND)
        .args([process.to_string(), born.to_string()])
        .args(tab.then_some("--tab"))
        .creation_flags(DETACHED_PROCESS);
    // Once it runs, it is not cancelled: only the command itself can take its mark away again, and it soon ends.
    let answer = run(command, Instant::now() + PATIENCE, &AtomicBool::new(false))?;
    let (window, is_shown) = serde_json::from_slice::<(isize, bool)>(&answer).ok()?;
    Some((HWND(window as *mut _), is_shown))
}

/// Windows allows it to the program that the user has just used and to what that program started, such as the pet
/// after a click. To others it says no, and may let the button in the taskbar blink.
fn bring_to_front(window: HWND, cancelled: &AtomicBool) -> bool {
    if cancelled.load(Ordering::Relaxed) {
        return false;
    }
    // SAFETY: a window that is gone does nothing.
    unsafe {
        // Windows Terminal can hide instead of minimizing.
        if !IsWindowVisible(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_SHOW);
        }
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
            wait(SHOWN, || (!IsIconic(window).as_bool()).then_some(()));
        }
        // What it returns says little: it also says yes when nothing happens.
        let _ = SetForegroundWindow(window);
        let is_there = || GetForegroundWindow() == window && IsWindowVisible(window).as_bool();
        wait(SHOWN, || is_there().then_some(())).is_some()
    }
}

/// Looks until there is an answer, for a while.
fn wait<T>(patience: Duration, look: impl Fn() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + patience;
    wait_while(|| Instant::now() < deadline, look)
}

/// The same for as long as `may_come` says. A look can take longer than all the patience there is, and tells nothing of
/// what came while it ran. So the last one begins only after that.
fn wait_while<T>(may_come: impl Fn() -> bool, look: impl Fn() -> Option<T>) -> Option<T> {
    loop {
        let is_last = !may_come();
        let found = look();
        if found.is_some() || is_last {
            return found;
        }
        thread::sleep(LOOK);
    }
}

/// The hidden command. Selects the tab if it is asked to, and prints the window and whether that shows the session.
/// Prints nothing if there is no window.
pub fn find(process: u32, born: u64, tab: bool) {
    let deadline = Instant::now() + FINDING;
    let found = || {
        let console = Console::of(process)?;
        // Asked now that this process is in the console, so it is the one of that process and of no later one.
        let window = (self::born(process)? == born).then(|| console.window())??;
        let is_shown = match window {
            Window::Plain(_) => true,
            Window::Tabs(window) => tab && show_tab(window, &console, deadline).is_some(),
        };
        Some((window.handle().0 as isize, is_shown))
    };
    if let Some(answer) = found() {
        let _ = write!(io::stdout(), "{}", serde_json::json!(answer));
    }
}

/// Selects the tab of this console. `None` if none is certain to be it: its title is fixed, or the console is in a
/// split without the focus, whose title does not show.
fn show_tab(window: HWND, console: &Console, deadline: Instant) -> Option<()> {
    // This alone can take three seconds. So it comes before the turn, and only `deadline` counts it.
    let tabs = Tabs::of(window)?;
    let left = || deadline.saturating_duration_since(Instant::now());
    let _turn = Turn::at(console.handle()?, left())?;
    let end = Instant::now() + CHANGING.min(left());
    // Also with a single tab: it may be split, and only the mark tells that the session has the focus there.
    trace("find: turn");
    let marked = Marked::new(console)?;
    let looks = std::cell::Cell::new(0);
    let may_show = || marked.age() < MARKED && Instant::now() < end;
    let shown = marked.while_kept(end + LAST, || {
        wait_while(may_show, || { looks.set(looks.get() + 1); tabs.with(&marked.marks) })
    });
    trace(&format!("find: shown {} after {} looks", shown.is_some(), looks.get()));
    let shown = shown?;
    drop(marked);
    match shown {
        Shown::On(tab) => select(&tab),
        Shown::Alone => Some(()),
    }
}

fn select(tab: &IUIAutomationElement) -> Option<()> {
    // SAFETY: all of these are calls to objects that count who uses them.
    unsafe {
        let item: IUIAutomationSelectionItemPattern =
            tab.GetCurrentPatternAs(UIA_SelectionItemPatternId).ok()?;
        let is_selected = || {
            item.CurrentIsSelected()
                .is_ok_and(|is| is.as_bool())
                .then_some(())
        };
        if is_selected().is_some() {
            return Some(());
        }
        item.Select().ok()?;
        wait(SHOWN, is_selected)
    }
}

/// Where a mark was found.
enum Shown {
    On(IUIAutomationElement),
    /// The window shows no tabs, as in focus mode and in full screen. Its title is that of the tab it shows.
    Alone,
}

/// The tabs of a window of Windows Terminal, by what it tells to programs such as screen readers.
struct Tabs {
    window: HWND,
    element: IUIAutomationElement,
    is_tab: IUIAutomationCondition,
    /// Has the names come with the tabs, which is faster than to ask for each.
    names: IUIAutomationCacheRequest,
}

impl Tabs {
    fn of(window: HWND) -> Option<Self> {
        // SAFETY: this process uses these objects on this thread only, and makes no window.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let names = automation.CreateCacheRequest().ok()?;
            names.AddProperty(UIA_NamePropertyId).ok()?;
            let kind = VARIANT::from(UIA_TabItemControlTypeId.0);
            Some(Self {
                window,
                element: automation.ElementFromHandle(window).ok()?,
                is_tab: automation
                    .CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)
                    .ok()?,
                names,
            })
        }
    }

    fn all(&self) -> Option<Vec<IUIAutomationElement>> {
        // SAFETY: as above, and each index is within the length.
        unsafe {
            let found = self
                .element
                .FindAllBuildCache(TreeScope_Descendants, &self.is_tab, &self.names)
                .ok()?;
            (0..found.Length().ok()?)
                .map(|at| found.GetElement(at).ok())
                .collect()
        }
    }

    /// Where one of these marks shows. The name of a tab is its title.
    fn with(&self, marks: &[String; 2]) -> Option<Shown> {
        let is_marked = |title: &str| marks.iter().any(|mark| title.contains(mark));
        let tabs = self.all()?;
        if tabs.is_empty() {
            let mut title = [0; ROOM];
            // SAFETY: the call gets the length of the place it writes to.
            let length = unsafe { GetWindowTextW(self.window, &mut title) };
            let title = String::from_utf16_lossy(&title[..usize::try_from(length).unwrap_or(0)]);
            return is_marked(&title).then_some(Shown::Alone);
        }
        // SAFETY: as above.
        let name = |tab: &IUIAutomationElement| unsafe { tab.CachedName() };
        tabs.into_iter()
            .find(|tab| name(tab).is_ok_and(|name| is_marked(&String::from_utf16_lossy(&name))))
            .map(Shown::On)
    }
}

/// The right to mark the title of a console, until this is dropped. Two jumps at once would each put back a title with
/// the mark of the other.
struct Turn(HANDLE);

impl Turn {
    /// `None` if the other jump does not end in time.
    fn at(console: isize, patience: Duration) -> Option<Self> {
        let name = HSTRING::from(format!("Local\\buddy-console-{console}"));
        // SAFETY: the handle is this function's own until it is in the value.
        unsafe {
            let turn = CreateMutexW(None, false, &name).ok()?;
            match WaitForSingleObject(turn, patience.as_millis() as u32) {
                // The latter if the other one was stopped.
                WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Self(turn)),
                _ => {
                    let _ = CloseHandle(turn);
                    None
                }
            }
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's own, and the thread that waited for it drops it.
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// The title of a console with a mark at its end, until this is dropped.
struct Marked<'a> {
    console: &'a Console,
    /// Each of them stands for this jump.
    marks: [String; 2],
    /// The title of the agent that got a mark last, and when it got the first one.
    title: Mutex<(String, Instant)>,
}

impl<'a> Marked<'a> {
    fn new(console: &'a Console) -> Option<Self> {
        // The start tells this process from an earlier one with its number, whose mark may still be on another tab.
        let own = process::id();
        let number = own ^ born(own)? as u32;
        let marked = Self {
            console,
            marks: [number, !number].map(mark),
            title: Mutex::new((String::new(), Instant::now())),
        };
        marked.put(&marked.marks[0])?;
        Some(marked)
    }

    /// Gives the title as it is now this mark.
    fn put(&self, mark: &str) -> Option<()> {
        let from = Instant::now();
        let now = self.console.title()?;
        let is_new = !self.is_on(&now);
        let title = unmarked(now);
        // With the mark, a longer one could not be read again, and the mark would stay.
        if title.encode_utf16().count() > LONGEST {
            return None;
        }
        self.console.set_title(&format!("{title}{mark}"))?;
        trace(&format!("put {title:?} took {:?} new {is_new}", from.elapsed()));
        if is_new {
            *self.last() = (title, Instant::now());
        }
        Some(())
    }

    /// Has a mark show on the tab for as long as `look` runs, also if the agent goes on changing its title.
    ///
    /// Windows Terminal shows a change at once, waits for 200 ms, shows what the title is then, and shows the next change
    /// at once again. So an agent that changes its title every 100 ms or so has just that shown each time, and a mark on
    /// it only for the moment before the next change, however fast it is put there. Two marks that take turns are the
    /// next change themselves, and stay for the 200 ms.
    ///
    /// A look may hang with the terminal, until this process is stopped. So after `end`, the marks go away without it.
    fn while_kept<T>(&self, end: Instant, look: impl FnOnce() -> T) -> T {
        /// Ends the thread, also if `look` panics: the scope waits for it.
        struct Over<'a>(&'a AtomicBool);
        impl Drop for Over<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }

        let is_over = AtomicBool::new(false);
        thread::scope(|scope| {
            let _over = Over(&is_over);
            let keep = || {
                if env::var_os("BUDDY_VARIANT").is_some_and(|v| v == "high") {
                    unsafe {
                        let _ = windows::Win32::System::Threading::SetThreadPriority(windows::Win32::System::Threading::GetCurrentThread(), windows::Win32::System::Threading::THREAD_PRIORITY_HIGHEST);
                    }
                }
                let mut changes = false;
                for mark in self.marks.iter().cycle() {
                    if is_over.load(Ordering::Relaxed) {
                        break;
                    }
                    if Instant::now() >= end {
                        return self.take_away();
                    }
                    // A quiet agent keeps the one that it has. A title that cannot get one now may be followed by one
                    // that can.
                    if changes || !self.is_there() {
                        changes |= self.put(mark).is_some();
                    }
                    thread::sleep(AGAIN);
                }
            };
            // Without a thread to spare, the mark is there once, which is enough for an agent that is quiet.
            let _ = thread::Builder::new().spawn_scoped(scope, keep);
            look()
        })
    }

    fn take_away(&self) {
        // What the agent has set meanwhile stays.
        if self.is_there() {
            let _ = self.console.set_title(&self.last().0);
        }
    }

    /// For how long the agent has left its title alone.
    fn age(&self) -> Duration {
        self.last().1.elapsed()
    }

    fn last(&self) -> MutexGuard<'_, (String, Instant)> {
        self.title.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_on(&self, title: &str) -> bool {
        self.marks.iter().any(|mark| title.ends_with(mark))
    }

    fn is_there(&self) -> bool {
        self.console.title().is_some_and(|title| self.is_on(&title))
    }
}

impl Drop for Marked<'_> {
    fn drop(&mut self) {
        self.take_away();
    }
}

/// The title without the mark of a jump that was stopped before it could take it away.
fn unmarked(mut title: String) -> String {
    let is_mark = |char| matches!(char, '\u{200b}' | '\u{200c}');
    let length = mark(0).len();
    if let Some(at) = title.len().checked_sub(length)
        && title.get(at..).is_some_and(|end| end.chars().all(is_mark))
    {
        title.truncate(at);
    }
    title
}

/// A number in characters without a width. Each jump has another one, so that two do not mix.
fn mark(number: u32) -> String {
    let bit = |at| {
        if number >> at & 1 == 0 {
            '\u{200b}'
        } else {
            '\u{200c}'
        }
    };
    (0..u32::BITS).map(bit).collect()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::panic::{self, AssertUnwindSafe};

    use super::*;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    /// An end that no test comes to.
    fn later() -> Instant {
        Instant::now() + Duration::from_secs(600)
    }

    /// Has the test of this name run in a process of its own, since it leaves the console of whoever runs the tests, and
    /// hands it that of another process there.
    fn apart(name: &str, test: impl FnOnce(&Console)) {
        const APART: &str = "BUDDY_TEST_APART";
        if env::var_os(APART).is_none() {
            let name = format!("terminal::console::tests::{name}");
            let output = Command::new(env::current_exe().unwrap())
                .args([&name, "--exact", "--nocapture"])
                .env(APART, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&output.stdout);
            assert!(said.contains("1 passed"), "{output:?}");
            return;
        }
        // It has a console without a window, for as long as it waits for input.
        let mut other = Command::new("cmd")
            .args(["/c", "pause"])
            .stdin(process::Stdio::piped())
            .stdout(process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let console = wait(Duration::from_secs(10), || Console::of(other.id())).unwrap();
        test(&console);
        drop(console);
        other.kill().unwrap();
        other.wait().unwrap();
    }

    #[test]
    fn a_title_of_any_length_is_put_back() {
        apart("a_title_of_any_length_is_put_back", |console| {
            for length in [1, 990, 991, 1000, 1022, 1023, LONGEST] {
                let title = "x".repeat(length);
                console.set_title(&title).unwrap();
                let marked = Marked::new(console).unwrap();
                assert!(marked.is_there(), "{length}");
                assert_ne!(console.title().unwrap(), title);
                drop(marked);
                assert_eq!(console.title().unwrap(), title, "{length}");
            }
            for length in [LONGEST + 1, 2 * ROOM] {
                console.set_title(&"x".repeat(length)).unwrap();
                assert!(Marked::new(console).is_none(), "{length}");
            }
        });
    }

    #[test]
    fn a_mark_goes_on_changing_in_each_title_that_a_busy_agent_sets() {
        let name = "a_mark_goes_on_changing_in_each_title_that_a_busy_agent_sets";
        apart(name, |console| {
            console.set_title("web").unwrap();
            let marked = Marked::new(console).unwrap();
            // While the tabs are looked at, which takes longer than an agent waits before it sets another title.
            marked.while_kept(later(), || {
                for turn in 0..10 {
                    let title = format!("web {turn}");
                    // Both take turns from then on, so that the terminal has a change to show that is marked.
                    for mark in marked.marks.iter().chain(&marked.marks) {
                        let is_marked = || {
                            let now = console.title()?;
                            // Set in the very instant in which a mark is, it would be lost.
                            if unmarked(now.clone()) != title {
                                console.set_title(&title)?;
                            }
                            (now == format!("{title}{mark}")).then_some(())
                        };
                        assert!(wait(Duration::from_secs(10), is_marked).is_some());
                    }
                }
            });
            assert!(marked.is_there());
            drop(marked);
            assert_eq!(console.title().unwrap(), "web 9");

            // That of a quiet one gets its mark once. What the agent sets once nobody looks any more stays as it is.
            let marked = Marked::new(console).unwrap();
            let first = console.title();
            marked.while_kept(later(), || {
                for _ in 0..20 {
                    thread::sleep(LOOK);
                    assert_eq!(console.title(), first);
                }
            });
            console.set_title("web").unwrap();
            drop(marked);
            assert_eq!(console.title().unwrap(), "web");
        });
    }

    #[test]
    fn a_look_that_panics_ends_the_marks_and_puts_the_title_back() {
        let name = "a_look_that_panics_ends_the_marks_and_puts_the_title_back";
        apart(name, |console| {
            console.set_title("web").unwrap();
            let look = || {
                let marked = Marked::new(console).unwrap();
                marked.while_kept(later(), || panic!("as a test that fails"));
            };
            assert!(panic::catch_unwind(AssertUnwindSafe(look)).is_err());
            assert_eq!(console.title().unwrap(), "web");
        });
    }

    #[test]
    fn the_title_is_back_in_time_also_if_a_look_hangs() {
        let name = "the_title_is_back_in_time_also_if_a_look_hangs";
        apart(name, |console| {
            console.set_title("web").unwrap();
            let marked = Marked::new(console).unwrap();
            marked.while_kept(Instant::now() + 5 * AGAIN, || {
                let is_back = || (console.title()? == "web").then_some(());
                assert!(wait(Duration::from_secs(10), is_back).is_some());
            });
        });
    }

    #[test]
    fn a_title_that_can_get_no_mark_for_a_while_gets_one_after_it() {
        let name = "a_title_that_can_get_no_mark_for_a_while_gets_one_after_it";
        apart(name, |console| {
            console.set_title("web").unwrap();
            let marked = Marked::new(console).unwrap();
            marked.while_kept(later(), || {
                let long = "x".repeat(LONGEST + 1);
                // It may be set in the very instant in which a mark is, and then it would be lost.
                let is_long = || {
                    console.set_title(&long)?;
                    thread::sleep(3 * AGAIN);
                    (console.title() == Some(long.clone())).then_some(())
                };
                assert!(wait(Duration::from_secs(10), is_long).is_some());
                let is_marked = || {
                    if !marked.is_there() {
                        console.set_title("web 2")?;
                    }
                    marked.is_there().then_some(())
                };
                assert!(wait(Duration::from_secs(10), is_marked).is_some());
            });
            drop(marked);
            assert_eq!(console.title().unwrap(), "web 2");
        });
    }

    #[test]
    fn a_look_that_takes_longer_than_the_patience_is_not_the_last_one() {
        // What it looks for came while the first look ran, which did not see it.
        let looks = Cell::new(0);
        let look = || {
            looks.set(looks.get() + 1);
            thread::sleep(Duration::from_millis(20));
            (looks.get() > 1).then_some(())
        };
        assert!(wait(Duration::from_millis(1), look).is_some());
        assert_eq!(looks.get(), 2);
        // If it does not come, one look after the patience is enough.
        let looks = Cell::new(0);
        let never = || {
            looks.set(looks.get() + 1);
            None::<()>
        };
        assert!(wait(Duration::ZERO, never).is_none());
        assert_eq!(looks.get(), 1);
    }

    #[test]
    fn one_jump_at_a_time_marks_a_title() {
        const SHORT: Duration = Duration::from_millis(50);
        // No window has these.
        let (console, other) = (-1, -2);
        let first = Turn::at(console, SHORT).unwrap();
        let get = |console| thread::spawn(move || Turn::at(console, SHORT).is_some());
        assert!(!get(console).join().unwrap());
        assert!(get(other).join().unwrap());
        drop(first);
        assert!(get(console).join().unwrap());
    }

    #[test]
    fn a_mark_that_was_left_goes_away() {
        for title in ["", "web", "网页 ✳"] {
            assert_eq!(unmarked(format!("{title}{}", mark(4242))), title);
            assert_eq!(unmarked(title.into()), title);
        }
        // Such characters may also belong to the title.
        assert_eq!(unmarked("web\u{200b}".into()), "web\u{200b}");
    }

    #[test]
    fn a_program_says_whether_it_is_made_for_a_console() {
        let own = File::open(env::current_exe().unwrap()).unwrap();
        assert_eq!(subsystem(own), Some(FOR_CONSOLES));
        let explorer = env::var("SystemRoot").unwrap() + r"\explorer.exe";
        assert_eq!(subsystem(File::open(explorer).unwrap()), Some(2));
        for broken in [&b""[..], &[0; 64], &[0xff; 400]] {
            assert_eq!(subsystem(io::Cursor::new(broken)), None);
        }
        assert!(is_for_consoles(process::id()));
    }

    #[test]
    fn each_mark_is_another_and_none_is_part_of_another() {
        let marks: Vec<_> = [0, 1, 2, 4, 1 << 31, u32::MAX].map(mark).into();
        for (at, mark) in marks.iter().enumerate() {
            assert_eq!(mark.chars().count(), 32);
            let holding = marks.iter().filter(|other| other.contains(mark.as_str()));
            assert_eq!(holding.count(), 1, "{at}");
        }
    }
}
