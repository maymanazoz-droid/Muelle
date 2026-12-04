import {
  type Config,
  type HotCornerAction,
  type HotCorners,
  HOT_CORNER_DELAY,
  SPOTLIGHT_HOTKEYS,
} from "./config";
import { Card, Row, Select, Slider, SubRow, Toggle } from "./controls";
import type { Texts } from "./i18n";

/** The values muelle-config uses when a field is missing from config.json. */
export const MACOS_DEFAULTS = {
  macosStyle: true,
  launchpad: true,
  menuBarLogoMenu: true,
  menuBarAppMenus: true,
  menuBarWindowsButtons: false,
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

const CORNERS = ["topLeft", "topRight", "bottomLeft", "bottomRight"] as const;
type CornerKey = (typeof CORNERS)[number];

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

/** Launchpad, Spotlight, hot corners and the macOS menu bar: every switch
 * is a field of config.json, applied by the dock as soon as it is saved. */
export function MacosSettings({ config, texts: t, onChange }: {
  config: Config;
  texts: Texts;
  onChange: (patch: Partial<Config>) => void;
}) {
  type Flag = Exclude<keyof typeof MACOS_DEFAULTS, "spotlightHotkey">;
  const flag = (key: Flag): boolean => config[key] ?? MACOS_DEFAULTS[key];
  const corners: HotCorners = { ...DEFAULT_HOT_CORNERS, ...config.hotCorners };
  const setCorners = (patch: Partial<HotCorners>) => onChange({ hotCorners: { ...corners, ...patch } });
  const hotkey = config.spotlightHotkey || MACOS_DEFAULTS.spotlightHotkey;
  const hotkeys: readonly string[] = SPOTLIGHT_HOTKEYS.includes(hotkey as (typeof SPOTLIGHT_HOTKEYS)[number])
    ? SPOTLIGHT_HOTKEYS
    : [hotkey, ...SPOTLIGHT_HOTKEYS];
  const toggle = (key: Flag, label: string, hint: string) => (
    <Row label={label} hint={hint}>
      <Toggle label={label} checked={flag(key)} onChange={(checked) => onChange({ [key]: checked })} />
    </Row>
  );

  return (
    <>
      <Card title={t.macosLook}>
        {toggle("macosStyle", t.macosStyle, t.macosStyleHint)}
        {toggle("launchpad", t.launchpad, t.launchpadHint)}
      </Card>
      <Card title={t.macosMenuBar}>
        {toggle("menuBarLogoMenu", t.logoMenu, t.logoMenuHint)}
        {toggle("menuBarAppMenus", t.appMenus, t.appMenusHint)}
        {toggle("controlCenter", t.controlCenter, t.controlCenterHint)}
        {toggle("clockCalendar", t.clockCalendar, t.clockCalendarHint)}
        {toggle("menuBarWindowsButtons", t.windowsButtons, t.windowsButtonsHint)}
      </Card>
      <Card title={t.spotlight}>
        {toggle("spotlight", t.spotlight, t.spotlightHint)}
        <SubRow label={t.spotlightShortcut} open={flag("spotlight")}>
          <Select<string>
            label={t.spotlightShortcut}
            value={hotkey}
            options={hotkeys.map((option) => ({ value: option, label: option }))}
            onChange={(spotlightHotkey) => onChange({ spotlightHotkey })}
          />
        </SubRow>
      </Card>
      <Card title={t.hotCorners}>
        <Row label={t.hotCorners} hint={t.hotCornersHint}>
          <Toggle label={t.hotCorners} checked={corners.enabled} onChange={(enabled) => setCorners({ enabled })} />
        </Row>
        {CORNERS.map((corner) => (
          <SubRow key={corner} label={cornerLabel(t, corner)} open={corners.enabled}>
            <Select<HotCornerAction>
              label={cornerLabel(t, corner)}
              value={corners[corner]}
              options={CORNER_ACTIONS.map((action) => ({ value: action, label: cornerActionLabel(t, action) }))}
              onChange={(action) => setCorners({ [corner]: action })}
            />
          </SubRow>
        ))}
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
    </>
  );
}
