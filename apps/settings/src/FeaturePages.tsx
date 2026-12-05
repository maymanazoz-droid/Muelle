import {
  type Config,
  type HotCornerAction,
  type HotCorners,
  HOT_CORNER_DELAY,
  SPOTLIGHT_HOTKEYS,
  type TrayIcon,
  setTrayShown,
  trayIcons,
} from "./config";
import { useEffect, useState } from "react";
import {
  dockPerformance,
  type DockPerformance,
  type DynamicWallpaper,
  type MonitorItems,
  type MonitorStyle,
  prepareWallpaper,
} from "./config";
import { WALLPAPERS } from "./wallpaper-catalog";
import { Card, Row, Segmented, Select, Slider, SubRow, Toggle } from "./controls";
import type { Texts } from "./i18n";

/** The values muelle-config uses when a field is missing from config.json. */
export const MACOS_DEFAULTS = {
  macosStyle: true,
  launchpad: true,
  iconPlates: true,
  appSwitcher: false,
  quickLook: false,
  menuBarDesktops: true,
  menuBarLogoMenu: true,
  menuBarAppMenus: true,
  menuBarWindowsButtons: false,
  menuBarTrayOverflow: true,
  menuBarTrayShowAll: false,
  controlCenter: true,
  clockCalendar: true,
  spotlight: true,
  spotlightHotkey: "Alt+Space",
} as const;

export const DEFAULT_HOT_CORNERS: HotCorners = {
  enabled: true,
  topLeft: "none",
  topRight: "none",
  bottomLeft: "missionControl",
  bottomRight: "showDesktop",
  delayMs: 250,
};

const CORNER_ACTIONS: readonly HotCornerAction[] = [
  "none",
  "missionControl",
  "showDesktop",
  "launchpad",
  "controlCenter",
  "notifications",
  "lockScreen",
  "displaySleep",
  "screenSaver",
];

type CornerKey = "topLeft" | "topRight" | "bottomLeft" | "bottomRight";

export function cornerActionLabel(t: Texts, action: HotCornerAction): string {
  switch (action) {
    case "none":
      return t.cornerNone;
    case "missionControl":
      return t.cornerMissionControl;
    case "showDesktop":
      return t.cornerShowDesktop;
    case "launchpad":
      return t.cornerLaunchpad;
    case "controlCenter":
      return t.cornerControlCenter;
    case "notifications":
      return t.cornerNotifications;
    case "lockScreen":
      return t.cornerLockScreen;
    case "displaySleep":
      return t.cornerDisplaySleep;
    case "screenSaver":
      return t.cornerScreenSaver;
  }
}

function cornerLabel(t: Texts, corner: CornerKey): string {
  switch (corner) {
    case "topLeft":
      return t.cornerTopLeft;
    case "topRight":
      return t.cornerTopRight;
    case "bottomLeft":
      return t.cornerBottomLeft;
    case "bottomRight":
      return t.cornerBottomRight;
  }
}

interface PageProps {
  config: Config;
  texts: Texts;
  onChange: (patch: Partial<Config>) => void;
}

type Flag = Exclude<keyof typeof MACOS_DEFAULTS, "spotlightHotkey">;
const flag = (config: Config, key: Flag): boolean => config[key] ?? MACOS_DEFAULTS[key];

/** A switch for one of the boolean macOS fields. */
function FlagRow({ config, onChange, field, label, hint }: Omit<PageProps, "texts"> & {
  field: Flag; label: string; hint: string;
}) {
  return (
    <Row label={label} hint={hint}>
      <Toggle label={label} checked={flag(config, field)} onChange={(checked) => onChange({ [field]: checked })} />
    </Row>
  );
}

/** macOS proportions, on the Appearance page. */
export function MacosStyleRow({ config, texts: t, onChange }: PageProps) {
  return (
    <>
      <FlagRow config={config} onChange={onChange} field="macosStyle" label={t.macosStyle} hint={t.macosStyleHint} />
      <FlagRow config={config} onChange={onChange} field="iconPlates" label={t.iconPlates} hint={t.iconPlatesHint} />
    </>
  );
}

/** The macOS menu bar's own switches, on the Menu bar page. */
export function MenuBarMacosRows({ config, texts: t, onChange }: PageProps) {
  return (
    <>
      <FlagRow config={config} onChange={onChange} field="menuBarLogoMenu" label={t.logoMenu} hint={t.logoMenuHint} />
      <FlagRow config={config} onChange={onChange} field="menuBarAppMenus" label={t.appMenus} hint={t.appMenusHint} />
      <FlagRow config={config} onChange={onChange} field="menuBarWindowsButtons" label={t.windowsButtons} hint={t.windowsButtonsHint} />
    </>
  );
}

/** The menu bar's notification icons: the chevron, "show all", and one
 * switch per app that is there now, which moves its icon between the menu
 * bar and the overflow at once (Windows' own "show on taskbar"). */
export function TrayIconsCard({ config, texts: t, onChange }: PageProps) {
  const [icons, setIcons] = useState<TrayIcon[] | null>(null);
  useEffect(() => {
    let current = true;
    trayIcons().then((found) => { if (current) setIcons(found); }).catch(() => { if (current) setIcons([]); });
    return () => { current = false; };
  }, []);
  const showAll = flag(config, "menuBarTrayShowAll");
  const toggle = (id: string, shown: boolean) => {
    setIcons((list) => list?.map((icon) => (icon.id === id ? { ...icon, shown } : icon)) ?? null);
    setTrayShown(id, shown).catch(() =>
      setIcons((list) => list?.map((icon) => (icon.id === id ? { ...icon, shown: !shown } : icon)) ?? null));
  };
  return (
    <Card title={t.trayIcons}>
      <FlagRow config={config} onChange={onChange} field="menuBarTrayOverflow" label={t.trayOverflow} hint={t.trayOverflowHint} />
      <FlagRow config={config} onChange={onChange} field="menuBarTrayShowAll" label={t.trayShowAll} hint={t.trayShowAllHint} />
      {icons === null ? null : icons.length === 0 ? (
        <p className="card-note row-hint">{t.trayIconsNone}</p>
      ) : (
        icons.map((icon) => (
          <Row
            key={icon.id}
            icon={icon.icon ? <img className="tray-icon" src={icon.icon} alt="" width={16} height={16} /> : undefined}
            label={icon.name}
          >
            <Toggle
              label={`${t.trayShowInMenuBar}: ${icon.name}`}
              checked={showAll || icon.shown}
              disabled={showAll}
              onChange={(shown) => toggle(icon.id, shown)}
            />
          </Row>
        ))
      )}
    </Card>
  );
}

/** A readable name for a hidden app's id: a shortcut's file name, or a Store app's package name. */
export function hiddenAppName(id: string): string {
  const last = id.split(/[\\/]/).pop() ?? id;
  const file = last.replace(/\.(lnk|exe|url)$/i, "");
  const store = file.match(/^([^_!]+)_[^!]*!/);
  const name = store ? store[1].split(".").pop() ?? store[1] : file;
  return name || id;
}

export function LaunchpadPage({ config, texts: t, onChange }: PageProps) {
  const hidden = config.launchpadHidden ?? [];
  return (
    <>
      <Card>
        <FlagRow config={config} onChange={onChange} field="launchpad" label={t.launchpad} hint={t.launchpadHint} />
      </Card>
      <Card title={t.launchpadHiddenTitle}>
        {hidden.length === 0 ? (
          <p className="card-note row-hint">{t.launchpadHiddenNone}</p>
        ) : (
          hidden.map((id) => (
            <Row key={id} label={hiddenAppName(id)} hint={id}>
              <button
                type="button"
                className="push"
                onClick={() => onChange({ launchpadHidden: hidden.filter((other) => other !== id) })}
              >
                {t.launchpadUnhide}
              </button>
            </Row>
          ))
        )}
      </Card>
    </>
  );
}

function SpotlightShortcut({ config, texts: t, onChange }: PageProps) {
  const hotkey = config.spotlightHotkey || MACOS_DEFAULTS.spotlightHotkey;
  const hotkeys: readonly string[] = SPOTLIGHT_HOTKEYS.includes(hotkey as (typeof SPOTLIGHT_HOTKEYS)[number])
    ? SPOTLIGHT_HOTKEYS
    : [hotkey, ...SPOTLIGHT_HOTKEYS];
  return (
    <Select<string>
      label={t.spotlightShortcut}
      value={hotkey}
      options={hotkeys.map((option) => ({ value: option, label: option }))}
      onChange={(spotlightHotkey) => onChange({ spotlightHotkey })}
    />
  );
}

export function SpotlightPage(props: PageProps) {
  const { config, texts: t, onChange } = props;
  return (
    <Card>
      <FlagRow config={config} onChange={onChange} field="spotlight" label={t.spotlight} hint={t.spotlightHint} />
      <SubRow label={t.spotlightShortcut} open={flag(config, "spotlight")}>
        <SpotlightShortcut {...props} />
      </SubRow>
    </Card>
  );
}

/** Light and dark pictures that follow Windows' mode, as macOS' automatic desktop pictures do. */
export function DynamicWallpaperCard({ config, texts: t, onChange }: PageProps) {
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  const current = config.dynamicWallpaper ?? null;
  const choose = (lightId: number, darkId: number) => {
    setBusy(true);
    setFailed(false);
    Promise.all([prepareWallpaper(lightId), prepareWallpaper(darkId)])
      .then(([light, dark]) => onChange({ dynamicWallpaper: { lightId, darkId, light, dark } satisfies DynamicWallpaper }))
      .catch(() => setFailed(true))
      .finally(() => setBusy(false));
  };
  const options = WALLPAPERS.map(({ id }) => ({ value: String(id), label: t.wallpaperNames[id - 1] ?? String(id) }));
  return (
    <Card>
      <Row label={t.dynamicWallpaper} hint={failed ? t.wallpaperApplyError : t.dynamicWallpaperHint}>
        <Toggle
          label={t.dynamicWallpaper}
          checked={current !== null}
          disabled={busy}
          onChange={(on) => (on ? choose(1, WALLPAPERS.length > 1 ? 2 : 1) : onChange({ dynamicWallpaper: null }))}
        />
      </Row>
      <SubRow label={t.dynamicWallpaperLight} open={current !== null}>
        <Select<string>
          label={t.dynamicWallpaperLight}
          value={String(current?.lightId ?? 1)}
          disabled={busy}
          options={options}
          onChange={(id) => choose(Number(id), current?.darkId ?? 1)}
        />
      </SubRow>
      <SubRow label={t.dynamicWallpaperDark} open={current !== null}>
        <Select<string>
          label={t.dynamicWallpaperDark}
          value={String(current?.darkId ?? 1)}
          disabled={busy}
          options={options}
          onChange={(id) => choose(current?.lightId ?? 1, Number(id))}
        />
      </SubRow>
    </Card>
  );
}

export function DesktopsPage({ config, texts: t, onChange }: PageProps) {
  return (
    <Card>
      <FlagRow config={config} onChange={onChange} field="menuBarDesktops" label={t.menuBarDesktops} hint={t.menuBarDesktopsHint} />
    </Card>
  );
}

export function QuickLookPage({ config, texts: t, onChange }: PageProps) {
  return (
    <Card>
      <FlagRow config={config} onChange={onChange} field="quickLook" label={t.quickLook} hint={t.quickLookHint} />
    </Card>
  );
}

export function ControlCenterPage({ config, texts: t, onChange }: PageProps) {
  return (
    <Card>
      <FlagRow config={config} onChange={onChange} field="controlCenter" label={t.controlCenter} hint={t.controlCenterHint} />
      <FlagRow config={config} onChange={onChange} field="clockCalendar" label={t.clockCalendar} hint={t.clockCalendarHint} />
    </Card>
  );
}

/** A display with a menu at each corner, as macOS draws its Hot Corners sheet. */
export function HotCornersPage({ config, texts: t, onChange }: PageProps) {
  const corners: HotCorners = { ...DEFAULT_HOT_CORNERS, ...config.hotCorners };
  const setCorners = (patch: Partial<HotCorners>) => onChange({ hotCorners: { ...corners, ...patch } });
  const picker = (corner: CornerKey) => (
    <Select<HotCornerAction>
      label={cornerLabel(t, corner)}
      value={corners[corner]}
      disabled={!corners.enabled}
      options={CORNER_ACTIONS.map((action) => ({ value: action, label: cornerActionLabel(t, action) }))}
      onChange={(action) => setCorners({ [corner]: action })}
    />
  );
  return (
    <>
      <Card>
        <Row label={t.hotCorners} hint={t.hotCornersHint}>
          <Toggle label={t.hotCorners} checked={corners.enabled} onChange={(enabled) => setCorners({ enabled })} />
        </Row>
        <SubRow label={t.cornerDelay} open={corners.enabled}>
          <Slider
            label={t.cornerDelay}
            unit="ms"
            min={HOT_CORNER_DELAY.min}
            max={HOT_CORNER_DELAY.max}
            value={corners.delayMs}
            onChange={(delayMs) => setCorners({ delayMs })}
          />
        </SubRow>
      </Card>
      <Card>
        <div className="corners" data-enabled={corners.enabled}>
          <div className="corner corner-top-left">{picker("topLeft")}</div>
          <div className="corner corner-top-right">{picker("topRight")}</div>
          <svg className="corners-screen" viewBox="0 0 160 100" aria-hidden="true">
            <rect x="1" y="1" width="158" height="98" rx="6" className="corners-glass" />
            <rect x="1" y="1" width="158" height="9" rx="4" className="corners-bar" />
            <rect x="52" y="86" width="56" height="9" rx="3.5" className="corners-bar" />
            {[[4, 4], [156, 4], [4, 96], [156, 96]].map(([x, y]) => (
              <circle key={`${x}-${y}`} cx={x} cy={y} r="3" className="corners-dot" />
            ))}
          </svg>
          <div className="corner corner-bottom-left">{picker("bottomLeft")}</div>
          <div className="corner corner-bottom-right">{picker("bottomRight")}</div>
        </div>
      </Card>
    </>
  );
}

export const DEFAULT_MONITOR_ITEMS: MonitorItems = { cpu: true, memory: true, gpu: false, disk: false, network: true };
const MONITOR_KEYS = ["cpu", "memory", "gpu", "disk", "network"] as const;

export function MonitorPage({ config, texts: t, onChange }: PageProps) {
  const items: MonitorItems = { ...DEFAULT_MONITOR_ITEMS, ...config.menuBarMonitorItems };
  const on = config.menuBarSystemMonitor ?? false;
  const label = (key: (typeof MONITOR_KEYS)[number]) => {
    switch (key) {
      case "cpu": return t.monitorCpu;
      case "memory": return t.monitorMemory;
      case "gpu": return t.monitorGpu;
      case "disk": return t.monitorDisk;
      case "network": return t.monitorNetwork;
    }
  };
  return (
    <Card>
      <Row label={t.menuBarSystemMonitor} hint={t.menuBarSystemMonitorHint}>
        <Toggle label={t.menuBarSystemMonitor} checked={on} onChange={(menuBarSystemMonitor) => onChange({ menuBarSystemMonitor })} />
      </Row>
      <SubRow label={t.monitorStyle} open={on}>
        <Segmented<MonitorStyle>
          label={t.monitorStyle}
          value={config.menuBarMonitorStyle ?? "text"}
          options={[
            { value: "text", label: t.monitorStyleText },
            { value: "graph", label: t.monitorStyleGraph },
            { value: "icons", label: t.monitorStyleIcons },
          ]}
          onChange={(menuBarMonitorStyle) => onChange({ menuBarMonitorStyle })}
        />
      </SubRow>
      {MONITOR_KEYS.map((key) => (
        <SubRow key={key} label={label(key)} open={on}>
          <Toggle
            label={label(key)}
            checked={items[key]}
            onChange={(checked) => onChange({ menuBarMonitorItems: { ...items, [key]: checked } })}
          />
        </SubRow>
      ))}
    </Card>
  );
}

/** Every shortcut Muelle answers, and the one that can change. */
export function ShortcutsPage(props: PageProps) {
  const { config, texts: t, onChange } = props;
  const fixed: readonly [string, string][] = [
    [t.shortcutLaunchpadSearch, t.shortcutTypeToSearch],
    [t.shortcutLaunchpadPages, "← →  PgUp PgDn"],
    [t.shortcutSpotlightMove, "↑ ↓  Tab"],
    [t.shortcutSpotlightOpen, "Enter"],
    [t.shortcutCalendarMonths, "← →"],
    [t.shortcutQuickLookOpen, "Enter"],
    [t.shortcutClose, "Esc"],
  ];
  return (
    <>
      <Card>
        <Row label={t.spotlight} hint={t.spotlightHint}>
          <SpotlightShortcut {...props} />
        </Row>
        <FlagRow config={config} onChange={onChange} field="appSwitcher" label={t.appSwitcher} hint={t.appSwitcherHint} />
      </Card>
      <Card>
        {fixed.map(([label, keys]) => (
          <Row key={label} label={label}>
            <kbd className="shortcut-keys">{keys}</kbd>
          </Row>
        ))}
      </Card>
    </>
  );
}

const megabytes = (bytes: number) => `${(bytes / (1024 * 1024)).toFixed(1)} MB`;

/** The dock's memory and processor use, measured on request. */
export function AboutPage({ texts: t, version }: { texts: Texts; version: string }) {
  const [measured, setMeasured] = useState<DockPerformance | null>(null);
  const [measuring, setMeasuring] = useState(false);
  const measure = () => {
    setMeasuring(true);
    dockPerformance()
      .then(setMeasured)
      .catch(() => setMeasured(null))
      .finally(() => setMeasuring(false));
  };
  return (
    <Card>
      <Row label="Muelle" hint={version ? `v${version}` : undefined}>
        <span />
      </Row>
      <Row
        label={t.performance}
        hint={measured
          ? measured.running
            ? `${t.performanceMemory} ${megabytes(measured.memoryBytes)} · ${t.performanceCpu} ${measured.cpuPercent.toFixed(1)}%`
            : t.performanceNotRunning
          : t.performanceHint}
      >
        <button type="button" className="push" disabled={measuring} onClick={measure}>
          {measuring ? t.performanceMeasuring : t.performanceMeasure}
        </button>
      </Row>
    </Card>
  );
}
