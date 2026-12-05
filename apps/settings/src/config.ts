import { Channel, invoke } from "@tauri-apps/api/core";

export type Language =
  | "auto"
  | "es"
  | "en"
  | "fr"
  | "zh"
  | "hi"
  | "ar"
  | "bn"
  | "pt"
  | "ru";
export type IslandStyle = "notch" | "bubble";
export type GenieSpeed = "normal" | "fast" | "faster";
export type MinimizeEffect = "genie" | "scale";
export type MascotCharacter =
  | "crab"
  | "cat"
  | "fox"
  | "capybara"
  | "mochi"
  | "girl"
  | "santa";
export type DockPosition = "left" | "bottom" | "right";
export type DockDensity = "compact" | "normal" | "spacious";
export type DockAutoHideSpeed = "smooth" | "normal" | "fast";
/** View of the existing two settings; saved atomically as a mutually exclusive pair. */
export type DockHidingMode = "visible" | "automatic" | "intelligent";
/** `auto` follows Windows' light or dark mode. */
export type Appearance =
  | "auto"
  | "light"
  | "dark"
  | "frosted"
  | "clear"
  | "liquidGlass";
export type HotCornerAction =
  | "none"
  | "missionControl"
  | "showDesktop"
  | "launchpad"
  | "controlCenter"
  | "notifications"
  | "lockScreen"
  | "displaySleep"
  | "screenSaver";
export interface HotCorners {
  enabled: boolean;
  topLeft: HotCornerAction;
  topRight: HotCornerAction;
  bottomLeft: HotCornerAction;
  bottomRight: HotCornerAction;
  /** How long the pointer rests in a corner before it acts. */
  delayMs: number;
}

export interface MonitorItems {
  cpu: boolean;
  memory: boolean;
  gpu: boolean;
  disk: boolean;
  network: boolean;
}
export type MonitorStyle = "text" | "graph" | "icons";

export interface WeatherLocation {
  latitudeE2: number;
  longitudeE2: number;
  updatedAt: number;
}
export interface LocatedWeather extends WeatherLocation {
  city?: WeatherCity | null;
}
export type WeatherLocationMode = "auto" | "city";
export type WeatherTemperatureUnit = "celsius" | "fahrenheit";
export interface WeatherCity { label: string; latitudeE2: number; longitudeE2: number; timezone?: string | null }

/** Mirrors `muelle_config::Config`. */
export interface Config {
  version: number;
  pinned: string[];
  recent: string[];
  autoHide: boolean;
  smartHide: boolean;
  iconSize: number;
  magnification: boolean;
  magnifiedSize: number;
  dockPosition: DockPosition;
  dockMonitor: string | null;
  dockEdgeGap: number;
  dockDensity: DockDensity;
  /** Space between icons, logical pixels; unset follows dockDensity. */
  iconSpacing?: number;
  /** Space between the icons and the dock's edge, logical pixels; unset follows dockDensity. */
  dockPadding?: number;
  dockAutoHideSpeed: DockAutoHideSpeed;
  showStart: boolean;
  showTrash: boolean;
  showDownloads: boolean;
  pinExplorer: boolean;
  genie: boolean;
  genieSpeed: GenieSpeed;
  /** The genie, or a plain scale into the dock, as macOS offers. */
  minimizeEffect?: MinimizeEffect;
  showMinimized: boolean;
  showOtherWorkspaces: boolean;
  jumpLists: boolean;
  menuBar: boolean;
  menuBarAutoHide: boolean;
  menuBarSmartHide?: boolean;
  aiUsage: boolean;
  menuBarMusic: boolean;
  menuBarIslandStyle: IslandStyle;
  /** A bell at the right end of the menu bar that opens the notification center. */
  menuBarNotifications: boolean;
  /** What the clock opens (an app, shortcut or URI); null for the notification center. */
  menuBarClockTarget: string | null;
  accessoryBattery: boolean;
  weather?: boolean;
  weatherTemperatureUnit?: WeatherTemperatureUnit;
  weatherLocation?: WeatherLocation | null;
  weatherAutoCity?: WeatherCity | null;
  weatherLocationMode?: WeatherLocationMode;
  weatherCity?: WeatherCity | null;
  menuBarSystemMonitor?: boolean;
  /** Which readings the system monitor shows; the GPU and disks are read only while shown. */
  menuBarMonitorItems?: MonitorItems;
  menuBarMonitorStyle?: MonitorStyle;
  /** The menu bar on every display, not only the primary one. */
  menuBarAllDisplays?: boolean;
  showIndicators: boolean;
  showRecents: boolean;
  bounceOnOpen: boolean;
  mascot: boolean;
  mascotCharacter?: MascotCharacter;
  mascotAlwaysVisible?: boolean;
  mascotBreakReminder?: boolean;
  checkUpdates: boolean;
  autoUpdate: boolean;
  language: Language;
  appearance: Appearance;
  /** The menu bar's own theme; null (or missing) gives it the dock's. */
  menuBarAppearance: Appearance | null;
  /** A wallpaper for light mode and one for dark, applied by the dock. */
  dynamicWallpaper?: DynamicWallpaper | null;
  /** The folder shown at the right of the dock, whose contents open as a menu. */
  shortcutsFolder: string | null;
  /** macOS proportions for everything Muelle draws; off is the previous look. */
  macosStyle?: boolean;
  /** The first dock button opens Launchpad instead of Start. */
  launchpad?: boolean;
  /** Apps hidden from Launchpad with a right-click, by id. */
  launchpadHidden?: string[];
  /** Ask before Empty Trash erases the Recycle Bin. */
  warnBeforeEmptyingTrash?: boolean;
  /** Free-form icons sit on a light rounded square, as on macOS. */
  iconPlates?: boolean;
  /** Alt+Tab shows the macOS app switcher instead of Windows' own. */
  appSwitcher?: boolean;
  quickLook?: boolean;
  /** Dots for the virtual desktops in the menu bar. */
  menuBarDesktops?: boolean;
  menuBarLogoMenu?: boolean;
  menuBarAppMenus?: boolean;
  /** Task View, Widgets and the hidden-icons arrow in the menu bar. */
  menuBarWindowsButtons?: boolean;
  /** Muelle's chevron for the notification icons Windows hides. */
  menuBarTrayOverflow?: boolean;
  /** Every notification icon shows in the menu bar, hidden ones too. */
  menuBarTrayShowAll?: boolean;
  /** Muelle's own panels instead of the Windows flyouts. */
  controlCenter?: boolean;
  clockCalendar?: boolean;
  hotCorners?: HotCorners;
  spotlight?: boolean;
  spotlightHotkey?: string;
}

export const HOT_CORNER_DELAY = { min: 0, max: 1000 } as const;
export const SPOTLIGHT_HOTKEYS = ["Alt+Space", "Ctrl+Space", "Ctrl+Alt+Space", "Win+Shift+Space"] as const;

export const ICON_SIZE = { min: 24, max: 96 } as const;
export const DOCK_EDGE_GAP = { min: 0, max: 32 } as const;
/** Icon spacing and dock padding, logical pixels (`DOCK_SPACING_MAX` in muelle-config). */
export const DOCK_SPACING = { min: 0, max: 24 } as const;
/** What each density preset sets the spacing and padding to (`DockDensity::spacing`). */
export const DENSITY_SPACING: Record<DockDensity, readonly [number, number]> = {
  compact: [8, 6],
  normal: [12, 9],
  spacious: [16, 12],
};
export const MAX_MAGNIFIED_SIZE = 160;

export const loadConfig = () => invoke<Config>("get_config");
/** A `.catch` handler for failures the window recovers from on its own:
 * nothing is shown, but the error is written to muelle.log. */
export const logError = (context: string) => (error: unknown) => {
  void invoke<void>("log_frontend_error", { context, message: String(error) }).catch(() => { });
};
export const takeSettingsTarget = () =>
  invoke<"weather" | null>("settings_target");
export const defaultConfig = () => invoke<Config>("default_config");
export const saveConfig = (patch: Partial<Config>, previewMascot = false) =>
  invoke<Config>("set_config", { patch, previewMascot });
export const getAutostart = () => invoke<boolean>("get_autostart");
/** Current Windows values for display only; never merge these into Config. */
export interface WindowsPreferences {
  animations: boolean;
  displays: {
    id: string;
    name: string;
    width: number;
    height: number;
    primary: boolean;
  }[];
}

let windowsPreferencesRequest: Promise<WindowsPreferences> | undefined;
/** Coalesce overlapping focus/StrictMode reads, but reread after returning from Windows Settings. */
export const loadWindowsPreferences = () =>
  windowsPreferencesRequest ??= invoke<WindowsPreferences>(
    "windows_preferences",
  )
    .finally(() => {
      windowsPreferencesRequest = undefined;
    });
export const openAnimationSettings = () =>
  invoke<void>("open_animation_settings");
export const setAutostart = (enabled: boolean) =>
  invoke<void>("set_autostart", { enabled });
/** The folder the user picks, or null if they cancel. */
export const pickFolder = (current: string | null) =>
  invoke<string | null>("pick_folder", { current });
/** An app or shortcut for the clock to open, or null if the user cancels. */
export const pickClockTarget = (
  current: string | null,
  apps: string,
  all: string,
) => invoke<string | null>("pick_clock_target", { current, apps, all });
export interface UpdateInfo {
  version: string;
  /** Release page with the notes, if the manifest has one. */
  notes: string | null;
}

/** Resolves to the newer version available, or null when up to date. */
export const checkUpdate = () => invoke<UpdateInfo | null>("check_update");
export const openReleaseNotes = (url: string) =>
  invoke<void>("open_release_notes", { url });
/** Fixed project URL, opened only when the user asks. */
export const openRepository = () => invoke<void>("open_repository");
export interface DockPerformance {
  running: boolean;
  memoryBytes: number;
  cpuPercent: number;
}
/** An app's notification icon, as Settings lists it. */
export interface TrayIcon {
  /** Windows' id, as text. */
  id: string;
  name: string;
  /** Shows in the menu bar (Windows' own "show on taskbar"). */
  shown: boolean;
  /** A PNG data URI. */
  icon: string | null;
}
/** The apps whose notification icons are there now. */
export const trayIcons = () => invoke<TrayIcon[]>("tray_icons");
export const setTrayShown = (id: string, shown: boolean) =>
  invoke<void>("set_tray_shown", { id, shown });
/** Measures the dock for a second. */
export const dockPerformance = () => invoke<DockPerformance>("dock_performance");
export const locateWeather = (language: string) =>
  invoke<LocatedWeather>("locate_weather", { language });
export const searchWeatherCities = (query: string, language: string) =>
  invoke<WeatherCity[]>("search_weather_cities", { query, language });
export const cancelWeatherLocation = () =>
  invoke<void>("cancel_weather_location");
export const openWeatherLocationSettings = () =>
  invoke<void>("open_weather_location_settings");
export const openWeatherAttribution = () =>
  invoke<void>("open_weather_attribution");
let wallpaperRequest: Promise<string | null> | undefined;
/** Share overlapping reads, but let a later focus retry a missing/changed image. */
export const loadWallpaperPreview = () => {
  if (!wallpaperRequest) {
    const request = invoke<string | null>("wallpaper_preview").catch(() => null)
      .finally(() => {
        if (wallpaperRequest === request) wallpaperRequest = undefined;
      });
    wallpaperRequest = request;
  }
  return wallpaperRequest;
};
let wallpaperSelectionRequest: Promise<number | null> | undefined;
/** Share overlapping reads from StrictMode or quick section navigation. */
export const loadWallpaperSelection = () => {
  if (wallpaperSelectionRequest) return wallpaperSelectionRequest;
  const request = invoke<number | null>("wallpaper_selection").finally(() => {
    if (wallpaperSelectionRequest === request) {
      wallpaperSelectionRequest = undefined;
    }
  });
  wallpaperSelectionRequest = request;
  return request;
};
export const applyWallpaper = async (id: number) => {
  await invoke<void>("apply_wallpaper", { id });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
};

export interface WallpaperSlideshow { enabled: boolean; intervalMinutes: number }
export interface WallpaperProgress { completed: number; total: number }
export const loadWallpaperSlideshow = () => invoke<WallpaperSlideshow>("wallpaper_slideshow");
export const setWallpaperSlideshow = async (enabled: boolean, intervalMinutes: number, onProgress?: (progress: WallpaperProgress) => void) => {
  const progress = new Channel<WallpaperProgress>();
  if (onProgress) progress.onmessage = onProgress;
  const state = await invoke<WallpaperSlideshow>("set_wallpaper_slideshow", { enabled, intervalMinutes, progress });
  wallpaperRequest = undefined;
  wallpaperSelectionRequest = undefined;
  return state;
};
export const installUpdate = () => invoke<void>("install_update");

/** The two pictures of a dynamic wallpaper: gallery ids and their files. */
export interface DynamicWallpaper { lightId: number; darkId: number; light: string; dark: string }

/** Saves a gallery picture where Windows can always read it; returns its path. */
export const prepareWallpaper = (id: number) => invoke<string>("prepare_wallpaper", { id });
