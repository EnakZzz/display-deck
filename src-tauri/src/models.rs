use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn left(&self) -> i32 {
        self.x
    }
    pub fn top(&self) -> i32 {
        self.y
    }
    pub fn right(&self) -> i32 {
        self.x + self.width
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.left() && px < self.right() && py >= self.top() && py < self.bottom()
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorGamutInfo {
    pub srgb_coverage: f64,
    pub dci_p3_coverage: f64,
    pub adobe_rgb_coverage: f64,
    pub rec2020_coverage: f64,
    pub srgb_volume: f64,
    pub red_xy: [f64; 2],
    pub green_xy: [f64; 2],
    pub blue_xy: [f64; 2],
    pub white_xy: [f64; 2],
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AudioCapability {
    pub supported: bool,
    pub edid_basic_audio: bool,
    pub endpoint_name: Option<String>,
    pub endpoint_id: Option<String>,
    pub is_active: bool,
    pub is_default: bool,
    pub volume_percent: Option<u32>,
    pub muted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BrightnessCapability {
    pub supported: bool,
    pub method: String,
    pub current: Option<u32>,
    pub min: u32,
    pub max: u32,
    pub contrast_supported: bool,
    pub contrast_current: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TouchCapability {
    pub supported: bool,
    pub max_contacts: u32,
    pub pen_supported: bool,
    pub device_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct DisplayModeOption {
    pub width: u32,
    pub height: u32,
    pub refresh_rates: Vec<u32>,
    pub is_native: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcpEnumOption {
    pub value: u32,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DdcExtras {
    pub available: bool,
    pub model: Option<String>,
    pub raw_caps: Option<String>,
    pub input_source_current: Option<u32>,
    pub input_source_options: Vec<VcpEnumOption>,
    pub color_temp_current: Option<u32>,
    pub color_temp_options: Vec<VcpEnumOption>,
    pub sharpness_current: Option<u32>,
    pub sharpness_max: u32,
    pub volume_current: Option<u32>,
    pub volume_max: u32,
    pub power_mode_current: Option<u32>,
    pub power_mode_options: Vec<VcpEnumOption>,
    pub osd_button_control: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EhomeweiOsdState {
    pub rotation180: u8,
    pub sight: u8,
    pub dcr: u8,
    pub reset: u8,
    pub port: u8,
    pub auto_port: u8,
    pub mute: u8,
    pub display_mode: u8,
    pub volume: u8,
    pub brightness: u8,
    pub contrast: u8,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub color_mode: u8,
    pub hue: u8,
    pub saturation: u8,
    pub language: u8,
    pub hdr_switch: u8,
    pub hdr_status: u8,
    pub music: u8,
    pub eyeshield: u8,
    pub text: u8,
    pub aspect_ratio: u8,
    pub free_sync: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct EhomeweiStatus {
    pub platform_supported: bool,
    pub connected: bool,
    pub magic: Option<String>,
    pub model: Option<String>,
    pub device_type: Option<Vec<u8>>,
    pub error: Option<String>,
    pub state: Option<EhomeweiOsdState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkBandwidthInfo {
    pub interface_version: String,
    pub max_gbps: f64,
    pub required_gbps: f64,
    pub utilization_percent: f64,
    pub near_limit: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuPortInfo {
    pub connector_type: String,
    pub active: bool,
    pub target_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAdapterInfo {
    pub name: String,
    pub driver_version: Option<String>,
    pub is_virtual: bool,
    pub ports: Vec<GpuPortInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbLinkIssue {
    pub name: String,
    pub instance_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HostHardwareInfo {
    pub motherboard: Option<String>,
    pub cpu: Option<String>,
    pub has_dp_alt_type_c: bool,
    pub type_c_note: String,
    pub gpus: Vec<GpuAdapterInfo>,
    pub ehomewei_hid_present: bool,
    pub ehomewei_touch_present: bool,
    pub usb_issues: Vec<UsbLinkIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayInfo {
    pub id: String,
    pub os_handle_id: String,
    pub index: u32,
    pub name: String,
    pub manufacturer: String,
    pub manufacturer_code: String,
    pub product_code: String,
    pub serial_number: Option<String>,
    pub manufacture_year: Option<u16>,
    pub manufacture_week: Option<u8>,
    pub is_primary: bool,
    pub is_builtin: bool,
    pub connection_type: String,

    pub bounds: Rect,
    pub work_area: Rect,
    pub physical_width: u32,
    pub physical_height: u32,
    pub scale_percent: u32,
    pub refresh_rate_hz: f64,
    pub aspect_ratio: String,
    pub orientation: String,

    pub physical_width_mm: Option<u32>,
    pub physical_height_mm: Option<u32>,
    pub diagonal_inches: Option<f64>,
    pub ppi: Option<f64>,

    pub bits_per_channel: Option<u32>,
    pub color_encoding: Option<String>,
    pub hdr_supported: bool,
    pub hdr_enabled: bool,
    pub wcg_supported: bool,
    pub wcg_enabled: bool,
    pub sdr_white_level_nits: Option<u32>,
    pub gamut: Option<ColorGamutInfo>,
    pub icc_profile: Option<String>,

    pub audio: AudioCapability,
    pub brightness: BrightnessCapability,
    pub touch: TouchCapability,
    pub current_wallpaper: Option<String>,
    #[serde(default)]
    pub ddc: DdcExtras,

    pub available_modes: Vec<DisplayModeOption>,
    pub available_scales: Vec<u32>,
    pub recommended_scale_percent: Option<u32>,
    #[serde(default)]
    pub link_bandwidth: Option<LinkBandwidthInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperEngineItem {
    pub id: String,
    pub title: String,
    pub wallpaper_type: String,
    pub source: String,
    pub project_json_path: String,
    pub preview_path: Option<String>,
    pub folder_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperEngineStatus {
    pub installed: bool,
    pub running: bool,
    pub exe_path: Option<String>,
    pub wallpapers: Vec<WallpaperEngineItem>,
    /// 1-based display index (matching DisplayInfo.index) -> active Wallpaper Engine item id
    pub active_by_display_index: HashMap<u32, String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum WallpaperFit {
    Fill,
    Fit,
    Stretch,
    Tile,
    Center,
    Span,
}

impl Default for WallpaperFit {
    fn default() -> Self {
        Self::Fill
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum UnlockModifier {
    Ctrl,
    Alt,
    Shift,
    Meta,
    CtrlShift,
    AltShift,
}

impl Default for UnlockModifier {
    fn default() -> Self {
        Self::Ctrl
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarrierConfig {
    pub enabled: bool,
    pub groups: HashMap<String, u32>,
    pub unlock_modifier: UnlockModifier,
    pub toggle_shortcut: String,
    pub warp_shortcuts: HashMap<String, String>,
}

impl Default for BarrierConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            groups: HashMap::new(),
            unlock_modifier: UnlockModifier::Ctrl,
            toggle_shortcut: "Ctrl+Alt+B".to_string(),
            warp_shortcuts: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BarrierStatus {
    pub enabled: bool,
    pub active_display_id: Option<String>,
    pub active_group: Option<u32>,
    pub unlock_held: bool,
    pub blocked_count: u64,
    pub accessibility_granted: bool,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ScreensaverMode {
    Off,
    Blackout,
    Clock,
    Image,
    Slideshow,
    Ambient,
    Scr,
}

impl Default for ScreensaverMode {
    fn default() -> Self {
        Self::Clock
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayScreensaverConfig {
    pub mode: ScreensaverMode,
    pub image_path: Option<String>,
    pub folder_path: Option<String>,
    pub slideshow_interval_sec: u32,
    pub fit_mode: String,
    pub clock_show_seconds: bool,
    pub clock_show_date: bool,
    pub ambient_theme: String,
    pub scr_path: Option<String>,
    pub enabled_on_idle: bool,
}

impl Default for DisplayScreensaverConfig {
    fn default() -> Self {
        Self {
            mode: ScreensaverMode::Clock,
            image_path: None,
            folder_path: None,
            slideshow_interval_sec: 15,
            fit_mode: "cover".to_string(),
            clock_show_seconds: true,
            clock_show_date: true,
            ambient_theme: "aurora".to_string(),
            scr_path: None,
            enabled_on_idle: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreensaverGlobalConfig {
    pub idle_enabled: bool,
    pub idle_timeout_minutes: u32,
    pub wake_on_mouse_move: bool,
    pub per_display: HashMap<String, DisplayScreensaverConfig>,
}

impl Default for ScreensaverGlobalConfig {
    fn default() -> Self {
        Self {
            idle_enabled: false,
            idle_timeout_minutes: 5,
            wake_on_mouse_move: true,
            per_display: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum TaskbarPosition {
    Bottom,
    Top,
    Left,
    Right,
}

impl Default for TaskbarPosition {
    fn default() -> Self {
        Self::Bottom
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum MultiMonitorTaskbarAppMode {
    All,
    MainAndOpen,
    OpenOnly,
}

impl Default for MultiMonitorTaskbarAppMode {
    fn default() -> Self {
        Self::All
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum PerMonitorTaskbarVisibility {
    FollowSystem,
    AlwaysVisible,
    AutoHide,
    Hidden,
}

impl Default for PerMonitorTaskbarVisibility {
    fn default() -> Self {
        Self::FollowSystem
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerMonitorTaskbarConfig {
    pub visibility: PerMonitorTaskbarVisibility,
    pub position: TaskbarPosition,
}

impl Default for PerMonitorTaskbarConfig {
    fn default() -> Self {
        Self {
            visibility: PerMonitorTaskbarVisibility::FollowSystem,
            position: TaskbarPosition::Bottom,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarSystemState {
    pub position: TaskbarPosition,
    pub auto_hide: bool,
    pub show_on_all_displays: bool,
    pub multi_monitor_app_mode: MultiMonitorTaskbarAppMode,
    pub share_any_window: bool,
    pub align_center: bool,
    pub per_display_positions: HashMap<String, TaskbarPosition>,
}

impl Default for TaskbarSystemState {
    fn default() -> Self {
        Self {
            position: TaskbarPosition::Bottom,
            auto_hide: false,
            show_on_all_displays: true,
            multi_monitor_app_mode: MultiMonitorTaskbarAppMode::All,
            share_any_window: true,
            align_center: true,
            per_display_positions: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarAppConfig {
    pub per_display: HashMap<String, PerMonitorTaskbarConfig>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum WindowPlacementMode {
    KeepSizeCentered,
    Maximize,
    KeepRelative,
}

impl Default for WindowPlacementMode {
    fn default() -> Self {
        Self::KeepSizeCentered
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppWindowRule {
    pub id: String,
    pub enabled: bool,
    pub app_name: String,
    pub match_process: String,
    pub match_path: Option<String>,
    pub target_display_id: String,
    pub placement: WindowPlacementMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppRoutingConfig {
    pub enabled: bool,
    pub rules: Vec<AppWindowRule>,
}

impl Default for AppRoutingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningAppInfo {
    pub process_name: String,
    pub exe_path: String,
    pub window_title: String,
    pub current_display_id: Option<String>,
    pub window_count: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum SplitZone {
    Left,
    Right,
    Top,
    Bottom,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockAppItem {
    pub hwnd: isize,
    pub process_name: String,
    pub title: String,
    pub exe_path: String,
    pub icon_data_url: Option<String>,
    pub is_minimized: bool,
    pub on_target_display: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GestureConfig {
    pub enabled: bool,
    pub target_display_id: Option<String>,
    pub left_swipe_dock: bool,
    pub bottom_swipe_desktop: bool,
    pub top_swipe_screensaver: bool,
    pub edge_zone_px: i32,
    pub swipe_distance_px: i32,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            target_display_id: None,
            left_swipe_dock: true,
            bottom_swipe_desktop: true,
            top_swipe_screensaver: true,
            edge_zone_px: 96,
            swipe_distance_px: 90,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub barrier: BarrierConfig,
    pub screensaver: ScreensaverGlobalConfig,
    pub wallpaper_fit: WallpaperFit,
    #[serde(default)]
    pub taskbar: TaskbarAppConfig,
    #[serde(default)]
    pub app_routing: AppRoutingConfig,
    #[serde(default)]
    pub gesture: GestureConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            barrier: BarrierConfig::default(),
            screensaver: ScreensaverGlobalConfig::default(),
            wallpaper_fit: WallpaperFit::Fill,
            taskbar: TaskbarAppConfig::default(),
            app_routing: AppRoutingConfig::default(),
            gesture: GestureConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrFileInfo {
    pub name: String,
    pub path: String,
}

pub fn compute_aspect_ratio(w: u32, h: u32) -> String {
    if w == 0 || h == 0 {
        return "Unknown".to_string();
    }
    let ratio = w as f64 / h as f64;
    let known: &[(&str, f64)] = &[
        ("16:9", 16.0 / 9.0),
        ("16:10", 16.0 / 10.0),
        ("21:9", 21.0 / 9.0),
        ("32:9", 32.0 / 9.0),
        ("32:10", 32.0 / 10.0),
        ("3:2", 3.0 / 2.0),
        ("4:3", 4.0 / 3.0),
        ("5:4", 5.0 / 4.0),
        ("9:16", 9.0 / 16.0),
        ("10:16", 10.0 / 16.0),
        ("2:3", 2.0 / 3.0),
        ("3:4", 3.0 / 4.0),
        ("1:1", 1.0),
    ];
    for (label, target) in known {
        if (ratio - target).abs() / target < 0.018 {
            return (*label).to_string();
        }
    }
    let g = gcd(w, h);
    let rw = w / g;
    let rh = h / g;
    if rw <= 40 && rh <= 40 {
        format!("{}:{}", rw, rh)
    } else {
        format!("{:.2}:1", ratio)
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}
