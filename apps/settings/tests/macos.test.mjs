import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const page = readFileSync(`${root}apps/settings/src/FeaturePages.tsx`, "utf8");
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

test("every language has the feature pages' texts", () => {
  const english = JSON.parse(readFileSync(`${root}apps/settings/src/i18n/en.json`, "utf8"));
  const keys = [...page.matchAll(/\bt\.(\w+)/g)].map(([, key]) => key);
  for (const language of ["en", "es", "fr", "zh", "hi", "ar", "bn", "pt", "ru"]) {
    const texts = JSON.parse(readFileSync(`${root}apps/settings/src/i18n/${language}.json`, "utf8"));
    for (const key of keys) {
      assert.ok(key in english, `en.${key}`);
      const value = texts[key];
      const text = typeof value === "string" || (Array.isArray(value) && value.every((item) => typeof item === "string"));
      assert.ok(text, `${language}.${key}`);
    }
  }
});

/** Fields the dock keeps for itself: pins, groups and history, not settings. */
const NOT_SETTINGS = new Set(["version", "pinned", "groups", "recent", "taskbarPins"]);
const camel = (name) => name.replace(/_([a-z])/g, (_, letter) => letter.toUpperCase());
const fields = [...(rust.match(/pub struct Config \{([\s\S]*?)\n\}/)?.[1] ?? "").matchAll(/^\s*pub (\w+):/gm)]
  .map(([, field]) => camel(field))
  .filter((field) => !NOT_SETTINGS.has(field));
const pages = readdirSync(`${root}apps/settings/src`)
  .filter((file) => file.endsWith(".tsx"))
  .map((file) => readFileSync(`${root}apps/settings/src/${file}`, "utf8"))
  .join("\n");
const types = readFileSync(`${root}apps/settings/src/config.ts`, "utf8");
const configType = types.match(/export interface Config \{([\s\S]*?)\n\}/)?.[1] ?? "";

test("every setting in config.json has a control that reads and changes it", () => {
  assert.ok(fields.length >= 60, `${fields.length} fields`);
  for (const field of fields) {
    const reads = new RegExp(String.raw`config\.${field}\b|field="${field}"`).test(pages);
    const writes = new RegExp(String.raw`[{,]\s*${field}\s*[:},]|field="${field}"`).test(pages);
    assert.ok(reads, `${field} is shown in Settings`);
    assert.ok(writes, `${field} can be changed in Settings`);
  }
});

test("the settings app's Config type names every field the dock reads", () => {
  for (const field of fields) {
    assert.match(configType, new RegExp(String.raw`^\s*${field}\??:`, "m"), `Config.${field}`);
  }
});
