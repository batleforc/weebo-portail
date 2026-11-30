import type { Brick } from "./client";

/** Synced and Healthy is the quiet case; anything else, or unknown, is shown first. */
export function needsAttention(brick: Brick): boolean {
  return brick.sync !== "Synced" || brick.health !== "Healthy";
}

/** A link is followed only if it is https (threat T9; the API filters too). */
export function safeHref(link: string | null | undefined): string | undefined {
  return link?.startsWith("https://") === true ? link : undefined;
}

/** A team's contact (RFC 0018 §4.2): a link only when https, shown without its scheme; else text. */
export function contactOf(contact: string): { href: string | undefined; text: string } {
  const href = safeHref(contact);
  return { href, text: href === undefined ? contact : href.slice("https://".length) };
}
