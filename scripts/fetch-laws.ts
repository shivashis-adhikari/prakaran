// Lists every law on lawcommission.gov.np and downloads the PDFs into data/laws/.
// Safe to stop and restart. Listing pages are 10 seconds apart because the site's robots.txt asks for that.
//
//   node scripts/fetch-laws.ts          everything
//   node scripts/fetch-laws.ts 1763     one volume

import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";

const SITE = "https://lawcommission.gov.np";
const LISTS: [path: string, kind: "constitution" | "act" | "rule"][] = [
  ["/category/1807/", "constitution"],
  ...[1762, 1763, 1764, 1765, 1766, 1767, 1768, 1769, 1783, 1784, 1785, 1786, 1787, 1788, 1789, 1790, 1791].map(
    (n) => [`/category/${n}/`, "act"] as [string, "act"],
  ),
  ["/category/2166/", "act"],
  ["/category/1757/", "act"],
  ["/category/1811/", "rule"],
];

export interface Listed {
  title: string;
  kind: string;
  volume: string;
  page: string;
  pdf: string | null;
  file: string | null;
}

mkdirSync("data/laws", { recursive: true });
const INDEX = "data/laws/index.json";
const index: Record<string, Listed> = existsSync(INDEX) ? JSON.parse(readFileSync(INDEX, "utf8")) : {};
const keep = () => {
  writeFileSync(INDEX + ".tmp", JSON.stringify(index, null, 1));
  renameSync(INDEX + ".tmp", INDEX);
};

let next = 0;
async function page(path: string, tries = 4): Promise<string> {
  await new Promise((r) => setTimeout(r, Math.max(0, next - Date.now())));
  next = Date.now() + 10_000;
  const r = await fetch(SITE + path, { signal: AbortSignal.timeout(60_000) });
  if (r.status >= 500 && tries > 1) return page(path, tries - 1); // the site drops the odd request
  if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
  return (await r.text()).replace(/<(script|style)[\s\S]*?<\/\1>/g, "");
}
const clean = (s: string) =>
  s
    .replace(/<[^>]+>/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&nbsp;/g, " ")
    .replace(/\s+/g, " ")
    .trim();

function rows(html: string): { title: string; page: string; pdf: string | null }[] {
  const table = [...html.matchAll(/<tr>\s*<td>\s*\d+\s*<\/td>\s*<td>([\s\S]*?)<\/td>([\s\S]*?)<\/tr>/g)].map((m) => ({
    title: clean(m[1]!),
    page: m[2]!.match(/href="\s*(\/content\/[^"\s]+)/)?.[1] ?? "",
    pdf: m[2]!.match(/href="\s*(https?:[^"]+?\.pdf)\s*"/i)?.[1] ?? null,
  }));
  if (table.length) return table;
  return [
    ...html.matchAll(/<h3 class="card__title">\s*<a href="\s*(\/content\/[^"\s]+)\s*"[^>]*>([\s\S]*?)<\/a>/g),
  ].map((m) => ({
    title: clean(m[2]!),
    page: m[1]!,
    pdf: null,
  }));
}

async function download(entry: Listed) {
  if (entry.file && existsSync("data/laws/" + entry.file)) return;
  if (!entry.pdf) {
    const html = await page(entry.page);
    entry.pdf = html.match(/(?:href|src|data-pdf)="\s*(https?:[^"]+?\.pdf)\s*"/i)?.[1] ?? null;
    if (!entry.pdf) return;
  }
  const r = await fetch(entry.pdf, { signal: AbortSignal.timeout(180_000) });
  if (!r.ok) return void console.log(`no file (${r.status}): ${entry.title}`);
  const data = Buffer.from(await r.arrayBuffer());
  if (data.subarray(0, 5).toString() !== "%PDF-") return void console.log(`not a PDF: ${entry.title}`);
  entry.file = createHash("sha1").update(entry.pdf).digest("hex").slice(0, 16) + ".pdf";
  writeFileSync("data/laws/" + entry.file, data);
}

const only = process.argv.slice(2);
if (only.length)
  LISTS.sort((a, b) => only.findIndex((id) => a[0].includes(id)) - only.findIndex((id) => b[0].includes(id)));
for (const [path, kind] of LISTS) {
  if (only.length && !only.some((id) => path.includes(id))) continue;
  const seen = new Set<string>();
  for (let n = 1; n < 80; n++) {
    let html: string;
    try {
      html = await page(n === 1 ? path : `${path}?page=${n}`);
    } catch (e) {
      console.log(String(e));
      break;
    }
    const volume = clean(html.match(/<h2 class="category__title">([\s\S]*?)<\/h2>/)?.[1] ?? "");
    const fresh = rows(html).filter((r) => r.page && !seen.has(r.page));
    if (!fresh.length) break;
    for (const r of fresh) {
      seen.add(r.page);
      const old = (index[r.page] ??= { ...r, kind, volume, file: null });
      if (!old.pdf && r.pdf) Object.assign(old, { pdf: r.pdf, volume }); // some lists leave the PDF out
    }
    keep();
    for (const r of fresh) {
      try {
        await download(index[r.page]!);
      } catch (e) {
        console.log(`${r.title}: ${e}`);
      }
    }
    keep();
    console.log(
      `${path} page ${n}: ${fresh.length} listed, ${Object.values(index).filter((x) => x.file).length} files so far`,
    );
    if (!html.includes(`?page=${n + 1}`)) break;
  }
}
console.log("done");
