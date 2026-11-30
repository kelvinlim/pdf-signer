import { describe, expect, it, vi } from "vitest";
import {
  clampRectToBounds,
  defaultSavePath,
  joinPath,
  parentDir,
  restorePlacementsForDoc,
  type SavedPlacement,
} from "./state";

describe("parentDir", () => {
  it("extracts parent folder from POSIX paths", () => {
    expect(parentDir("/home/kolim/docs/contract.pdf")).toBe("/home/kolim/docs");
    expect(parentDir("/contract.pdf")).toBe("/");
  });

  it("extracts parent folder from Windows paths", () => {
    expect(parentDir("C:\\Users\\kolim\\docs\\contract.pdf")).toBe("C:\\Users\\kolim\\docs");
    expect(parentDir("C:\\contract.pdf")).toBe("C:\\");
  });

  it("returns null for bare filenames", () => {
    expect(parentDir("contract.pdf")).toBeNull();
  });
});

describe("joinPath", () => {
  it("uses matching separators without doubling trailing slashes", () => {
    expect(joinPath("/home/kolim/docs", "a-signed.pdf")).toBe("/home/kolim/docs/a-signed.pdf");
    expect(joinPath("/", "a-signed.pdf")).toBe("/a-signed.pdf");
    expect(joinPath("C:\\Users\\kolim", "a-signed.pdf")).toBe("C:\\Users\\kolim\\a-signed.pdf");
    expect(joinPath("C:\\", "a-signed.pdf")).toBe("C:\\a-signed.pdf");
  });
});

describe("defaultSavePath", () => {
  it("defaults to the current working directory with -signed suffix", () => {
    expect(defaultSavePath("/inbox/nda.pdf", "nda.pdf", "/working")).toBe("/working/nda-signed.pdf");
    expect(defaultSavePath("/inbox/NDA.PDF", "NDA.PDF", "/inbox")).toBe("/inbox/NDA-signed.pdf");
  });

  it("falls back to the source PDF directory when workingDir is null", () => {
    expect(defaultSavePath("/inbox/nda.pdf", "nda.pdf", null)).toBe("/inbox/nda-signed.pdf");
    expect(defaultSavePath("C:\\docs\\nda.pdf", "nda.pdf", null)).toBe("C:\\docs\\nda-signed.pdf");
  });
});

describe("clampRectToBounds", () => {
  it("preserves a rect that already fits inside the page", () => {
    const rect = { x: 120, y: 600, width: 150, height: 50 };
    expect(clampRectToBounds(rect, { width: 612, height: 792 })).toEqual(rect);
  });

  it("pulls an off-page rect back inside page bounds", () => {
    const rect = { x: 550, y: 780, width: 150, height: 50 };
    expect(clampRectToBounds(rect, { width: 612, height: 792 })).toEqual({
      x: 462,
      y: 742,
      width: 150,
      height: 50,
    });
  });

  it("scales down an oversized rect proportionally", () => {
    const rect = { x: 10, y: 20, width: 800, height: 400 };
    expect(clampRectToBounds(rect, { width: 400, height: 600 })).toEqual({
      x: 0,
      y: 20,
      width: 400,
      height: 200,
    });
  });
});

describe("restorePlacementsForDoc", () => {
  it("filters out-of-range or invalid pages, clamps rects, and caches page bounds", async () => {
    const saved: SavedPlacement[] = [
      { page: 1, rect: { x: 100, y: 200, width: 140, height: 40 } },
      { page: 1, rect: { x: 550, y: 760, width: 140, height: 40 } },
      { page: 3, rect: { x: 50, y: 50, width: 100, height: 30 } },
      { page: 0, rect: { x: 10, y: 10, width: 100, height: 30 } },
      { page: 2, rect: { x: 10, y: 10, width: 0, height: 30 } },
    ];
    const getPageBounds = vi.fn(async () => ({ width: 612, height: 792 }));
    const restored = await restorePlacementsForDoc(saved, 2, getPageBounds);

    expect(restored).toEqual([
      { page: 1, rect: { x: 100, y: 200, width: 140, height: 40 } },
      { page: 1, rect: { x: 472, y: 752, width: 140, height: 40 } },
    ]);
    expect(getPageBounds).toHaveBeenCalledTimes(1);
    expect(getPageBounds).toHaveBeenCalledWith(1);
  });
});
