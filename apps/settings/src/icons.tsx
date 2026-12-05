/**
 * Sidebar icons in the style of macOS System Settings: a white glyph on a
 * rounded tile of the section's colour. Static markup, so it lives outside
 * the components that use it.
 */

import type { ReactNode } from "react";

export type SectionId =
  | "appearance"
  | "dock"
  | "windows"
  | "menubar"
  | "launchpad"
  | "spotlight"
  | "quickLook"
  | "controlCenter"
  | "hotCorners"
  | "monitor"
  | "desktops"
  | "shortcuts"
  | "system"
  | "about";

const TILES: Record<SectionId, [string, string]> = {
  appearance: ["#5c5c62", "#1c1c1e"],
  dock: ["#4aa3ff", "#0a6cf0"],
  windows: ["#b57bff", "#7d3ff0"],
  menubar: ["#ff9f45", "#f0640a"],
  launchpad: ["#ff6f9c", "#e0336b"],
  spotlight: ["#8e8e93", "#48484a"],
  quickLook: ["#ffd60a", "#ff9f0a"],
  controlCenter: ["#a1a1a6", "#636366"],
  hotCorners: ["#5ac8fa", "#0a84ff"],
  monitor: ["#4cd964", "#1f9e3a"],
  desktops: ["#7d7aff", "#5856d6"],
  shortcuts: ["#a1a1a6", "#6e6e73"],
  system: ["#a1a1a6", "#6e6e73"],
  about: ["#4aa3ff", "#0a6cf0"],
};

const GLYPHS: Record<SectionId, ReactNode> = {
  // A circle half light, half dark, as macOS draws Appearance.
  appearance: (
    <>
      <circle cx="12" cy="12" r="6.6" fill="none" stroke="#fff" strokeWidth="1.6" />
      <path d="M12 5.4a6.6 6.6 0 0 1 0 13.2z" fill="#fff" />
    </>
  ),
  // A dock: three icons on a shelf.
  dock: (
    <>
      <rect x="4" y="14.5" width="16" height="5" rx="1.6" fill="#fff" opacity="0.55" />
      <rect x="6" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
      <rect x="10.3" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
      <rect x="14.6" y="10.5" width="3.4" height="3.4" rx="0.9" fill="#fff" />
    </>
  ),
  // Two overlapping windows.
  windows: (
    <>
      <rect x="4.5" y="5.5" width="11" height="8.5" rx="1.4" fill="#fff" opacity="0.55" />
      <rect x="8.5" y="9.5" width="11" height="9" rx="1.4" fill="#fff" />
      <rect x="8.5" y="9.5" width="11" height="2.2" rx="1" fill="#000" opacity="0.18" />
    </>
  ),
  // A bar across the top of a screen.
  menubar: (
    <>
      <rect x="4" y="5" width="16" height="14" rx="2" fill="#fff" opacity="0.55" />
      <rect x="4" y="5" width="16" height="3.6" rx="1.6" fill="#fff" />
      <circle cx="16.8" cy="6.8" r="0.9" fill="#f0640a" />
    </>
  ),
  // A grid of apps, as Launchpad shows them.
  launchpad: (
    <>
      {[6, 10.6, 15.2].flatMap((y) =>
        [6, 10.6, 15.2].map((x) => <rect key={`${x}-${y}`} x={x} y={y} width="2.8" height="2.8" rx="0.8" fill="#fff" />),
      )}
    </>
  ),
  // A magnifying glass.
  spotlight: (
    <>
      <circle cx="10.5" cy="10.5" r="4.6" fill="none" stroke="#fff" strokeWidth="1.8" />
      <path d="M14 14l4.5 4.5" stroke="#fff" strokeWidth="2" strokeLinecap="round" />
    </>
  ),
  // Two switches, as macOS draws Control Center.
  controlCenter: (
    <>
      <rect x="4.5" y="6" width="15" height="5" rx="2.5" fill="#fff" opacity="0.55" />
      <circle cx="17" cy="8.5" r="2" fill="#fff" />
      <rect x="4.5" y="13" width="15" height="5" rx="2.5" fill="#fff" opacity="0.55" />
      <circle cx="7" cy="15.5" r="2" fill="#fff" />
    </>
  ),
  // A screen with its corners marked.
  hotCorners: (
    <>
      <rect x="4.5" y="6" width="15" height="12" rx="1.8" fill="none" stroke="#fff" strokeWidth="1.5" />
      <circle cx="5" cy="6.5" r="1.8" fill="#fff" />
      <circle cx="19" cy="17.5" r="1.8" fill="#fff" />
    </>
  ),
  // A line rising and falling, as Activity Monitor draws its graphs.
  monitor: (
    <path d="M4 15l3.5-4 3 3 4-6 5.5 7" fill="none" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
  ),
  // An eye: a look at a file without opening it.
  quickLook: (
    <>
      <path d="M3.5 12s3-5.5 8.5-5.5 8.5 5.5 8.5 5.5-3 5.5-8.5 5.5S3.5 12 3.5 12z" fill="none" stroke="#fff" strokeWidth="1.6" strokeLinejoin="round" />
      <circle cx="12" cy="12" r="2.6" fill="#fff" />
    </>
  ),
  // Three screens side by side, as Mission Control shows its Spaces.
  desktops: (
    <>
      <rect x="3.5" y="8" width="5" height="8" rx="1" fill="#fff" opacity="0.55" />
      <rect x="9.5" y="6.5" width="5" height="11" rx="1" fill="#fff" />
      <rect x="15.5" y="8" width="5" height="8" rx="1" fill="#fff" opacity="0.55" />
    </>
  ),
  // A key with the command sign.
  shortcuts: (
    <>
      <rect x="5" y="5" width="14" height="14" rx="3" fill="none" stroke="#fff" strokeWidth="1.5" />
      <path d="M10 10.5h4v3h-4zM10 10.5a1.5 1.5 0 1 1-1.5-1.5H10zM14 10.5V9a1.5 1.5 0 1 1 1.5 1.5zM14 13.5h1.5A1.5 1.5 0 1 1 14 15zM10 13.5V15a1.5 1.5 0 1 1-1.5-1.5z" fill="none" stroke="#fff" strokeWidth="1.1" />
    </>
  ),
  // An "i" in a circle.
  about: (
    <>
      <circle cx="12" cy="12" r="7" fill="none" stroke="#fff" strokeWidth="1.6" />
      <circle cx="12" cy="8.6" r="1.1" fill="#fff" />
      <rect x="11.1" y="10.6" width="1.8" height="5.4" rx="0.9" fill="#fff" />
    </>
  ),
  // A gear.
  system: (
    <path
      fill="#fff"
      fillRule="evenodd"
      d="M10.6 3.5h2.8l.4 2.1c.5.2 1 .4 1.4.8l2-.8 1.4 2.4-1.6 1.4a6 6 0 0 1 0 1.6l1.6 1.4-1.4 2.4-2-.8c-.4.3-.9.6-1.4.8l-.4 2.1h-2.8l-.4-2.1c-.5-.2-1-.5-1.4-.8l-2 .8-1.4-2.4 1.6-1.4a6 6 0 0 1 0-1.6L5.4 8l1.4-2.4 2 .8c.4-.4.9-.6 1.4-.8zM12 9.4a2.6 2.6 0 1 0 0 5.2 2.6 2.6 0 0 0 0-5.2z"
      transform="translate(0 0.5)"
    />
  ),
};

export function SectionIcon({ section }: { section: SectionId }) {
  const [top, bottom] = TILES[section];
  const gradient = `tile-${section}`;
  return (
    <svg className="nav-icon" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
      <defs>
        <linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor={top} />
          <stop offset="1" stopColor={bottom} />
        </linearGradient>
      </defs>
      <rect width="24" height="24" rx="5.5" fill={`url(#${gradient})`} />
      {GLYPHS[section]}
    </svg>
  );
}
