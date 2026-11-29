import type { Brick } from "./client";

/** Synced and Healthy is the quiet case; anything else, or unknown, is shown first. */
export function needsAttention(brick: Brick): boolean {
  return brick.sync !== "Synced" || brick.health !== "Healthy";
}

/** Attention first, then by name: the order the reader scans in. */
export function sortBricks(bricks: readonly Brick[]): Brick[] {
  return [...bricks].sort(
    (a, b) => Number(needsAttention(b)) - Number(needsAttention(a)) || a.name.localeCompare(b.name),
  );
}

/** A link is followed only if it is https (threat T9; the API filters too). */
export function safeHref(link: string | null | undefined): string | undefined {
  return link?.startsWith("https://") === true ? link : undefined;
}
