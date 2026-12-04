import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const page = readFileSync(`${root}apps/settings/src/MacosSettings.tsx`, "utf8");
const rust = readFileSync(`${root}crates/muelle-config/src/lib.rs`, "utf8");
const snake = (name) => name.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`);
const defaults = rust.match(/impl Default for Config \{[\s\S]*?\n\}/)?.[0] ?? "";

test("the macOS page shows the same defaults the dock uses", () => {
  const block = page.match(/MACOS_DEFAULTS = \{([\s\S]*?)\} as const/)?.[1] ?? "";
  const entries = [...block.matchAll(/(\w+): ([^,\n]+),/g)];
  assert.ok(entries.length >= 9);
  for (const [, key, value] of entries) {
    const field = snake(key);
    const expected = value.startsWith('"') ? `${field}: ${value}.into()` : `${field}: ${value}`;
    assert.ok(
      defaults.includes(expected) || defaults.includes(`${field}: ${value}.to_owned()`) || defaults.includes(`${field}: String::from(${value})`),
      `${field} defaults to ${value} in muelle-config`,
    );
  }
});

test("every hot corner action offered is one the config understands", () => {
  const variants = rust.match(/pub enum HotCornerAction \{([\s\S]*?)\n\}/)?.[1] ?? "";
  const offered = page.match(/CORNER_ACTIONS: readonly HotCornerAction\[\] = \[([\s\S]*?)\]/)?.[1] ?? "";
  const actions = [...offered.matchAll(/"(\w+)"/g)].map(([, action]) => action);
  assert.equal(actions.length, 9);
  for (const action of actions) {
    const variant = action[0].toUpperCase() + action.slice(1);
    assert.match(variants, new RegExp(String.raw`\b${variant},`), `HotCornerAction::${variant}`);
  }
});

test("every language has the macOS page's texts", () => {
  const english = JSON.parse(readFileSync(`${root}apps/settings/src/i18n/en.json`, "utf8"));
  const keys = [...page.matchAll(/\bt\.(\w+)/g)].map(([, key]) => key);
  for (const language of ["en", "es", "fr", "zh", "hi", "ar", "bn", "pt", "ru"]) {
    const texts = JSON.parse(readFileSync(`${root}apps/settings/src/i18n/${language}.json`, "utf8"));
    for (const key of keys) {
      assert.ok(key in english, `en.${key}`);
      assert.equal(typeof texts[key], "string", `${language}.${key}`);
    }
  }
});
