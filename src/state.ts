import type { Rect } from "./coords";

/** Persisted signature placement (zoom-independent displayed-page points, top-left origin). */
export interface SavedPlacement {
  page: number;
  rect: Rect;
}

/** Session state persisted between runs in `state.json`. */
export interface PersistedState {
  lastWorkingDir: string | null;
  placements: SavedPlacement[];
}

export const EMPTY_PERSISTED_STATE: PersistedState = {
  lastWorkingDir: null,
  placements: [],
};

export const MIN_PLACEMENT_SIZE = 12;

/** Return the parent folder of a POSIX or Windows file path, or `null` if bare. */
export function parentDir(filePath: string): string | null {
  const idx = Math.max(filePath.lastIndexOf("/"), filePath.lastIndexOf("\\"));
  if (idx === -1) return null;
  if (idx === 0) return filePath[0];
  // Preserve Windows drive root (e.g. `C:\doc.pdf` -> `C:\`).
  if (idx === 2 && filePath[1] === ":") return filePath.slice(0, 3);
  return filePath.slice(0, idx);
}

/** Join a directory path and file name using the directory's path separator. */
export function joinPath(dir: string, name: string): string {
  if (dir.endsWith("/") || dir.endsWith("\\")) return `${dir}${name}`;
  const sep = dir.includes("\\") && !dir.includes("/") ? "\\" : "/";
  return `${dir}${sep}${name}`;
}

/**
 * Compute the default path for the Save dialog: `<workingDir>/<base>-signed.pdf`,
 * falling back to the opened PDF's own folder if no working directory is set.
 */
export function defaultSavePath(
  sourcePath: string,
  fileName: string,
  workingDir: string | null,
): string {
  const base = fileName.replace(/\.pdf$/i, "");
  const signedName = `${base}-signed.pdf`;
  const dir = workingDir || parentDir(sourcePath);
  return dir ? joinPath(dir, signedName) : signedName;
}

export function isValidSavedPlacement(p: SavedPlacement): boolean {
  return (
    Number.isInteger(p.page) &&
    p.page >= 1 &&
    Number.isFinite(p.rect.x) &&
    Number.isFinite(p.rect.y) &&
    Number.isFinite(p.rect.width) &&
    Number.isFinite(p.rect.height) &&
    p.rect.width > 0 &&
    p.rect.height > 0
  );
}

/**
 * Clamp a saved placement rect so it fits inside a target page's displayed bounds.
 * Rects that already fit are returned unchanged; oversized rects scale down proportionally.
 */
export function clampRectToBounds(
  rect: Rect,
  bounds: { width: number; height: number },
  minSize = MIN_PLACEMENT_SIZE,
): Rect {
  if (bounds.width <= 0 || bounds.height <= 0) {
    return { x: 0, y: 0, width: 0, height: 0 };
  }
  let { width, height } = rect;
  if (width > bounds.width || height > bounds.height) {
    const factor = Math.min(bounds.width / width, bounds.height / height);
    width *= factor;
    height *= factor;
  }
  width = Math.min(bounds.width, Math.max(minSize, width));
  height = Math.min(bounds.height, Math.max(minSize, height));
  const x = Math.min(Math.max(0, rect.x), Math.max(0, bounds.width - width));
  const y = Math.min(Math.max(0, rect.y), Math.max(0, bounds.height - height));
  return { x, y, width, height };
}

/**
 * Restore saved placements onto a newly opened PDF, skipping pages outside the
 * document's page count and clamping each rect to its page's displayed bounds.
 */
export async function restorePlacementsForDoc(
  saved: SavedPlacement[],
  numPages: number,
  getPageBounds: (page: number) => Promise<{ width: number; height: number }>,
): Promise<SavedPlacement[]> {
  const boundsCache = new Map<number, { width: number; height: number }>();
  const restored: SavedPlacement[] = [];
  for (const item of saved) {
    if (!isValidSavedPlacement(item) || item.page > numPages) continue;
    let bounds = boundsCache.get(item.page);
    if (!bounds) {
      bounds = await getPageBounds(item.page);
      boundsCache.set(item.page, bounds);
    }
    restored.push({
      page: item.page,
      rect: clampRectToBounds(item.rect, bounds),
    });
  }
  return restored;
}
