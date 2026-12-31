import { describe, expect, it } from "vitest";

import { parsePicks } from "./usePicks";

describe("parsePicks", () => {
  it("keeps picks per library", () => {
    const stored = JSON.stringify({ "~/Pictures/RASTRO": [1, 2], "~/Pictures/RASTRO-demo": [7, "x", 1.5] });
    expect(parsePicks(stored, null)).toEqual({ "~/Pictures/RASTRO": [1, 2], "~/Pictures/RASTRO-demo": [7] });
  });

  it("moves picks from before libraries were separate into the default library", () => {
    expect(parsePicks(null, "[4, 5]")).toEqual({ "~/Pictures/RASTRO": [4, 5] });
    expect(parsePicks(JSON.stringify({ a: [1] }), "[4, 5]")).toEqual({ a: [1] });
  });

  it("starts over when storage is unreadable", () => {
    expect(parsePicks("{not json", null)).toEqual({});
    expect(parsePicks("[1, 2]", null)).toEqual({});
  });
});
