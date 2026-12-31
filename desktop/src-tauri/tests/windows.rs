//! The pet on a real desktop of Windows: its window, the mouse and the keyboard. It moves the mouse of whoever is
//! there, and starts the pet with a data directory of its own, so it runs only if `BUDDY_PET` names a built pet and
//! `BUDDY_BIN` a built `buddy`, as in the workflow. Without them it passes and says so. Its settings are of its own
//! too. A pet that runs already has to be closed first, or it takes the place of this one.
//!
//! Windows makes up the mouse here with `SendInput`, which reaches windows as a real one does. There is one screen,
//! and nobody sees whether it looks right: for that, pictures of the screen go to the folder `BUDDY_PICTURES`.
//!
//! The jump also needs Windows Terminal, Git for Windows and Node, and opens some terminals.
#![cfg(windows)]

use std::cell::RefCell;
use std::env;
use std::fs;
use std::mem;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::ptr;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Held by the test that has the mouse and the keyboard.
static DESK: Mutex<()> = Mutex::new(());

/// Tries until it is so, for a while.
fn until(what: &str, is_so: impl Fn() -> bool) {
    within(Duration::from_secs(20), what, is_so);
}

fn within(patience: Duration, what: &str, is_so: impl Fn() -> bool) {
    let deadline = Instant::now() + patience;
    while !is_so() {
        if Instant::now() > deadline {
            picture("failed");
            panic!("{what}");
        }
        thread::sleep(Duration::from_millis(30));
    }
}

/// The app that the user works in: a window of one color over most of the screen.
mod work {
    use super::*;

    /// Blue, green and red.
    pub const COLOR: [u8; 3] = [0x90, 0x50, 0x30];
    pub static WINDOW: AtomicIsize = AtomicIsize::new(0);
    pub static CLICKS: AtomicUsize = AtomicUsize::new(0);
    pub static KEYS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "system" fn heard(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match message {
            WM_LBUTTONDOWN => {
                CLICKS.fetch_add(1, Ordering::SeqCst);
            }
            WM_KEYDOWN => {
                KEYS.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        }
        unsafe { DefWindowProcW(window, message, w, l) }
    }

    pub fn open() {
        if WINDOW.load(Ordering::SeqCst) != 0 {
            return go_there();
        }
        thread::spawn(|| unsafe {
            let name: Vec<u16> = "buddy-work\0".encode_utf16().collect();
            let class = WNDCLASSW {
                lpfnWndProc: Some(heard),
                lpszClassName: name.as_ptr(),
                hbrBackground: CreateSolidBrush(0x0090_5030),
                ..mem::zeroed()
            };
            RegisterClassW(&class);
            let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let style = WS_POPUP | WS_VISIBLE;
            let none = ptr::null_mut();
            let window = CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                style,
                0,
                0,
                width,
                height,
                none,
                none,
                none,
                ptr::null(),
            );
            SetForegroundWindow(window);
            WINDOW.store(window as isize, Ordering::SeqCst);
            let mut message = mem::zeroed();
            while GetMessageW(&mut message, none, 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        });
        until(
            "the window behind the pet does not come to the front",
            is_in_front,
        );
    }

    /// Clicks on the window where nothing covers it, as a user does who works in it. A terminal that has just been
    /// opened may come to the front after that, so it clicks again.
    pub fn go_there() {
        let (width, height) =
            unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let free = || {
            let edges = |y| [(3, y), (width - 4, y)];
            let mut places = (3..height).step_by(20).flat_map(edges);
            places.find(|place| at(*place) as isize == WINDOW.load(Ordering::SeqCst))
        };
        until("a click does not bring the window to the front", || {
            if let Some(place) = free() {
                // A press alone would be where the cursor is, such as on the pet.
                move_to(place);
                press(place);
                release(place);
                thread::sleep(Duration::from_millis(200));
            }
            is_in_front()
        });
    }

    pub fn is_in_front() -> bool {
        let window = WINDOW.load(Ordering::SeqCst);
        window != 0 && unsafe { GetForegroundWindow() } as isize == window
    }

    pub fn clicks() -> usize {
        CLICKS.load(Ordering::SeqCst)
    }

    pub fn keys() -> usize {
        KEYS.load(Ordering::SeqCst)
    }
}

fn send(input: INPUT) {
    assert_eq!(
        unsafe { SendInput(1, &input, mem::size_of::<INPUT>() as i32) },
        1
    );
    thread::sleep(Duration::from_millis(30));
}

fn mouse(flags: u32, x: i32, y: i32) {
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    // From 0 to 65535 across the screen.
    let whole = |at: i32, size: i32| (at * 65536 + 32768) / size;
    let mi = MOUSEINPUT {
        dx: whole(x, width),
        dy: whole(y, height),
        mouseData: 0,
        dwFlags: flags | MOUSEEVENTF_ABSOLUTE,
        time: 0,
        dwExtraInfo: 0,
    };
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    });
}

fn move_to((x, y): (i32, i32)) {
    mouse(MOUSEEVENTF_MOVE, x, y);
}

fn press((x, y): (i32, i32)) {
    mouse(MOUSEEVENTF_LEFTDOWN, x, y);
}

fn release((x, y): (i32, i32)) {
    mouse(MOUSEEVENTF_LEFTUP, x, y);
}

fn type_key(key: u16) {
    hold_key(key, 0);
    hold_key(key, KEYEVENTF_KEYUP);
}

fn hold_key(key: u16, flags: u32) {
    let ki = KEYBDINPUT {
        wVk: key,
        wScan: 0,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    });
}

/// Presses the default key for the next session, Ctrl+Alt+Shift+B, with one key after the other as a hand does.
fn press_shortcut() {
    let held = [VK_CONTROL, VK_MENU, VK_SHIFT];
    for key in held {
        hold_key(key, 0);
    }
    type_key(b'B'.into());
    for key in held {
        hold_key(key, KEYEVENTF_KEYUP);
    }
}

/// Turns the key on in the settings of the pet that starts with this data directory.
fn turn_shortcut_on(home: &Path) {
    let folder = home.join("desktop");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("settings.json"), r#"{"shortcut_on":true}"#).unwrap();
}

/// All windows at the top level, from front to back, with the process each belongs to.
fn windows() -> Vec<(HWND, u32)> {
    thread_local!(static FOUND: RefCell<Vec<(HWND, u32)>> = const { RefCell::new(Vec::new()) });
    unsafe extern "system" fn found(window: HWND, _: LPARAM) -> i32 {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(window, &mut process) };
        FOUND.with_borrow_mut(|all| all.push((window, process)));
        1
    }
    unsafe { EnumWindows(Some(found), 0) };
    FOUND.take()
}

fn is_visible(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) != 0 }
}

fn class(window: HWND) -> String {
    let mut name = [0_u16; 128];
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), 128) };
    String::from_utf16_lossy(&name[..length as usize])
}

/// Looks all the time for windows of consoles that were not there at the start, since one may show only for a moment.
struct Consoles {
    found: Arc<Mutex<Vec<(String, u32)>>>,
}

impl Consoles {
    fn watch() -> Self {
        let all = || {
            windows().into_iter().filter(|(window, _)| {
                let class = class(*window);
                is_visible(*window)
                    && ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"]
                        .contains(&class.as_str())
            })
        };
        let before: Vec<_> = all().map(|(window, _)| window as isize).collect();
        let found = Arc::new(Mutex::new(Vec::new()));
        let consoles = Self {
            found: Arc::clone(&found),
        };
        thread::spawn(move || {
            loop {
                for (window, process) in all() {
                    if !before.contains(&(window as isize)) {
                        found.lock().unwrap().push((class(window), process));
                    }
                }
                thread::sleep(Duration::from_millis(2));
            }
        });
        consoles
    }

    fn shown(&self) -> Vec<(String, u32)> {
        self.found.lock().unwrap().clone()
    }
}

/// Processes with their parents and names.
fn processes() -> Vec<(u32, u32, String)> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry = PROCESSENTRY32W {
            dwSize: mem::size_of::<PROCESSENTRY32W>() as u32,
            ..mem::zeroed()
        };
        let mut list = Vec::new();
        let mut is_there = Process32FirstW(all, &mut entry);
        while is_there != 0 {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap();
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
            list.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            is_there = Process32NextW(all, &mut entry);
        }
        list
    }
}

struct Pet {
    child: Child,
    window: HWND,
}

impl Drop for Pet {
    fn drop(&mut self) {
        let _ = self.child.kill();
        // The next one would otherwise find it and end.
        let _ = self.child.wait();
    }
}

impl Pet {
    fn start(pet: &Path, buddy: &Path, home: &Path) -> Self {
        let path = env::join_paths(
            [buddy.parent().unwrap().to_path_buf()]
                .into_iter()
                .chain(env::split_paths(&env::var_os("PATH").unwrap())),
        );
        let child = Command::new(pet)
            .env("BUDDY_HOME", home)
            .env("BUDDY_DESKTOP_HOME", home.join("desktop"))
            .env("PATH", path.unwrap())
            // Without a console to lend, as from the Explorer.
            .creation_flags(DETACHED_PROCESS)
            .spawn()
            .unwrap();
        let mut pet = Self {
            child,
            window: ptr::null_mut(),
        };
        let id = pet.child.id();
        let own = || {
            windows()
                .into_iter()
                .find(|(window, process)| *process == id && class(*window) == "Tauri Window")
        };
        until("the pet has no window", || own().is_some());
        pet.window = own().unwrap().0;
        // The first start of WebView2 on a new machine took 6 to 15 seconds in 16 runs, and the next ones half of one.
        let start = Instant::now();
        within(Duration::from_secs(120), "the pet does not show", || {
            pet.is_visible()
        });
        eprintln!("the pet shows after {:.1?}", start.elapsed());
        pet
    }

    fn is_visible(&self) -> bool {
        is_visible(self.window)
    }

    fn style(&self) -> u32 {
        unsafe { GetWindowLongPtrW(self.window, GWL_EXSTYLE) as u32 }
    }

    fn lets_through(&self) -> bool {
        self.style() & WS_EX_TRANSPARENT != 0
    }

    fn rect(&self) -> RECT {
        let mut rect = unsafe { mem::zeroed() };
        unsafe { GetWindowRect(self.window, &mut rect) };
        rect
    }

    /// The middle of the body: the pet stands in the middle of its window, with its feet near the lower edge.
    fn body(&self) -> (i32, i32) {
        let rect = self.rect();
        (i32::midpoint(rect.left, rect.right), rect.bottom - 34)
    }

    /// Where the feet are drawn: their lowest row, and its first pixel. Beside the pet, the window at work shows.
    fn feet(&self) -> Option<(i32, i32)> {
        let (rect, screen) = (self.rect(), Screen::look());
        let is_drawn = |x, y| screen.color(x, y) != work::COLOR;
        (rect.top..rect.bottom).rev().find_map(|y| {
            let x = (rect.left..rect.right).find(|x| is_drawn(*x, y))?;
            Some((x, y))
        })
    }

    /// Points at the pet until its bubble is open and the pet stands where it did. While the window grows for the
    /// bubble, the page may miss a click.
    fn point_at(&self) -> (i32, i32) {
        // It jumps once when a session starts to wait, as it does at the start.
        until("the pet does not come to rest", || {
            let feet = self.feet();
            thread::sleep(Duration::from_millis(400));
            feet.is_some() && self.feet() == feet
        });
        let (alone, body, feet) = (self.rect(), self.body(), self.feet());
        move_to(body);
        until("the pet does not take the mouse", || !self.lets_through());
        until("the bubble does not come", || self.rect().top < alone.top);
        until("the pet moves when its bubble opens", || {
            self.feet() == feet
        });
        body
    }

    /// A corner of the window where nothing is drawn.
    fn corner(&self) -> (i32, i32) {
        let rect = self.rect();
        (rect.left + 3, rect.bottom - 3)
    }
}

/// Which window a click at this place would go to, at the top level.
fn at(place: (i32, i32)) -> HWND {
    unsafe {
        GetAncestor(
            WindowFromPoint(POINT {
                x: place.0,
                y: place.1,
            }),
            GA_ROOT,
        )
    }
}

/// What the screen shows, from the bottom row to the top one, with four bytes per pixel.
struct Screen {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}

impl Screen {
    fn look() -> Self {
        unsafe {
            let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let screen = GetDC(ptr::null_mut());
            let copy = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            let old = SelectObject(copy, bitmap);
            BitBlt(
                copy,
                0,
                0,
                width,
                height,
                screen,
                0,
                0,
                SRCCOPY | CAPTUREBLT,
            );
            SelectObject(copy, old);
            let mut info: BITMAPINFO = mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: height,
                biPlanes: 1,
                biBitCount: 32,
                ..mem::zeroed()
            };
            let mut pixels = vec![0_u8; (width * height * 4) as usize];
            GetDIBits(
                copy,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            DeleteObject(bitmap);
            DeleteDC(copy);
            ReleaseDC(ptr::null_mut(), screen);
            Self {
                width,
                height,
                pixels,
            }
        }
    }

    /// Blue, green and red.
    fn color(&self, x: i32, y: i32) -> [u8; 3] {
        let at = (((self.height - 1 - y) * self.width + x) * 4) as usize;
        [self.pixels[at], self.pixels[at + 1], self.pixels[at + 2]]
    }
}

/// Keeps what the screen shows as a bitmap file.
fn picture(name: &str) {
    let Some(folder) = env::var_os("BUDDY_PICTURES") else {
        return;
    };
    let screen = Screen::look();
    let mut file = b"BM".to_vec();
    file.extend((54 + screen.pixels.len() as u32).to_le_bytes());
    file.extend([0; 4]);
    file.extend(54_u32.to_le_bytes());
    let header = [
        40,
        screen.width,
        screen.height,
        1 | (32 << 16),
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    for number in header {
        file.extend(number.to_le_bytes());
    }
    file.extend(screen.pixels);
    fs::create_dir_all(&folder).unwrap();
    fs::write(Path::new(&folder).join(format!("{name}.bmp")), file).unwrap();
}

/// A data directory with one session that waits.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let events = home.path().join("events");
    fs::create_dir(&events).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let device = "00000000-0000-4000-8000-00000000000a";
    fs::write(home.path().join("device-id"), device).unwrap();
    let line = format!(
        "{{\"v\":1,\"id\":\"00000000-0000-4000-8000-0000000000e1\",\"device\":\"{device}\",\"device_label\":\"desk\",\
         \"at\":{now},\"host\":\"claude\",\"session\":\"s1\",\"project\":\"web\",\"kind\":\"needs_you\"}}\n"
    );
    fs::write(events.join(format!("{device}.jsonl")), line).unwrap();
    home
}

fn log(home: &Path) -> String {
    fs::read_dir(home.join("events"))
        .unwrap()
        .flatten()
        .map(|entry| fs::read_to_string(entry.path()).unwrap_or_default())
        .collect()
}

/// The programs to try, and the desk for as long as that takes.
fn given() -> Option<(PathBuf, PathBuf, MutexGuard<'static, ()>)> {
    let given = |name| env::var_os(name).map(PathBuf::from);
    let (Some(pet), Some(buddy)) = (given("BUDDY_PET"), given("BUDDY_BIN")) else {
        eprintln!("BUDDY_PET and BUDDY_BIN are not both set, so the pet is not tried");
        return None;
    };
    let desk = DESK.lock().unwrap_or_else(PoisonError::into_inner);
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    Some((pet, buddy, desk))
}

#[test]
fn the_pet_lives_on_the_desktop_without_being_in_the_way() {
    let Some((pet, buddy, _desk)) = given() else {
        return;
    };
    let home = home();
    move_to((40, 40));
    work::open();
    let consoles = Consoles::watch();
    let pet = Pet::start(&pet, &buddy, home.path());
    picture("1-shows");

    // Above the window the user works in, which keeps the keyboard.
    assert!(work::is_in_front());
    let style = pet.style();
    assert!(
        style & WS_EX_TOPMOST != 0 && style & WS_EX_NOACTIVATE != 0,
        "{style:x}"
    );
    // No button in the taskbar, and not among the windows of Alt+Tab.
    let is_tool = |style| style & WS_EX_TOOLWINDOW != 0 && style & WS_EX_APPWINDOW == 0;
    assert!(is_tool(style), "{style:x}");

    // Where nothing is drawn, a click goes to the window behind.
    let clicks = work::clicks();
    until("the mouse goes nowhere", || pet.lets_through());
    assert_eq!(
        at(pet.corner()) as isize,
        work::WINDOW.load(Ordering::SeqCst)
    );
    move_to(pet.corner());
    thread::sleep(Duration::from_millis(400));
    assert!(pet.lets_through());
    press(pet.corner());
    release(pet.corner());
    until("the window behind does not hear the click", || {
        work::clicks() == clicks + 1
    });

    // Over the pet, the bubble opens above it, and the pet stays where it is.
    let alone = pet.rect();
    let body = pet.point_at();
    picture("2-bubble");
    assert_eq!(at(body), pet.window);

    // A click opens the bottle, and the window behind neither hears it nor loses the keyboard.
    press(body);
    release(body);
    until("the click opens nothing", || {
        log(home.path()).contains("\"opened\"")
    });
    thread::sleep(Duration::from_millis(300));
    picture("3-clicked");
    assert_eq!(work::clicks(), clicks + 1);
    assert!(
        work::is_in_front(),
        "{}",
        class(unsafe { GetForegroundWindow() })
    );
    let keys = work::keys();
    type_key(VK_F15);
    until("the keyboard goes elsewhere", || work::keys() == keys + 1);

    // A right click opens the menu, which closes again and gives the keyboard back.
    mouse(MOUSEEVENTF_RIGHTDOWN, body.0, body.1);
    mouse(MOUSEEVENTF_RIGHTUP, body.0, body.1);
    let is_open = || {
        windows()
            .into_iter()
            .any(|(window, _)| class(window) == "#32768" && is_visible(window))
    };
    until("the menu does not open", is_open);
    thread::sleep(Duration::from_millis(300));
    picture("4-menu");
    // As the cursor goes onto it, it leaves the pet, which then lets the mouse through.
    move_to((body.0 - 60, body.1 - 60));
    thread::sleep(Duration::from_millis(600));
    assert!(is_open());
    type_key(VK_ESCAPE);
    until("the menu does not close", || !is_open());
    until("the menu keeps the keyboard", work::is_in_front);

    // A drag moves it along, and it stays there.
    move_to((40, 40));
    until("the bubble does not go", || {
        pet.lets_through() && pet.rect().top == alone.top
    });
    let start = pet.body();
    move_to(start);
    until("the pet does not take the mouse again", || {
        !pet.lets_through()
    });
    press(start);
    for step in 1..=20 {
        move_to((start.0 - step * 15, start.1 - step * 10));
    }
    thread::sleep(Duration::from_millis(200));
    picture("5-dragged");
    let end = (start.0 - 300, start.1 - 200);
    release(end);
    move_to((40, 40));
    until("the drag does not end", || pet.lets_through());
    thread::sleep(Duration::from_millis(400));
    let now = pet.body();
    assert!(
        (now.0 - end.0).abs() <= 2 && (now.1 - end.1).abs() <= 2,
        "{now:?} {end:?}"
    );
    assert!(work::is_in_front());
    assert_eq!(work::clicks(), clicks + 1);
    assert!(home.path().join("desktop/position.json").is_file());

    // Held by its feet, the pet is left by the cursor before that has moved enough for a drag. If the bubble closed then,
    // the pet would jump up by the height of it once the drag begins.
    let (start, open) = (pet.point_at(), pet.rect().top);
    let feet = pet.feet().unwrap();
    move_to(feet);
    press(feet);
    move_to((feet.0, feet.1 + 3));
    thread::sleep(Duration::from_millis(400));
    picture("6-held");
    let held = pet.rect().top;
    for step in 1..=10 {
        move_to((feet.0 + step * 10, feet.1 - step * 6));
    }
    thread::sleep(Duration::from_millis(200));
    release((feet.0 + 100, feet.1 - 60));
    move_to((40, 40));
    until("the drag by the feet does not end", || pet.lets_through());
    thread::sleep(Duration::from_millis(400));
    let (now, end) = (pet.body(), (start.0 + 100, start.1 - 60));
    assert!(
        (now.0 - end.0).abs() <= 2 && (now.1 - end.1).abs() <= 2,
        "{now:?} {end:?}, the top of the window: {open} {held}"
    );

    // The switch.
    let turn = |word| {
        let mut command = Command::new(&buddy);
        let status = command
            .args(["desktop", word])
            .env("BUDDY_HOME", home.path())
            .status();
        assert!(status.unwrap().success());
    };
    turn("off");
    until("the pet stays although it is off", || !pet.is_visible());
    turn("on");
    until("the pet does not come back", || pet.is_visible());
    assert!(work::is_in_front());
    assert!(is_tool(pet.style()), "{:x}", pet.style());
    picture("7-back");

    // Nothing of this has shown a console, not even for a moment.
    let shown = consoles.shown();
    assert!(shown.is_empty(), "{shown:?}");

    // Killed, it leaves no `buddy frames`.
    let id = pet.child.id();
    let children: Vec<u32> = processes()
        .into_iter()
        .filter(|(_, parent, name)| *parent == id && name == "buddy.exe")
        .map(|(process, ..)| process)
        .collect();
    assert_eq!(children.len(), 1);
    drop(pet);
    until("buddy frames runs on", || {
        !processes()
            .iter()
            .any(|(process, _, name)| children.contains(process) && name == "buddy.exe")
    });
}

#[test]
fn the_key_opens_the_next_bottle_only_if_it_is_turned_on_and_free() {
    let Some((pet, buddy, _desk)) = given() else {
        return;
    };
    let is_opened = |home: &tempfile::TempDir| log(home.path()).contains("\"opened\"");
    move_to((40, 40));
    work::open();

    // Nobody turned it on, so it stays with the app in front.
    let quiet = home();
    let first = Pet::start(&pet, &buddy, quiet.path());
    press_shortcut();
    thread::sleep(Duration::from_secs(2));
    assert!(!is_opened(&quiet));
    let width = |pet: &Pet| pet.rect().right - pet.rect().left;
    let alone = width(&first);
    drop(first);

    // Another app has it. The pet says so, and does not take part in it.
    let taken = home();
    turn_shortcut_on(taken.path());
    let register = || unsafe {
        let held = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        RegisterHotKey(ptr::null_mut(), 1, held, u32::from(b'B')) != 0
    };
    assert!(register());
    let second = Pet::start(&pet, &buddy, taken.path());
    // The line is much wider than the pet.
    until("the pet does not say that the key is taken", || {
        width(&second) > alone + 60
    });
    picture("key-1-taken");
    press_shortcut();
    thread::sleep(Duration::from_secs(2));
    assert!(!is_opened(&taken));
    drop(second);
    assert!(unsafe { UnregisterHotKey(ptr::null_mut(), 1) } != 0);

    // Turned on, it opens the bottle, and the app in front stays there.
    let home = home();
    turn_shortcut_on(home.path());
    let third = Pet::start(&pet, &buddy, home.path());
    assert!(!register(), "the pet does not have the key");
    work::go_there();
    press_shortcut();
    until("the key opens nothing", || is_opened(&home));
    thread::sleep(Duration::from_millis(500));
    picture("key-2-pressed");
    assert!(work::is_in_front());
    drop(third);
    until("the key is not given back", register);
    unsafe { UnregisterHotKey(ptr::null_mut(), 1) };
}

fn trace(what: &str) {
    if let Some(file) = env::var_os("BUDDY_TRACE") {
        use std::io::Write;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        let mut file = fs::OpenOptions::new().append(true).create(true).open(file).unwrap();
        file.write_all(format!("{} test {what}\n", now % 10_000_000).as_bytes()).unwrap();
    }
}

fn title(window: HWND) -> String {
    let mut title = [0_u16; 512];
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), 512) };
    String::from_utf16_lossy(&title[..length as usize])
}

/// Sessions of stand-ins for an agent, each in a terminal of its own.
struct Sessions {
    folder: tempfile::TempDir,
    buddy: PathBuf,
    names: Vec<String>,
}

impl Drop for Sessions {
    fn drop(&mut self) {
        for session in &self.names {
            self.end(session);
        }
        // They look for that all the time, and the folder is gone after this.
        thread::sleep(Duration::from_secs(1));
    }
}

const SHELL: &str = "cmd /c";

impl Sessions {
    fn home(&self) -> PathBuf {
        self.folder.path().join("home")
    }

    /// Starts an agent with this title in what the first words say, and waits until its hook has run.
    fn open(&mut self, terminal: &str, session: &str, title: &str) {
        self.open_with(&format!("{terminal} node"), session, title);
    }

    /// The same with another Node.
    fn open_with(&mut self, terminal: &str, session: &str, title: &str) {
        let agent = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/agent.js");
        let mut words = terminal.split_whitespace();
        let mut command = Command::new(words.next().unwrap());
        command
            .args(words)
            .arg(agent)
            .args([self.folder.path(), &self.buddy])
            .arg(session)
            .args(title.split_whitespace())
            .creation_flags(DETACHED_PROCESS);
        let mut child = command.spawn().unwrap();
        thread::spawn(move || child.wait());
        let ready = self.folder.path().join(format!("{session}.ready"));
        within(Duration::from_secs(60), "the agent does not start", || {
            ready.exists()
        });
        let ready = fs::read_to_string(ready).unwrap();
        eprintln!("{session}: {ready}");
        self.names.push(session.into());
    }

    /// Ends an agent, and with it the tab or the window that it was started in.
    fn end(&self, session: &str) {
        let _ = fs::write(self.folder.path().join(format!("{session}.stop")), "");
    }

    /// What the keyboard has sent to this session.
    fn keys(&self, session: &str) -> usize {
        let keys = self.folder.path().join(format!("{session}.keys"));
        fs::read(keys).map_or(0, |keys| keys.len())
    }

    /// Whoever types now types into this session. The window may be in front a moment before its tab takes keys, and what
    /// is typed until then is lost, so this types until a key arrives.
    fn has_the_keyboard(&self, session: &str) {
        let before = self.keys(session);
        until(&format!("the keyboard does not go to {session}"), || {
            type_key(b'A'.into());
            let deadline = Instant::now() + Duration::from_millis(500);
            while self.keys(session) == before && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(30));
            }
            self.keys(session) > before
        });
    }

    fn run(&self, arguments: &[&str]) -> String {
        let mut command = Command::new(&self.buddy);
        command
            .args(arguments)
            .env("BUDDY_HOME", self.home())
            .creation_flags(DETACHED_PROCESS);
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Goes back to work and then to the session that comes next, as the pet does.
    fn jump(&self, after: &mut Option<String>) -> String {
        work::go_there();
        trace("jump");
        let mut arguments = vec!["open", "--raise"];
        if let Some(after) = after.as_deref() {
            arguments.extend(["--after", after]);
        }
        let start = Instant::now();
        let answer = self.run(&arguments);
        eprintln!("{:.1?} {}", start.elapsed(), answer.trim());
        let id = answer.split_once("\"id\":\"").unwrap().1;
        *after = Some(id[..36].into());
        answer
    }

    /// The session that comes next is this one, and the jump leads there.
    fn goes_to(&self, after: &mut Option<String>, session: &str) {
        let answer = self.jump(after);
        picture(&format!("jump-2-{session}"));
        assert!(answer.contains(&format!("· {session}")), "{answer}");
        let done = "\"jump\":\"done\",\"terminal\":\"console\",\"raised\":true";
        assert!(answer.contains(done), "{answer}");
        self.has_the_keyboard(session);
        until("a title keeps the mark", || !shows_a_mark());
    }
}

/// Whether the title of any window has characters without a width.
fn shows_a_mark() -> bool {
    let mut all = windows().into_iter();
    all.any(|(window, _)| title(window).contains(['\u{200b}', '\u{200c}']))
}

/// Makes a program with windows of its own, as Windows sees it, out of Node: the head of its file says so.
fn make_an_editor(path: &Path) {
    let node = Command::new("node")
        .args(["-p", "process.execPath"])
        .output()
        .unwrap();
    let node = String::from_utf8(node.stdout).unwrap();
    let mut program = fs::read(node.trim()).unwrap();
    let head = u32::from_le_bytes(program[0x3c..0x40].try_into().unwrap()) as usize;
    assert_eq!(program[head + 92], 3);
    program[head + 92] = 2;
    fs::write(path, program).unwrap();
}

/// The windows of Windows Terminal, from front to back.
fn terminals() -> Vec<HWND> {
    let all = windows().into_iter().map(|(window, _)| window);
    all.filter(|window| class(*window) == "CASCADIA_HOSTING_WINDOW_CLASS")
        .collect()
}

#[test]
fn a_jump_goes_to_the_tab_or_the_window_of_the_session() {
    let Some((pet, buddy, _desk)) = given() else {
        return;
    };
    move_to((40, 40));
    work::open();
    let mut sessions = Sessions {
        folder: tempfile::tempdir().unwrap(),
        buddy: buddy.clone(),
        names: Vec::new(),
    };
    let one = "wt -w buddy-one --pos 200,40 --size 60,10 new-tab";
    let two = "wt -w buddy-two --pos 240,80 --size 60,10 new-tab";
    // Two tabs with the same title in one window, one in a shell and one without, and the same in another window.
    sessions.open(&format!("{one} {SHELL}"), "first", "web");
    sessions.open(one, "second", "web");
    sessions.open(one, "busy", "web busy");
    sessions.open(two, "far", "web");
    // Its tab never shows what the session calls itself.
    let fixed = format!("{one} --title web --suppressApplicationTitle");
    sessions.open(&fixed, "fixed", "other");
    // With the output of this test, `conhost` would show no window. `start` does not hand it on.
    sessions.open("cmd /c start conhost", "plain", "web");
    picture("jump-1-sessions");
    let consoles = Consoles::watch();

    let mut last = None;
    sessions.goes_to(&mut last, "first");
    sessions.goes_to(&mut last, "second");
    sessions.goes_to(&mut last, "busy");
    let far = terminals()
        .into_iter()
        .find(|window| title(*window) == "web")
        .unwrap();
    unsafe { ShowWindow(far, SW_MINIMIZE) };
    sessions.goes_to(&mut last, "far");
    // Its window comes, and Buddy says that it does not know the tab.
    let answer = sessions.jump(&mut last);
    let failed = "\"jump\":\"failed\",\"terminal\":\"console\"";
    assert!(
        answer.contains("· fixed") && answer.contains(failed),
        "{answer}"
    );
    assert!(answer.contains("\"raised\":true"), "{answer}");
    let front = unsafe { GetForegroundWindow() };
    assert!(terminals().contains(&front) && front != far);
    sessions.goes_to(&mut last, "plain");
    // All wait on, so it goes round. A tab that is closed brings nothing to the front.
    sessions.end("first");
    thread::sleep(Duration::from_secs(1));
    let answer = sessions.jump(&mut last);
    assert!(
        answer.contains("· first") && answer.contains(failed),
        "{answer}"
    );
    assert!(answer.contains("\"raised\":false"), "{answer}");
    assert!(work::is_in_front());
    sessions.goes_to(&mut last, "second");
    sessions.goes_to(&mut last, "busy");

    // The pet and a terminal may both ask at once. Each finds the tab, and neither leaves its mark there.
    for _ in 0..3 {
        trace("two at once");
        work::go_there();
        let after = last.as_deref().unwrap();
        thread::scope(|scope| {
            let jump = || sessions.run(&["open", "--raise", "--after", after]);
            for jump in [scope.spawn(jump), scope.spawn(jump)] {
                let answer = jump.join().unwrap();
                assert!(answer.contains("· far"), "{answer}");
                assert!(answer.contains("\"jump\":\"done\""), "{answer}");
            }
        });
        until("two jumps at once leave a mark", || !shows_a_mark());
    }

    let shown = consoles.shown();
    assert!(shown.is_empty(), "{shown:?}");

    // Beside another session in the same tab, one without the focus cannot get it, and Buddy says so.
    sessions.open("wt -w buddy-two split-pane", "split", "web");
    let mut last_split = None;
    sessions.goes_to(&mut last_split, "split");
    let answer = sessions.jump(&mut last);
    assert!(
        answer.contains("· far") && answer.contains(failed),
        "{answer}"
    );
    assert_eq!(unsafe { GetForegroundWindow() }, far);

    // An editor that was started in a tab runs an agent of its own, which that tab does not show.
    let editor = sessions.folder.path().join("editor.exe");
    make_an_editor(&editor);
    let in_editor = format!("{one} cmd /c start /wait {}", editor.display());
    sessions.open_with(&in_editor, "inside", "web editor");
    let answer = sessions.jump(&mut last_split);
    assert!(answer.contains("· inside"), "{answer}");
    assert!(answer.contains("\"jump\":\"unknown\""), "{answer}");
    assert!(work::is_in_front());

    // A click on the pet does the same, to a tab that is not the one that shows.
    sessions.open(one, "clicked", "web");
    sessions.open(one, "later", "web");
    work::go_there();
    turn_shortcut_on(&sessions.home());
    let pet = Pet::start(&pet, &buddy, &sessions.home());
    let body = pet.point_at();
    press(body);
    release(body);
    until("the click brings no terminal", || {
        let front = unsafe { GetForegroundWindow() };
        terminals().contains(&front)
    });
    picture("jump-3-clicked");
    sessions.has_the_keyboard("clicked");

    // The key does it without the mouse, from another app.
    work::go_there();
    press_shortcut();
    until("the key brings no terminal", || {
        let front = unsafe { GetForegroundWindow() };
        terminals().contains(&front)
    });
    picture("jump-4-key");
    sessions.has_the_keyboard("later");
}

/// Not a test: counts how often a jump fails, one session at a time and with two jumps at once.
#[test]
fn stress() {
    let Some((_, buddy, _desk)) = given() else {
        return;
    };
    move_to((40, 40));
    work::open();
    let mut sessions = Sessions {
        folder: tempfile::tempdir().unwrap(),
        buddy: buddy.clone(),
        names: Vec::new(),
    };
    let one = "wt -w buddy-one --pos 200,40 --size 60,10 new-tab";
    let two = "wt -w buddy-two --pos 240,80 --size 60,10 new-tab";
    sessions.open(one, "quiet", "web");
    sessions.open(one, "busy", "web busy");
    sessions.open(two, "far", "web");
    let mut ids = std::collections::HashMap::new();
    let mut last = None;
    for _ in 0..3 {
        let answer = sessions.jump(&mut last);
        let name = ["quiet", "busy", "far"].into_iter().find(|name| answer.contains(&format!("· {name}"))).unwrap();
        ids.insert(name, last.clone().unwrap());
    }
    // The hidden command alone, which needs no window in front, one at a time and two at once.
    let panes = fs::read_to_string(sessions.home().join("panes.json")).unwrap();
    let field = |text: &str, name: &str| -> String {
        let rest = text.split_once(&format!("\"{name}\":")).unwrap().1;
        rest.trim_start().chars().take_while(char::is_ascii_digit).collect()
    };
    let pane = |name: &str| {
        let at = panes.find(&format!("\"session\":\"{name}\"")).or(panes.find(&format!("\"{name}\""))).unwrap();
        let from = panes[..at].rfind('{').unwrap();
        let one = &panes[from..];
        (field(one, "process"), field(one, "born"))
    };
    let (quiet, busy, far) = (pane("quiet"), pane("busy"), pane("far"));
    let find = |(process, born): &(String, String)| {
        let start = Instant::now();
        let answer = sessions.run(&["find-console", process, born, "--tab"]);
        (start.elapsed(), answer.contains("true"))
    };
    for variant in ["", "turn", "short", "", "turn", "short"] {
        unsafe { env::set_var("BUDDY_VARIANT", variant) };
        trace(&format!("variant {variant:?}"));
        for (what, one, two) in [("alone", &far, None), ("same", &far, Some(&far)), ("tabs", &quiet, Some(&busy)), ("quiet", &quiet, Some(&quiet))] {
            let end = Instant::now() + Duration::from_secs(20);
            let (mut all, mut slow, mut failed, mut longest) = (0, 0, 0, Duration::ZERO);
            while Instant::now() < end {
                let answers = thread::scope(|scope| {
                    let first = scope.spawn(|| find(one));
                    let second = two.map(|two| scope.spawn(|| find(two)));
                    let mut answers = vec![first.join().unwrap()];
                    answers.extend(second.map(|second| second.join().unwrap()));
                    answers
                });
                for (took, found) in answers {
                    all += 1;
                    slow += usize::from(took > Duration::from_millis(2500));
                    failed += usize::from(!found);
                    longest = longest.max(took);
                }
            }
            eprintln!("COUNT find {variant:?} {what}: {slow} slow and {failed} failed of {all}, longest {longest:.1?}");
        }
    }
    if env::var_os("BUDDY_ONLY_FIND").is_some() {
        return;
    }
    let end = Instant::now() + Duration::from_secs(60);
    let mut counts = std::collections::BTreeMap::<String, (u32, u32, Duration)>::new();
    let mut note = |what: &str, took: Duration, answer: &str| {
        let count = counts.entry(what.into()).or_default();
        count.0 += 1;
        if !answer.contains("\"jump\":\"done\"") {
            count.1 += 1;
            trace(&format!("FAILED {what}"));
        }
        count.2 = count.2.max(took);
    };
    let run = |id: &str| {
        let start = Instant::now();
        let answer = sessions.run(&["open", "--raise", "--id", id]);
        (start.elapsed(), answer)
    };
    while Instant::now() < end {
        for name in ["quiet", "busy", "far"] {
            work::go_there();
            trace(&format!("jump {name}"));
            let (took, answer) = run(&ids[name]);
            note(name, took, &answer);
            work::go_there();
            trace(&format!("two {name}"));
            thread::scope(|scope| {
                let both = [scope.spawn(|| run(&ids[name])), scope.spawn(|| run(&ids[name]))];
                for one in both {
                    let (took, answer) = one.join().unwrap();
                    note(&format!("{name} twice"), took, &answer);
                }
            });
        }
    }
    drop(note);
    for (what, (all, failed, longest)) in counts {
        eprintln!("COUNT {what}: {failed} of {all} failed, longest {longest:.1?}");
    }
}
