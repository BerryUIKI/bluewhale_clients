import { describe, expect, it } from "vitest";
import { isTypingTarget, shortcutPath } from "./shortcuts";

const base = {
  altKey: true,
  ctrlKey: false,
  metaKey: false,
  shiftKey: false,
};

describe("shortcutPath", () => {
  it("maps alt combinations to destinations", () => {
    expect(shortcutPath({ ...base, key: "h" })).toBe("/");
    expect(shortcutPath({ ...base, key: "t" })).toBe("/transactions");
    expect(shortcutPath({ ...base, key: "r" })).toBe("/reports");
    expect(shortcutPath({ ...base, key: "s" })).toBe("/settings");
    expect(shortcutPath({ ...base, key: "n" })).toBe("/transactions/new");
  });

  it("is case-insensitive for the letter", () => {
    expect(shortcutPath({ ...base, key: "T" })).toBe("/transactions");
  });

  it("ignores combinations without alt or with another modifier", () => {
    expect(shortcutPath({ ...base, altKey: false, key: "t" })).toBeNull();
    expect(shortcutPath({ ...base, ctrlKey: true, key: "t" })).toBeNull();
    expect(shortcutPath({ ...base, metaKey: true, key: "t" })).toBeNull();
    expect(shortcutPath({ ...base, shiftKey: true, key: "t" })).toBeNull();
  });

  it("ignores letters without a shortcut", () => {
    expect(shortcutPath({ ...base, key: "x" })).toBeNull();
  });
});

describe("isTypingTarget", () => {
  it("protects text fields and contenteditable hosts", () => {
    const input = document.createElement("input");
    const textarea = document.createElement("textarea");
    const select = document.createElement("select");
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    const plain = document.createElement("div");

    expect(isTypingTarget(input)).toBe(true);
    expect(isTypingTarget(textarea)).toBe(true);
    expect(isTypingTarget(select)).toBe(true);
    expect(isTypingTarget(editable)).toBe(true);
    expect(isTypingTarget(plain)).toBe(false);
    expect(isTypingTarget(null)).toBe(false);
  });
});
