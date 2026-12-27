//! The pet on a real desktop of Windows: its window, the mouse and the keyboard. It moves the mouse of whoever is
//! there, and starts the pet with a data directory of its own, so it runs only if `BUDDY_PET` names a built pet and
//! `BUDDY_BIN` a built `buddy`, as in the workflow. Without them it passes and says so. Its settings are of its own
//! too. A pet that runs already has to be closed first, or it takes the place of this one.
//!
//! Windows makes up the mouse here with `SendInput`, which reaches windows as a real one does. There is one screen,
//! and nobody sees whether it looks right: for that, pictures of the screen go to the folder `BUDDY_PICTURES`.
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
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const DETACHED_PROCESS: u32 = 0x0000_0008;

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
    for flags in [0, KEYEVENTF_KEYUP] {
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

/// One test, since there is one mouse.
#[test]
fn the_pet_lives_on_the_desktop_without_being_in_the_way() {
    let given = |name| env::var_os(name).map(PathBuf::from);
    let (Some(pet), Some(buddy)) = (given("BUDDY_PET"), given("BUDDY_BIN")) else {
        eprintln!("BUDDY_PET and BUDDY_BIN are not both set, so the pet is not tried");
        return;
    };
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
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
    let (alone, body, feet) = (pet.rect(), pet.body(), pet.feet());
    assert!(feet.is_some());
    move_to(body);
    until("the pet does not take the mouse", || !pet.lets_through());
    until("the bubble does not come", || pet.rect().top < alone.top);
    until("the pet moves when its bubble opens", || pet.feet() == feet);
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
    picture("6-back");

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
